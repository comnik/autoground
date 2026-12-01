use super::*;
use crate::compile;
use crate::syntax::parse;
use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

fn scratch(label: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "autoground-check-{}-{}-{}",
        label,
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct Rec {
    next: u64,
    pending: HashMap<u64, Answer>,
    resolved: HashMap<u64, Answer>,
    seen: Vec<Classification>,
    answer: fn(&Classification) -> Answer,
}

impl Rec {
    fn new(answer: fn(&Classification) -> Answer) -> Self {
        Self {
            next: 0,
            pending: HashMap::new(),
            resolved: HashMap::new(),
            seen: Vec::new(),
            answer,
        }
    }
}

impl Oracle for Rec {
    fn submit(&mut self, req: Classification) -> Ticket {
        let ticket = Ticket(self.next);
        self.next += 1;
        let answer = (self.answer)(&req);
        self.pending.insert(ticket.0, answer);
        self.seen.push(req);
        ticket
    }

    fn wait(&mut self, ticket: Ticket) -> Result<Answer, OracleError> {
        if let Some(answer) = self.resolved.get(&ticket.0) {
            return Ok(answer.clone());
        }
        for (id, answer) in self.pending.drain() {
            self.resolved.insert(id, answer);
        }
        self.resolved
            .get(&ticket.0)
            .cloned()
            .ok_or_else(|| OracleError::Parse(format!("unknown ticket {}", ticket.0)))
    }
}

fn choice(label: &str, confidence: f64) -> Answer {
    Answer {
        choice: label.to_string(),
        confidence,
        probabilities: None,
        noul: None,
    }
}

fn entailed(_: &Classification) -> Answer {
    choice("entailed", 0.95)
}

fn neutral(_: &Classification) -> Answer {
    choice("neutral", 0.95)
}

fn by_proposition(req: &Classification) -> Answer {
    let proposition = req.instructions["proposition"].as_str().unwrap_or("");
    if proposition.contains("holds") || proposition == "inner" {
        choice("entailed", 0.95)
    } else if proposition.contains("nope") {
        choice("contradicted", 0.95)
    } else {
        choice("neutral", 0.95)
    }
}

fn compiled(src: &str) -> Vec<Proposition> {
    compile(&parse(src).unwrap()).unwrap().claims
}

#[test]
fn an_unpinned_sentence_is_not_sent() {
    let dir = scratch("unpinned");
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"head\" \"Search calls Oracle\")"),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert!(oracle
        .seen
        .iter()
        .all(|req| req.state.get("path").is_none()));
    assert_eq!(report.claims[0].children[0].value, Value::Unknown);
    assert_eq!(
        report.claims[0].children[0].failure,
        Some(Failure::Unpinned)
    );
    assert!(write_report(&report).contains(";; unpinned"));
}

#[test]
fn a_missing_file_is_its_own_failure() {
    let dir = scratch("missing");
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"Search calls Oracle\" (witness \"src/nope.rs\"))"),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert!(oracle.seen.is_empty());
    assert_eq!(
        report.claims[0].failure,
        Some(Failure::MissingFile {
            path: "src/nope.rs".into()
        })
    );
}

#[test]
fn a_witness_that_cites_a_brief_is_rejected() {
    let dir = scratch("brief-witness");
    let brief_dir = dir.join("examples");
    fs::create_dir(&brief_dir).unwrap();
    fs::write(dir.join("Notes.BRIEF"), "alpha\n").unwrap();
    fs::write(brief_dir.join("notes.brief"), "alpha\n").unwrap();
    fs::write(brief_dir.join("note.txt"), "alpha\n").unwrap();
    fs::write(brief_dir.join("file.briefing"), "alpha\n").unwrap();
    let mut oracle = Rec::new(entailed);
    for src in [
        "(claim \"alpha\" (witness \"notes.brief\"))",
        "(claim \"alpha\" (witness \"../Notes.BRIEF\"))",
        "(claim \"alpha\" (witness \".brief\"))",
        "(claim \"alpha\" (witness \"note.txt\" \"notes.brief\"))",
    ] {
        let report =
            check(&compiled(src), &brief_dir, DEFAULT_BODY_BYTES, &mut oracle).unwrap();
        assert_eq!(report.claims[0].value, Value::Unknown, "{src}");
        assert_eq!(
            report.claims[0].failure,
            Some(Failure::BriefWitness),
            "{src}"
        );
        assert!(
            write_report(&report).contains(";; briefs can't be witnesses"),
            "{src}"
        );
    }
    assert!(oracle.seen.is_empty());

    let report = check(
        &compiled("(claim \"alpha\" (witness \"file.briefing\"))"),
        &brief_dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(oracle.seen.len(), 1);
}

#[test]
fn a_parent_path_is_read_from_the_brief_directory() {
    let dir = scratch("parent");
    let brief_dir = dir.join("examples");
    fs::create_dir(&brief_dir).unwrap();
    fs::write(dir.join("note.txt"), "alpha\n").unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"alpha\" (witness \"../note.txt\"))"),
        &brief_dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(report.claims[0].cites, vec!["../note.txt".to_string()]);
    assert!(!oracle.seen.is_empty());
}

#[test]
fn a_file_that_entails_the_sentence_discharges_it() {
    let dir = scratch("one");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/search.rs"), "fn search() {}").unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"search finds the window\" (witness \"src/search.rs\"))"),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(report.claims[0].cites, vec!["src/search.rs".to_string()]);
    assert_eq!(oracle.seen.len(), 1);
    assert_eq!(
        oracle.seen[0].state["body"].as_str().unwrap(),
        "fn search() {}"
    );
    assert!(oracle.seen[0].state.assets().is_empty());
}

#[test]
fn a_joint_witness_sends_both_bodies_once() {
    let dir = scratch("joint");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/a.rs"), "aaa").unwrap();
    fs::write(dir.join("src/b.rs"), "bbb").unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"together\" (witness \"src/a.rs\" \"src/b.rs\"))"),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(oracle.seen.len(), 1);
    let files = oracle.seen[0].state["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["body"].as_str().unwrap(), "aaa");
    assert_eq!(files[1]["body"].as_str().unwrap(), "bbb");
    assert!(oracle.seen[0].state.assets().is_empty());
    assert_eq!(
        report.claims[0].cites,
        vec!["src/a.rs".to_string(), "src/b.rs".to_string()]
    );
}

#[test]
fn the_same_file_is_one_state_for_two_witnesses() {
    let dir = scratch("batch");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(entailed);
    check(
        &compiled(
            r#"
(claim "one" (witness "a.rs"))
(claim "two" (witness "a.rs"))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(oracle.seen.len(), 2);
    assert_eq!(oracle.seen[0].state.digest(), oracle.seen[1].state.digest());
}

#[test]
fn a_detail_needs_the_body_and_the_implication() {
    let dir = scratch("detail");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(by_proposition);
    let report = check(
        &compiled(
            r#"
(claim "holds"
  (claim "holds in the file" (witness "a.rs")))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    let detail = &report.claims[0];
    assert_eq!(detail.value, Value::True);
    assert_eq!(detail.children[0].value, Value::True);
    assert_eq!(detail.implication.as_ref().unwrap().value, Value::True);
    let sentences = oracle
        .seen
        .iter()
        .find(|req| req.state.get("sentences").is_some())
        .unwrap();
    assert_eq!(
        sentences.state["sentences"][0].as_str().unwrap(),
        "holds in the file"
    );
    assert_eq!(
        sentences.instructions["proposition"].as_str().unwrap(),
        "holds"
    );
}

#[test]
fn a_true_body_with_a_neutral_implication_stays_undischarged() {
    let dir = scratch("gap");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(|req| {
        if req.state.get("sentences").is_some() {
            neutral(req)
        } else {
            entailed(req)
        }
    });
    let report = check(
        &compiled(
            r#"
(claim "head"
  (claim "leaf" (witness "a.rs")))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    let detail = &report.claims[0];
    assert_eq!(detail.value, Value::Unknown);
    assert_ne!(detail.value, Value::False);
    assert_eq!(detail.children[0].value, Value::True);
    assert_eq!(
        detail.implication.as_ref().unwrap().failure,
        Some(Failure::NotEntailed)
    );
}

#[test]
fn a_broken_subproof_does_not_make_the_head_false() {
    let dir = scratch("broken");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(by_proposition);
    let report = check(
        &compiled(
            r#"
(claim "wrap"
  (not (claim "head"
(claim "nope" (witness "a.rs")))))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    let not = &report.claims[0].children[0];
    assert_eq!(not.children[0].children[0].value, Value::False);
    assert_eq!(not.children[0].value, Value::Unknown);
    assert_eq!(not.value, Value::Unknown);
}

fn route(req: &Classification) -> Answer {
    match req.instructions["proposition"].as_str() {
        Some("route A") | Some("A") => choice("entailed", 0.95),
        Some("route B") | Some("B") => choice("contradicted", 0.95),
        _ => choice("neutral", 0.95),
    }
}

fn x_holds_false(req: &Classification) -> Answer {
    if req.instructions["proposition"].as_str() == Some("X holds") {
        choice("contradicted", 0.95)
    } else {
        choice("neutral", 0.95)
    }
}

#[test]
fn an_or_of_witness_claims_passes_when_one_claim_is_true() {
    let dir = scratch("or-form");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    fs::write(dir.join("b.rs"), "bbb").unwrap();
    let mut oracle = Rec::new(route);
    let report = check(
        &compiled(
            r#"
(or
  (claim "route A" (witness "a.rs"))
  (claim "route B" (witness "b.rs")))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(oracle.seen.len(), 2);
    assert!(oracle
        .seen
        .iter()
        .all(|req| req.state.get("sentences").is_none()));
    let or = &report.claims[0];
    assert_eq!(or.value, Value::True);
    assert_eq!(or.children[0].value, Value::True);
    assert_eq!(or.children[1].value, Value::False);
}

#[test]
fn sibling_claims_are_both_required() {
    let dir = scratch("siblings");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    fs::write(dir.join("b.rs"), "bbb").unwrap();
    let mut oracle = Rec::new(route);
    let report = check(
        &compiled(
            r#"
(claim "route A" (witness "a.rs"))
(claim "route B" (witness "b.rs"))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(report.claims[1].value, Value::False);
    assert!(report.claims.iter().any(|claim| claim.value != Value::True));
}

#[test]
fn a_top_level_not_is_true_only_when_the_claim_is_false() {
    let dir = scratch("not-form");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let src = "(not (claim \"X holds\" (witness \"a.rs\")))";
    let mut oracle = Rec::new(x_holds_false);
    let report = check(&compiled(src), &dir, DEFAULT_BODY_BYTES, &mut oracle).unwrap();
    assert_eq!(oracle.seen.len(), 1);
    assert!(oracle.seen[0].state.get("sentences").is_none());
    assert_eq!(report.claims[0].children[0].value, Value::False);
    assert_eq!(report.claims[0].value, Value::True);
    assert!(!write_report(&report).contains(";; "));

    let mut oracle = Rec::new(neutral);
    let report = check(&compiled(src), &dir, DEFAULT_BODY_BYTES, &mut oracle).unwrap();
    assert_eq!(report.claims[0].children[0].value, Value::Unknown);
    assert_eq!(report.claims[0].value, Value::Unknown);
    assert!(write_report(&report).contains(";; not entailed"));
}

#[test]
fn a_detail_of_an_or_discharges_when_the_or_does() {
    let dir = scratch("detail-or");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    fs::write(dir.join("b.rs"), "bbb").unwrap();
    let mut oracle = Rec::new(route);
    let report = check(
        &compiled(
            r#"
(detail
  (or
(claim "A" (witness "a.rs"))
(claim "B" (witness "b.rs"))))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    let detail = &report.claims[0];
    assert_eq!(detail.value, Value::True);
    assert_eq!(detail.children[0].value, Value::True);
    assert_eq!(detail.children[0].children[1].value, Value::False);
}

#[test]
fn negation_of_a_contradicted_witness_is_true() {
    let dir = scratch("absent");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(by_proposition);
    let report = check(
        &compiled("(claim \"outer\" (not (claim \"nope\" (witness \"a.rs\"))))"),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    let not = &report.claims[0].children[0];
    assert_eq!(not.children[0].value, Value::False);
    assert_eq!(not.value, Value::True);
}

#[test]
fn an_outer_detail_sees_the_inner_head() {
    let dir = scratch("nested");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(by_proposition);
    check(
        &compiled(
            r#"
(claim "outer"
  (claim "inner"
(claim "holds in the file" (witness "a.rs"))))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    let outer = oracle
        .seen
        .iter()
        .find(|req| req.instructions["proposition"].as_str() == Some("outer"))
        .unwrap();
    assert_eq!(outer.state["sentences"][0].as_str().unwrap(), "inner");
}

#[test]
fn a_long_file_discharges_on_the_part_that_entails_it() {
    let dir = scratch("parts");
    fs::write(dir.join("big.rs"), "aaaa\nbbbb\ncc").unwrap();
    let mut oracle = Rec::new(|req| {
        let part = req.state.get("part").and_then(|value| value.as_u64());
        if part == Some(2) {
            choice("entailed", 0.95)
        } else {
            choice("neutral", 0.95)
        }
    });
    let report = check(
        &compiled("(claim \"in the second part\" (witness \"big.rs\"))"),
        &dir,
        8,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(oracle.seen.len(), 2);
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(report.claims[0].cites, vec!["big.rs part 2/2".to_string()]);
    assert!(write_report(&report).contains("big.rs part 2/2"));
}

#[test]
fn a_joint_witness_over_a_long_file_is_too_large() {
    let dir = scratch("joint-large");
    fs::write(dir.join("big.rs"), "aaaaaaaaaa").unwrap();
    fs::write(dir.join("small.rs"), "bb").unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"both\" (witness \"big.rs\" \"small.rs\"))"),
        &dir,
        8,
        &mut oracle,
    )
    .unwrap();
    assert!(oracle.seen.is_empty());
    assert_eq!(report.claims[0].failure, Some(Failure::TooLarge));
    assert_eq!(report.claims[0].value, Value::Unknown);
}

#[test]
fn entailed_under_the_bar_does_not_discharge() {
    let dir = scratch("bar");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(|_| Answer {
        choice: "entailed".to_string(),
        confidence: 0.84,
        probabilities: Some(std::collections::BTreeMap::from([
            ("entailed".to_string(), 0.89),
            ("contradicted".to_string(), 0.04),
            ("neutral".to_string(), 0.07),
        ])),
        noul: None,
    });
    let report = check(
        &compiled("(claim \"leaf\" (witness \"a.rs\"))"),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::Unknown);
    assert_eq!(report.claims[0].failure, Some(Failure::NotEntailed));
    let verdict = report.claims[0].verdict.as_ref().expect("verdict");
    assert_eq!(verdict.kind, VerdictKind::Entailed);
    assert_eq!(verdict.confidence, 0.84);
    assert!(
        write_report(&report)
            .contains(";; not entailed (conf 0.84; e=0.89 c=0.04 n=0.07)"),
        "{}",
        write_report(&report)
    );
}

#[test]
fn a_lemma_use_takes_the_proved_value() {
    let dir = scratch("lemma");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(by_proposition);
    let report = check(
        &compiled(
            r#"
(sense lemma-1 "lemma holds")
(sense theorem "theorem holds")
(claim (theorem)
  (lemma-1))
(claim (lemma-1)
  (claim "holds in the file" (witness "a.rs")))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(oracle.seen.len(), 3);
    let theorem_step = oracle
        .seen
        .iter()
        .find(|req| req.instructions["proposition"].as_str() == Some("theorem holds"))
        .unwrap();
    assert_eq!(
        theorem_step.state["sentences"][0].as_str().unwrap(),
        "lemma holds"
    );
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(report.claims[0].children[0].value, Value::True);
    assert!(report.claims[0].children[0].children.is_empty());
    assert_eq!(report.claims[0].children[0].failure, None);
    assert_eq!(report.claims[1].value, Value::True);
}

#[test]
fn an_undischarged_lemma_use_stays_unknown() {
    let dir = scratch("lemma-open");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(by_proposition);
    let report = check(
        &compiled(
            r#"
(claim "theorem holds"
  "lemma")
(claim "lemma"
  (claim "nope" (witness "a.rs")))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[1].value, Value::Unknown);
    assert_eq!(report.claims[0].children[0].value, Value::Unknown);
    assert_eq!(report.claims[0].children[0].failure, None);
    assert_eq!(report.claims[0].value, Value::Unknown);
    assert!(!write_report(&report).contains("unpinned"));
}

#[test]
fn split_body_keeps_lines_and_a_long_line_and_a_wide_character() {
    assert_eq!(
        split_body("aaaa\nbbbb\ncc", 8),
        vec!["aaaa\n".to_string(), "bbbb\ncc".to_string()]
    );
    assert_eq!(
        split_body("abcdefghij", 4),
        vec!["abcd".to_string(), "efgh".to_string(), "ij".to_string()]
    );
    assert_eq!(
        split_body("ééé", 3),
        vec!["é".to_string(), "é".to_string(), "é".to_string()]
    );
    let joined = split_body("aaaa\nbbbb\ncc", 8).concat();
    assert_eq!(joined, "aaaa\nbbbb\ncc");
}

#[test]
fn an_assumption_discharges_a_citing_claim_without_a_file_question() {
    let dir = scratch("assume");
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled(
            r#"
(assume "the file is small")
(claim "the brief may treat the file as small" "the file is small")
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(oracle.seen.len(), 1);
    assert!(oracle.seen[0].state.get("sentences").is_some());
    assert_eq!(
        oracle.seen[0].state["sentences"][0].as_str().unwrap(),
        "the file is small"
    );
    assert!(report.claims[0].assumed);
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(report.claims[1].value, Value::True);
    assert!(oracle.seen[0].state.get("path").is_none());
}

#[test]
fn a_contradicted_implication_makes_the_claim_false() {
    let dir = scratch("idb-false");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(by_proposition);
    let report = check(
        &compiled(
            "(claim \"outer\" (not (claim \"nope\" (claim \"holds in the file\" (witness \"a.rs\")))))",
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    let not = &report.claims[0].children[0];
    let claim = &not.children[0];
    assert_eq!(claim.children[0].value, Value::True);
    assert_eq!(claim.value, Value::False);
    assert_eq!(claim.failure, Some(Failure::Contradicted));
    assert_eq!(not.value, Value::True);
}

#[test]
fn a_failed_support_keeps_a_contradicted_claim_unknown() {
    let dir = scratch("idb-open");
    fs::write(dir.join("a.rs"), "aaa").unwrap();
    let mut oracle = Rec::new(by_proposition);
    let report = check(
        &compiled("(claim \"nope\" (claim \"nope too\" (witness \"a.rs\")))"),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    let claim = &report.claims[0];
    assert_eq!(claim.children[0].value, Value::False);
    assert_eq!(claim.value, Value::Unknown);
    assert_eq!(claim.failure, None);
}

fn rejected_image(label: &str, name: &str, bytes: &[u8], failure: Failure, comment: &str) {
    let dir = scratch(label);
    fs::write(dir.join(name), bytes).unwrap();
    let mut oracle = Rec::new(entailed);
    let src = format!("(claim \"shot\" (witness \"{name}\"))");
    let report = check(&compiled(&src), &dir, 32, &mut oracle).unwrap();
    assert!(oracle.seen.is_empty(), "{label}");
    assert_eq!(report.claims[0].failure, Some(failure), "{label}");
    assert_eq!(report.claims[0].value, Value::Unknown, "{label}");
    assert!(write_report(&report).contains(comment), "{label}");
}

#[test]
fn a_png_witness_sends_one_asset_and_is_not_sliced() {
    use crate::oracle::image::{synthetic_png, ImageFormat};
    let dir = scratch("png");
    let png = synthetic_png(280, 280);
    fs::write(dir.join("shot.png"), &png).unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"the shot\" (witness \"shot.png\"))"),
        &dir,
        32,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(oracle.seen.len(), 1);
    let state = &oracle.seen[0].state;
    assert!(state.get("part").is_none());
    assert_eq!(state["path"], "shot.png");
    let reference = state["body"].as_str().unwrap();
    assert!(reference.starts_with("img-"));
    assert_eq!(reference.len(), 4 + 64);
    assert_eq!(state.assets().len(), 1);
    assert_eq!(state.assets()[0].reference(), reference);
    assert_eq!(state.assets()[0].format(), ImageFormat::Png);
    assert_eq!(state.assets()[0].bytes(), png.as_slice());
}

#[test]
fn an_oversized_png_is_scaled_and_sent() {
    use crate::oracle::image::solid_png;
    let dir = scratch("scaled-png");
    let png = solid_png(2000, 1000);
    let path = dir.join("shot.png");
    fs::write(&path, &png).unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"the shot\" (witness \"shot.png\"))"),
        &dir,
        32,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert!(report.claims[0].failure.is_none());
    assert_eq!(oracle.seen.len(), 1);
    assert!(oracle.seen[0].state.get("part").is_none());
    assert_eq!(oracle.seen[0].state["path"], "shot.png");
    assert_ne!(oracle.seen[0].state.assets()[0].bytes(), png.as_slice());
    assert_eq!(fs::read(&path).unwrap(), png);
}

#[test]
fn a_jpeg_witness_uses_the_jpg_format() {
    use crate::oracle::image::{synthetic_jpeg, ImageFormat};
    let dir = scratch("jpeg");
    fs::write(dir.join("shot.jpeg"), synthetic_jpeg(280, 280)).unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"the shot\" (witness \"shot.jpeg\"))"),
        &dir,
        32,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(oracle.seen.len(), 1);
    assert!(oracle.seen[0].state.get("part").is_none());
    assert_eq!(oracle.seen[0].state["path"], "shot.jpeg");
    assert_eq!(oracle.seen[0].state.assets()[0].format(), ImageFormat::Jpeg);
    assert_eq!(oracle.seen[0].state.assets()[0].format().as_str(), "jpg");
}

#[test]
fn a_joint_witness_keeps_text_beside_one_image() {
    use crate::oracle::image::synthetic_png;
    let dir = scratch("joint-image");
    fs::write(dir.join("note.txt"), "hello").unwrap();
    fs::write(dir.join("shot.png"), synthetic_png(280, 280)).unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"together\" (witness \"note.txt\" \"shot.png\"))"),
        &dir,
        32,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(oracle.seen.len(), 1);
    let state = &oracle.seen[0].state;
    assert!(state.get("part").is_none());
    let files = state["files"].as_array().unwrap();
    assert_eq!(files[0]["body"].as_str().unwrap(), "hello");
    assert!(files[1]["body"].as_str().unwrap().starts_with("img-"));
    assert_eq!(state.assets().len(), 1);
    assert_eq!(
        state.assets()[0].reference(),
        files[1]["body"].as_str().unwrap()
    );
}

#[test]
fn two_copies_of_one_image_are_one_asset() {
    use crate::oracle::image::synthetic_png;
    let dir = scratch("dedup");
    let png = synthetic_png(280, 280);
    fs::write(dir.join("a.png"), &png).unwrap();
    fs::write(dir.join("b.png"), &png).unwrap();
    let mut oracle = Rec::new(entailed);
    check(
        &compiled("(claim \"same\" (witness \"a.png\" \"b.png\"))"),
        &dir,
        32,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(oracle.seen.len(), 1);
    let state = &oracle.seen[0].state;
    let files = state["files"].as_array().unwrap();
    assert_eq!(files[0]["body"], files[1]["body"]);
    assert_ne!(files[0]["path"], files[1]["path"]);
    assert_eq!(state.assets().len(), 1);
    assert_eq!(
        state.assets()[0].reference(),
        files[0]["body"].as_str().unwrap()
    );
}

#[test]
fn a_rejected_image_is_not_sent() {
    use crate::oracle::image::{synthetic_jpeg, synthetic_png};
    rejected_image(
        "tiny-image",
        "shot.png",
        &synthetic_png(100, 100),
        Failure::ImageTooSmall,
        ";; image too small",
    );
    rejected_image(
        "huge-image",
        "shot.png",
        &synthetic_png(4000, 4000),
        Failure::ImageTooLarge,
        ";; image too large",
    );
    rejected_image(
        "mislabeled-image",
        "shot.png",
        &synthetic_jpeg(280, 280),
        Failure::UnsupportedImage,
        ";; unsupported image",
    );
    rejected_image(
        "text-png",
        "shot.png",
        b"not an image",
        Failure::UnsupportedImage,
        ";; unsupported image",
    );
}

#[test]
fn an_image_over_sixteen_mebibytes_is_too_large() {
    let dir = scratch("huge-file");
    let path = dir.join("big.png");
    let file = fs::File::create(&path).unwrap();
    file.set_len(MAX_IMAGE_BYTES as u64 + 1).unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled("(claim \"shot\" (witness \"big.png\"))"),
        &dir,
        32,
        &mut oracle,
    )
    .unwrap();
    assert!(oracle.seen.is_empty());
    assert_eq!(report.claims[0].failure, Some(Failure::ImageTooLarge));
    assert!(write_report(&report).contains(";; image too large"));
}

#[test]
fn a_dollar_witness_reads_the_bound_file() {
    let dir = scratch("dollar");
    let file = dir.join("note.txt");
    fs::write(&file, "alpha\n").unwrap();
    let bound = BoundFile {
        cite: "note.txt".to_string(),
        path: file,
    };
    let mut oracle = Rec::new(entailed);
    let report = check_bound(
        &compiled("(claim \"alpha\" (witness $))"),
        Path::new("/tmp"),
        DEFAULT_BODY_BYTES,
        Some(&bound),
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(oracle.seen.len(), 1);
    assert_eq!(oracle.seen[0].state["path"], "note.txt");
    assert_eq!(oracle.seen[0].state["body"], "alpha\n");
}

#[test]
fn a_dollar_without_a_file_submits_nothing() {
    let mut oracle = Rec::new(entailed);
    let err = match submit(
        &compiled("(claim \"alpha\" (witness $))"),
        Path::new("."),
        DEFAULT_BODY_BYTES,
        None,
        &mut oracle,
    ) {
        Err(err) => err,
        Ok(_) => panic!("`$` without a file submitted tickets"),
    };
    assert!(err.to_string().contains("`$` needs a file"), "{err}");
    assert!(oracle.seen.is_empty());
}

#[test]
fn a_file_without_a_dollar_submits_nothing() {
    let bound = BoundFile {
        cite: "note.txt".to_string(),
        path: PathBuf::from("note.txt"),
    };
    let mut oracle = Rec::new(entailed);
    let err = match submit(
        &compiled("(claim \"alpha\" (witness \"note.txt\"))"),
        Path::new("."),
        DEFAULT_BODY_BYTES,
        Some(&bound),
        &mut oracle,
    ) {
        Err(err) => err,
        Ok(_) => panic!("a file without `$` submitted tickets"),
    };
    assert!(
        err.to_string().contains("a file needs `(witness $)`"),
        "{err}"
    );
    assert!(oracle.seen.is_empty());
}

#[test]
fn a_term_is_shown_by_its_name_and_asked_by_its_text() {
    let dir = scratch("term");
    fs::write(dir.join("logic.py"), "output_table_names\n").unwrap();
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled(
            r#"
(name LogicReasoner)
(term LogicOutputTables "the tables named in a logic block's output_table_names")
(sense creates "{reasoner} plans deploy units that create {object}")
(claim (creates LogicReasoner LogicOutputTables)
  (witness "logic.py"))
(claim "the plan names those tables"
  (creates LogicReasoner LogicOutputTables))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(
        report.claims[0].text,
        "LogicReasoner plans deploy units that create LogicOutputTables"
    );
    assert_eq!(
        report.claims[0].expanded.as_deref(),
        Some("LogicReasoner plans deploy units that create the tables named in a logic block's output_table_names")
    );
    assert_eq!(
        oracle.seen[0].instructions["proposition"].as_str().unwrap(),
        "LogicReasoner plans deploy units that create the tables named in a logic block's output_table_names"
    );
    let premises = oracle
        .seen
        .iter()
        .find(|req| req.state.get("sentences").is_some())
        .unwrap();
    assert_eq!(
        premises.state["sentences"][0].as_str().unwrap(),
        "LogicReasoner plans deploy units that create the tables named in a logic block's output_table_names"
    );
    assert!(write_report(&report)
        .contains("LogicReasoner plans deploy units that create LogicOutputTables"));
    assert!(!write_report(&report).contains("output_table_names"));

    let mut neutral_oracle = Rec::new(neutral);
    let failing = check(
        &compiled(
            r#"
(name LogicReasoner)
(term LogicOutputTables "the tables named in a logic block's output_table_names")
(sense creates "{reasoner} plans deploy units that create {object}")
(claim (creates LogicReasoner LogicOutputTables)
  (witness "logic.py"))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut neutral_oracle,
    )
    .unwrap();
    let failing_out = write_report(&failing);
    assert!(
        failing_out.contains(
            ";; expanded: LogicReasoner plans deploy units that create the tables named in a logic block's output_table_names"
        ),
        "{failing_out}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn define_evaluates_deterministically_and_passes_sense_to_implications() {
    let dir = scratch("define");
    fs::write(dir.join("cust.txt"), "Acme is a customer\n").unwrap();
    fs::write(dir.join("sales.txt"), "Acme sales\n").unwrap();
    let mut oracle = Rec::new(|req| {
        let prop = req.instructions["proposition"].as_str().unwrap_or("");
        if prop.contains("Acme") {
            choice("entailed", 0.95)
        } else {
            choice("contradicted", 0.95)
        }
    });
    let report = check(
        &compiled(
            r#"
(name Acme)
(name Globex)
(sense customer "{c} is a customer")
(sense hv "{c} is a high-value customer")
(define (hv c)
  (and (customer c) ("{c} has > $25M sales" c)))

(claim (customer Acme) (witness "cust.txt"))
(claim ("{c} has > $25M sales" Acme) (witness "sales.txt"))
(claim (customer Globex) (witness "cust.txt"))
(claim ("{c} has > $25M sales" Globex) (witness "sales.txt"))

(claim "Acme gets priority" (hv Acme))
(not (hv Globex))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[4].value, Value::True);
    assert_eq!(report.claims[5].value, Value::True);
    let implications: Vec<_> = oracle
        .seen
        .iter()
        .filter(|req| req.state.get("sentences").is_some())
        .collect();
    assert_eq!(implications.len(), 1);
    assert_eq!(
        implications[0].state["sentences"][0].as_str().unwrap(),
        "Acme is a high-value customer"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ground_checks_imported_certificate_once_and_enforces_soundness() {
    let dir = scratch("ground-linked");
    fs::create_dir_all(dir.join("generators/hv")).unwrap();
    fs::create_dir_all(dir.join("analysis")).unwrap();
    fs::write(dir.join("generators/hv/query.sql"), "SELECT ...\n").unwrap();
    fs::write(
        dir.join("generators/hv/out.csv"),
        "customer_id,is_high_value\nAcme,true\nGlobex,false\n",
    )
    .unwrap();

    let files = vec![
        crate::Loaded {
            path: "ontology.brief".into(),
            program: parse(
                r#"
(ns acme.ontology)
(sense customer "{c} is a customer")
(sense hv "{c} is a high-value customer")
(define (hv c)
  (and (customer c) ("{c} has > $25M sales" c)))
"#,
            )
            .unwrap(),
        },
        crate::Loaded {
            path: "generators/hv/certificate.brief".into(),
            program: parse(
                r#"
(ns generators.hv (:require [acme.ontology :refer [hv]]))
(claim "query.sql selects hv customers" (witness "query.sql"))
(assume "out.csv is up to date")
(ground (implies (witness "out.csv") (hv c))
  (and "query.sql selects hv customers" "out.csv is up to date"))
"#,
            )
            .unwrap(),
        },
    ];
    let entry = parse(
        r#"
(ns acme.analysis
  (:require [acme.ontology :refer [hv]] [generators.hv]))
(name Acme)
(name Globex)
(and (hv Acme))
(and (hv Globex))
"#,
    )
    .unwrap();
    let compiled = crate::link(&entry, Some("analysis/decision.brief"), &files).unwrap();

    let mut oracle = Rec::new(|req| {
        let prop = req.instructions["proposition"].as_str().unwrap_or("");
        if prop.starts_with("Globex") {
            choice("contradicted", 0.95)
        } else {
            choice("entailed", 0.95)
        }
    });
    let report = check(
        &compiled.claims,
        &dir.join("analysis"),
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(report.claims[1].value, Value::Unknown);

    // Certificate checked once (1 witness for query.sql + 2 forall implications),
    // plus 2 instance checks against out.csv (Acme, Globex) = 5 total questions.
    let cert_questions = oracle
        .seen
        .iter()
        .filter(|req| {
            req.instructions["proposition"]
                .as_str()
                .is_some_and(|p| p.starts_with("For all c,"))
        })
        .count();
    assert_eq!(cert_questions, 2);
    assert_eq!(oracle.seen.len(), 5);

    // When the certificate fails, even an entailed witness stays Unknown.
    let mut failing_cert = Rec::new(|req| {
        let prop = req.instructions["proposition"].as_str().unwrap_or("");
        if prop.starts_with("For all c,") {
            choice("neutral", 0.95)
        } else {
            choice("entailed", 0.95)
        }
    });
    let failed = check(
        &compiled.claims,
        &dir.join("analysis"),
        DEFAULT_BODY_BYTES,
        &mut failing_cert,
    )
    .unwrap();
    assert_eq!(failed.claims[0].value, Value::Unknown);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bodyless_define_is_true_without_oracle_calls_and_supports_implications() {
    let dir = scratch("bodyless-define");
    let mut oracle = Rec::new(entailed);
    let report = check(
        &compiled(
            r#"
(name CorporateAction)
(name Merger)
(sense is_a "{X} is a sub-type of {Y}")
(requirement (is_a Merger CorporateAction))
(and (is_a Merger CorporateAction))
(claim "mergers are corporate actions" (is_a Merger CorporateAction))
"#,
        ),
        &dir,
        DEFAULT_BODY_BYTES,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(report.claims[1].value, Value::True);
    assert_eq!(oracle.seen.len(), 1);
    assert_eq!(
        oracle.seen[0].state["sentences"][0].as_str().unwrap(),
        "Merger is a sub-type of CorporateAction"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn certify_dependency_failure_blocks_downstream_certify_and_ground() {
    use crate::compiler::{link, Loaded};
    let dir = scratch("certify-deps");
    fs::create_dir_all(dir.join("impl")).unwrap();
    fs::create_dir_all(dir.join("run")).unwrap();
    fs::create_dir_all(dir.join("analysis")).unwrap();
    fs::write(dir.join("impl/cancel.py"), "canceled = odd_chain\n").unwrap();
    fs::write(dir.join("impl/ibor.py"), "erased = canceled & canceled_by\n").unwrap();
    fs::write(dir.join("run/erased.csv"), "tx,cancel\nTX1,C1\n").unwrap();

    let files = vec![
        Loaded {
            path: "ontology.brief".into(),
            program: parse(
                r#"
(ns acme.ibor)
(sense stacked "{Transaction} has {Count} cancels stacked on it")
(sense is_odd "{Count} is odd")
(sense canceled_by "{Transaction} is canceled by {Cancel}")
(sense canceled "{Transaction} is canceled")
(sense erased "{Transaction} is erased by {Cancel}")
(define (canceled t) (exists [n] (and (stacked t n) (is_odd n))))
(define (erased t c) (and (canceled t) (canceled_by t c)))
"#,
            )
            .unwrap(),
        },
        Loaded {
            path: "impl/cert.brief".into(),
            program: parse(
                r#"
(ns acme.ibor.impl (:require [acme.ibor :refer :all]))
(certify (canceled t) (witness "cancel.py"))
(certify (erased t c) (witness "ibor.py"))
"#,
            )
            .unwrap(),
        },
        Loaded {
            path: "run/ground.brief".into(),
            program: parse(
                r#"
(ns acme.ibor.run
  (:require
[acme.ibor :refer :all]
[acme.ibor.impl]))
(ground (implies (witness "erased.csv") (erased t c))
  (witness "../impl/ibor.py"))
"#,
            )
            .unwrap(),
        },
    ];
    let decision = parse(
        r#"
(ns acme.decision
  (:require
[acme.ibor :refer :all]
[acme.ibor.run]))
(name TX1)
(name C1)
(and (erased TX1 C1))
"#,
    )
    .unwrap();
    let compiled = link(&decision, Some("analysis/decision.brief"), &files).unwrap();

    let mut all_pass = Rec::new(entailed);
    let ok = check(
        &compiled.claims,
        &dir.join("analysis"),
        DEFAULT_BODY_BYTES,
        &mut all_pass,
    )
    .unwrap();
    assert_eq!(ok.claims[0].value, Value::True);

    // If the upstream `canceled` certify fails, `erased` certify, `ground`, and `(erased TX1 C1)` all fail closed.
    let mut bad_cancel = Rec::new(|req| {
        let prop = req.instructions["proposition"].as_str().unwrap_or("");
        if prop.contains("is canceled if and only if") {
            choice("contradicted", 0.95)
        } else {
            choice("entailed", 0.95)
        }
    });
    let blocked = check(
        &compiled.claims,
        &dir.join("analysis"),
        DEFAULT_BODY_BYTES,
        &mut bad_cancel,
    )
    .unwrap();
    assert_eq!(blocked.claims[0].value, Value::Unknown);
    assert_eq!(
        blocked.claims[0].children[0].failure,
        Some(Failure::CertificateFailed {
            cert: "certify:acme.ibor.impl:acme.ibor/canceled".into(),
        })
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn named_dollar_witnesses_resolve_file_and_dir_and_reject_missing_or_brief() {
    let dir = scratch("named-dollars");
    let run_dir = dir.join("run-1");
    fs::create_dir_all(&run_dir).unwrap();
    let diff_file = dir.join("patch.diff");
    fs::write(&diff_file, "+hello\n").unwrap();
    fs::write(run_dir.join("out.csv"), "customer_id\nAcme\n").unwrap();
    let brief_file = dir.join("model.brief");
    fs::write(&brief_file, "(assume \"x\")\n").unwrap();

    let program = parse(
        r#"
(name $customer)
(claim ("{c} is in out.csv" $customer) (witness $run/out.csv))
(claim "diff adds hello" (witness $diff))
"#,
    )
    .unwrap();
    let bindings = HashMap::from([("customer".to_string(), "Acme".to_string())]);
    let compiled = crate::compile_with_bindings(&program, &bindings).unwrap();

    // Missing `$run` / `$diff` binding fails before submitting any oracle calls.
    let mut oracle = Rec::new(entailed);
    let err = check_bound_with(
        &compiled.claims,
        &dir,
        DEFAULT_BODY_BYTES,
        &BoundWitnesses::default(),
        &mut oracle,
    )
    .unwrap_err();
    assert!(matches!(err, CheckError::Bind(_)), "{err:?}");
    assert!(oracle.seen.is_empty());

    // Bound file and bound directory both discharge; dir subpath cites only `out.csv`.
    let bound = BoundWitnesses {
        default: None,
        named: HashMap::from([
            ("run".to_string(), run_dir.clone()),
            ("diff".to_string(), diff_file.clone()),
        ]),
    };
    let mut oracle = Rec::new(entailed);
    let report =
        check_bound_with(&compiled.claims, &dir, DEFAULT_BODY_BYTES, &bound, &mut oracle)
            .unwrap();
    assert_eq!(report.claims[0].text, "Acme is in out.csv");
    assert_eq!(report.claims[0].value, Value::True);
    assert_eq!(report.claims[0].cites, vec!["out.csv"]);
    assert_eq!(report.claims[1].value, Value::True);
    assert_eq!(oracle.seen[0].state["path"], serde_json::json!("out.csv"));

    // Binding `$diff` to a `.brief` file is rejected as a brief witness.
    let bad_bound = BoundWitnesses {
        default: None,
        named: HashMap::from([
            ("run".to_string(), run_dir),
            ("diff".to_string(), brief_file),
        ]),
    };
    let mut oracle = Rec::new(entailed);
    let report = check_bound_with(
        &compiled.claims,
        &dir,
        DEFAULT_BODY_BYTES,
        &bad_bound,
        &mut oracle,
    )
    .unwrap();
    assert_eq!(report.claims[1].failure, Some(Failure::BriefWitness));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ground_mode_controls_false_and_true_propagation() {
    let dir = scratch("ground-modes");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("collector.py"), "ok\n").unwrap();
    fs::write(dir.join("witness.json"), "{}\n").unwrap();

    let src = |contract: &str| {
        format!(
            r#"
(name Oracle)
(sense changes_trait "this diff changes the {{t}} trait")
(define (changes_trait t) ("{{t}} signature changed" t))
(ground {contract} (witness "collector.py"))
(or (changes_trait Oracle))
"#
        )
    };

    // Helper: cert passes (entailed), witness returns `wit_choice`.
    let eval_with = |contract: &str, wit_choice: fn(&Classification) -> Answer| -> Value {
        let compiled = crate::compile(&parse(&src(contract)).unwrap()).unwrap();
        let mut oracle = Rec::new(wit_choice);
        let report = check(&compiled.claims, &dir, DEFAULT_BODY_BYTES, &mut oracle).unwrap();
        report.claims[1].value
    };

    let cert_ok_wit_false = |req: &Classification| {
        if req.state["path"] == "collector.py" {
            choice("entailed", 0.95)
        } else {
            choice("contradicted", 0.95)
        }
    };
    let cert_ok_wit_true = |_: &Classification| choice("entailed", 0.95);
    let cert_fail_wit_false = |req: &Classification| {
        if req.state["path"] == "collector.py" {
            choice("neutral", 0.50)
        } else {
            choice("contradicted", 0.95)
        }
    };

    // Positive (implies): True -> True, False -> Unknown.
    let pos = "(implies (witness \"witness.json\") (changes_trait t))";
    assert_eq!(eval_with(pos, cert_ok_wit_true), Value::True);
    assert_eq!(eval_with(pos, cert_ok_wit_false), Value::Unknown);

    // Negative (implies not): False -> False, True -> Unknown.
    let neg = "(implies (witness \"witness.json\") (not (changes_trait t)))";
    assert_eq!(eval_with(neg, cert_ok_wit_false), Value::False);
    assert_eq!(eval_with(neg, cert_ok_wit_true), Value::Unknown);

    // Iff: True -> True, False -> False, failed cert -> Unknown.
    let iff = "(iff (witness \"witness.json\") (changes_trait t))";
    assert_eq!(eval_with(iff, cert_ok_wit_true), Value::True);
    assert_eq!(eval_with(iff, cert_ok_wit_false), Value::False);
    assert_eq!(eval_with(iff, cert_fail_wit_false), Value::Unknown);

    let _ = fs::remove_dir_all(&dir);
}
