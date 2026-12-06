use std::collections::{HashMap, VecDeque};

use sha2::{Digest, Sha256};

use super::{Answer, Classification, Flight, Oracle, OracleError, QuestionKind, Ticket, Usage};

/// Default upper bound on entries retained in a [`CachingOracle`].
pub const DEFAULT_CACHE_CAPACITY: usize = 4096;

#[derive(Clone, Copy)]
struct Entry {
    ticket: Ticket,
    generation: u64,
}

/// Bounded in-memory cache wrapping any [`Oracle`].
///
/// Identical `(state, kind, instructions, criteria)` requests share a ticket
/// keyed by SHA-256 digest, dropping request payloads immediately on `submit`.
/// Eviction uses LRU up to `max_entries`, and failed tickets are evicted on
/// `wait` so transient errors are not reused.
pub struct CachingOracle<O> {
    inner: O,
    max_entries: usize,
    entries: HashMap<[u8; 32], Entry>,
    ticket_keys: HashMap<Ticket, [u8; 32]>,
    order: VecDeque<([u8; 32], u64)>,
    generation: u64,
}

impl<O: Oracle> CachingOracle<O> {
    pub fn new(inner: O) -> Self {
        Self::with_capacity(inner, DEFAULT_CACHE_CAPACITY)
    }

    pub fn with_capacity(inner: O, max_entries: usize) -> Self {
        Self {
            inner,
            max_entries,
            entries: HashMap::new(),
            ticket_keys: HashMap::new(),
            order: VecDeque::new(),
            generation: 0,
        }
    }

    pub fn inner(&self) -> &O {
        &self.inner
    }

    pub fn inner_mut(&mut self) -> &mut O {
        &mut self.inner
    }

    pub fn into_inner(self) -> O {
        self.inner
    }

    fn next_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    fn maybe_compact_order(&mut self) {
        let limit = self.max_entries.saturating_mul(2).max(64);
        if self.order.len() <= limit {
            return;
        }
        self.order
            .retain(|(key, gen)| self.entries.get(key).is_some_and(|e| e.generation == *gen));
    }

    fn evict_one(&mut self) {
        while let Some((key, gen)) = self.order.pop_front() {
            let is_live = self.entries.get(&key).is_some_and(|e| e.generation == gen);
            if is_live {
                if let Some(removed) = self.entries.remove(&key) {
                    self.ticket_keys.remove(&removed.ticket);
                }
                return;
            }
        }
    }
}

pub fn classification_digest(req: &Classification) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"autoground.oracle.v1\0");
    hasher.update([match req.kind {
        QuestionKind::Choice => 0u8,
        QuestionKind::Noul => 1u8,
    }]);
    hash_json(&mut hasher, req.state.json());
    hash_json(&mut hasher, &req.instructions);
    hash_json(&mut hasher, &req.criteria);
    hasher.finalize().into()
}

fn hash_json(hasher: &mut Sha256, value: &serde_json::Value) {
    let bytes = serde_json::to_vec(value).expect("serde_json::Value always serializes");
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(&bytes);
}

impl<O: Oracle> Oracle for CachingOracle<O> {
    fn submit(&mut self, req: Classification) -> Ticket {
        if self.max_entries == 0 {
            return self.inner.submit(req);
        }
        let key = classification_digest(&req);
        if let Some(existing) = self.entries.get(&key).copied() {
            let gen = self.next_generation();
            if let Some(slot) = self.entries.get_mut(&key) {
                slot.generation = gen;
            }
            self.order.push_back((key, gen));
            self.maybe_compact_order();
            return existing.ticket;
        }

        let ticket = self.inner.submit(req);
        while self.entries.len() >= self.max_entries {
            self.evict_one();
        }
        let gen = self.next_generation();
        self.entries.insert(
            key,
            Entry {
                ticket,
                generation: gen,
            },
        );
        self.ticket_keys.insert(ticket, key);
        self.order.push_back((key, gen));
        self.maybe_compact_order();
        ticket
    }

    fn wait(&mut self, ticket: Ticket) -> Result<Answer, OracleError> {
        let result = self.inner.wait(ticket);
        if result.is_err() {
            if let Some(key) = self.ticket_keys.remove(&ticket) {
                if self.entries.get(&key).is_some_and(|e| e.ticket == ticket) {
                    self.entries.remove(&key);
                }
            }
        }
        result
    }

    fn wait_any(&mut self, tickets: &[Ticket]) -> Result<Ticket, OracleError> {
        self.inner.wait_any(tickets)
    }

    fn completed(&self, tickets: &[Ticket]) -> Vec<Ticket> {
        self.inner.completed(tickets)
    }

    fn usage(&self) -> Usage {
        self.inner.usage()
    }

    fn flights(&self) -> &[Flight] {
        self.inner.flights()
    }

    fn flight_limit(&self) -> Option<usize> {
        self.inner.flight_limit()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;
    use crate::oracle::State;

    struct MockOracle {
        next: u64,
        submitted: usize,
        fail_next: bool,
    }

    impl MockOracle {
        fn new() -> Self {
            Self {
                next: 0,
                submitted: 0,
                fail_next: false,
            }
        }
    }

    impl Oracle for MockOracle {
        fn submit(&mut self, _req: Classification) -> Ticket {
            let ticket = Ticket(self.next);
            self.next += 1;
            self.submitted += 1;
            ticket
        }

        fn wait(&mut self, ticket: Ticket) -> Result<Answer, OracleError> {
            if self.fail_next {
                self.fail_next = false;
                return Err(OracleError::Http("transient".into()));
            }
            Ok(Answer {
                choice: format!("ok-{}", ticket.0),
                confidence: 0.99,
                probabilities: None,
                noul: None,
            })
        }
    }

    fn req(state: &str, question: &str) -> Classification {
        let mut criteria = BTreeMap::new();
        criteria.insert("entailed".into(), "yes".into());
        Classification::choice(State::new(json!({ "body": state })), question, criteria)
    }

    #[test]
    fn deduplicates_identical_requests_and_distinguishes_fields() {
        let mut cache = CachingOracle::new(MockOracle::new());
        let a1 = cache.submit(req("doc", "p holds"));
        let a2 = cache.submit(req("doc", "p holds"));
        let b = cache.submit(req("doc", "q holds"));
        let c = cache.submit(req("other", "p holds"));

        assert_eq!(a1, a2);
        assert_ne!(a1, b);
        assert_ne!(a1, c);
        assert_eq!(cache.inner().submitted, 3);
        assert_eq!(cache.wait(a1).unwrap(), cache.wait(a2).unwrap());
    }

    #[test]
    fn evicts_least_recently_used_when_capacity_is_reached() {
        let mut cache = CachingOracle::with_capacity(MockOracle::new(), 2);
        let a = cache.submit(req("s", "a"));
        let b = cache.submit(req("s", "b"));
        // Touch `a` so `b` becomes least recently used.
        assert_eq!(cache.submit(req("s", "a")), a);

        let c = cache.submit(req("s", "c"));
        assert_eq!(cache.entries.len(), 2);
        assert_eq!(cache.ticket_keys.len(), 2);

        // `a` and `c` stay cached; `b` was evicted and submits fresh.
        assert_eq!(cache.submit(req("s", "a")), a);
        assert_eq!(cache.submit(req("s", "c")), c);
        let b2 = cache.submit(req("s", "b"));
        assert_ne!(b2, b);
        assert_eq!(cache.inner().submitted, 4);
    }

    #[test]
    fn evicts_failed_entry_on_wait_error() {
        let mut mock = MockOracle::new();
        mock.fail_next = true;
        let mut cache = CachingOracle::new(mock);

        let t1 = cache.submit(req("s", "p"));
        assert!(cache.wait(t1).is_err());

        let t2 = cache.submit(req("s", "p"));
        assert_ne!(t1, t2);
        assert_eq!(cache.wait(t2).unwrap().choice, "ok-1");
    }

    #[test]
    fn zero_capacity_bypasses_cache() {
        let mut cache = CachingOracle::with_capacity(MockOracle::new(), 0);
        let t1 = cache.submit(req("s", "p"));
        let t2 = cache.submit(req("s", "p"));
        assert_ne!(t1, t2);
        assert_eq!(cache.inner().submitted, 2);
    }
}
