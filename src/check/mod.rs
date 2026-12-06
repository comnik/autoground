//! (Re-)check all claims in a brief.
//!
//! A witness can cite one or more paths. Paths are relative to the brief. $ in place of a
//! path is bound to a specific file `check` is called on at runtime.
//!
//! A claim can be supported directly by a witness, or indirectly through other claims.
//!
//! A witness larger than the body budget is sliced into parts. The claim is discharged when
//! any one part entails the sentence. If no part is sufficient on its own, then the user is
//! forced to split the file into more coherent pieces. An image witness is one PNG or JPEG
//! and is never broken into parts. A witness may mix text and images; the text still has to
//! fit in one state. A witness that cites a `.brief` is rejected. A brief is a model, not
//! evidence.
//!
//! Each claim is only judged once, no matter how many other claims reference it.
//!
//! `and`, `or`, and `not` are evaluated deterministically.

pub mod strategy;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{json, Value as Json};

use crate::oracle::image::{image_asset, image_extension, Asset, ImageError, MAX_IMAGE_BYTES};
use crate::oracle::{Answer, Classification, Oracle, OracleError, Ticket};
use crate::syntax::{parse_dollar_witness, GroundMode, Proposition, Sentence, Support};
use crate::universe::{Filesystem, GivenFile, Universe, UniverseError};
use crate::value::Value;

use strategy::{DefaultStrategy, Verdict, VerdictKind};

/// Largest body sent in one request.
pub const DEFAULT_BODY_BYTES: usize = 128 * 1024;

/// A single file larger than this is too large to slice.
///
/// Sixty-four parts at the default body budget. Each part is its own request,
/// and the run cap is one cent.
pub(crate) const MAX_SLICED_BYTES: usize = DEFAULT_BODY_BYTES.saturating_mul(64);

const IMPLICATION_TEXT: &str = "sentences entail this claim";

/// Why a step did not discharge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// A sentence with no witness and no detail anywhere in the brief.
    Unpinned,
    /// A cited path does not resolve to a file.
    MissingFile { path: String },
    /// The cited bodies do not fit in one state, and this witness cannot be sliced.
    TooLarge,
    /// Neutral, or a polarity under the trust bar.
    NotEntailed,
    /// The files, or the body sentences, contradict the sentence at the bar.
    Contradicted,
    /// A witness cites a `.brief` file. A brief is a model, not evidence.
    BriefWitness,
    /// The cited image is not a PNG or JPEG this check can send.
    UnsupportedImage,
    /// The cited image is under the size the model accepts.
    ImageTooSmall,
    /// The cited image is over the size the model accepts.
    ImageTooLarge,
    /// A required `certify` or `ground` certificate failed.
    CertificateFailed { cert: String },
}

impl Failure {
    pub fn label(&self) -> String {
        match self {
            Failure::Unpinned => "unpinned".to_string(),
            Failure::MissingFile { path } => format!("missing file {path}"),
            Failure::TooLarge => "too large".to_string(),
            Failure::NotEntailed => "not entailed".to_string(),
            Failure::Contradicted => "contradicted".to_string(),
            Failure::BriefWitness => "briefs can't be witnesses".to_string(),
            Failure::UnsupportedImage => "unsupported image".to_string(),
            Failure::ImageTooSmall => "image too small".to_string(),
            Failure::ImageTooLarge => "image too large".to_string(),
            Failure::CertificateFailed { cert } => format!("certificate failed: {cert}"),
        }
    }
}

/// One node of the checked proof.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub text: String,
    /// Expanded sentence sent to the oracle when a `term` was substituted.
    pub expanded: Option<String>,
    pub value: Value,
    pub failure: Option<Failure>,
    pub verdict: Option<Verdict>,
    /// Paths, or part ids, that this judgement cites.
    pub cites: Vec<String>,
    pub children: Vec<Node>,
    /// The body ⇒ head judgement of an IDB claim, printed after [`Node::children`].
    pub implication: Option<Box<Node>>,
    /// The sentence was assumed. Check did not compare it to a file.
    pub assumed: bool,
}

pub(crate) fn format_failure(failure: &Failure, verdict: Option<&Verdict>) -> String {
    let label = failure.label();
    let Some(verdict) = verdict else {
        return label;
    };
    if !matches!(failure, Failure::NotEntailed | Failure::Contradicted) {
        return label;
    }
    if let Some(probs) = &verdict.probabilities {
        if let (Some(e), Some(c), Some(n)) = (
            probs.get("entailed"),
            probs.get("contradicted"),
            probs.get("neutral"),
        ) {
            return format!(
                "{label} (conf {:.2}; e={e:.2} c={c:.2} n={n:.2})",
                verdict.confidence
            );
        }
    }
    format!(
        "{label} ({}, conf {:.2})",
        verdict.kind.as_str(),
        verdict.confidence
    )
}

/// A checked brief.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub claims: Vec<Node>,
}

#[derive(Debug)]
pub enum CheckError {
    Oracle(OracleError),
    Io(String),
    /// `$` was used without a file, or a file was given to a brief with no `$`.
    Bind(String),
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckError::Oracle(err) => write!(f, "{err}"),
            CheckError::Io(err) | CheckError::Bind(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for CheckError {}

impl From<OracleError> for CheckError {
    fn from(err: OracleError) -> Self {
        CheckError::Oracle(err)
    }
}

/// Files check opens. `tree` is the brief's directory. `given` is `$`. `named` maps `$name`.
struct Sources<'a> {
    tree: &'a Filesystem,
    given: Option<&'a GivenFile>,
    named: &'a HashMap<String, PathBuf>,
}

/// The file every `(witness $)` reads.
#[derive(Debug, Clone)]
pub struct BoundFile {
    /// Path named in the oracle state and in the proof's cites.
    pub cite: String,
    /// Opened as given. An absolute path is this file, not a missing witness.
    pub path: PathBuf,
}

/// Runtime witness bindings for `$`, `$name`, and `$name/rel` paths.
#[derive(Debug, Clone, Default)]
pub struct BoundWitnesses {
    pub default: Option<BoundFile>,
    pub named: HashMap<String, PathBuf>,
}

struct PreparedCert {
    cert_ids: Vec<String>,
    work: Vec<Work>,
    defs: HashSet<String>,
}

/// Tickets enqueued for one brief, in the order [`Prepared::settle`] reads answers.
pub struct Prepared {
    work: Vec<Work>,
    defs: HashSet<String>,
    imported_certs: Vec<PreparedCert>,
    tickets: Vec<Ticket>,
}

impl Prepared {
    pub fn tickets(&self) -> &[Ticket] {
        &self.tickets
    }

    /// `answers` follows [`Prepared::tickets`]. An oracle error fails the report.
    pub fn settle(self, answers: &[Result<Answer, OracleError>]) -> Result<Report, CheckError> {
        let mut cursor = 0;
        let mut cert_seed: HashMap<String, Value> = HashMap::new();
        let mut cert_roots: HashMap<String, String> = HashMap::new();
        for cert in self.imported_certs {
            let mut cert_judged = Vec::with_capacity(cert.work.len());
            for item in cert.work {
                cert_judged.push(settle(item, answers, &mut cursor)?);
            }
            let cert_lemmas = lemma_values_with_seed(&cert_judged, &cert.defs, &cert_seed);
            record_cert_failures(&cert_judged, &cert_lemmas, &mut cert_roots);
            for cert_id in cert.cert_ids {
                let value = cert_lemmas
                    .get(&cert_id)
                    .or_else(|| {
                        cert_id
                            .strip_prefix("fact:")
                            .and_then(|fact| cert_lemmas.get(fact))
                    })
                    .copied()
                    .unwrap_or(Value::Unknown);
                cert_seed.insert(cert_id, value);
            }
        }
        let mut judged = Vec::with_capacity(self.work.len());
        for item in self.work {
            judged.push(settle(item, answers, &mut cursor)?);
        }
        let lemmas = lemma_values_with_seed(&judged, &self.defs, &cert_seed);
        record_cert_failures(&judged, &lemmas, &mut cert_roots);
        let claims = judged
            .iter()
            .map(|node| render(node, &lemmas, &cert_roots))
            .collect();
        Ok(Report { claims })
    }
}

/// Whether any witness path is the symbol `$`.
pub fn cites_dollar(claims: &[Proposition]) -> bool {
    claims.iter().any(proposition_cites_dollar)
}

fn proposition_cites_dollar(proposition: &Proposition) -> bool {
    match proposition {
        Proposition::And(xs) | Proposition::Or(xs) => xs.iter().any(proposition_cites_dollar),
        Proposition::Not(inner) => proposition_cites_dollar(inner),
        Proposition::Defined { body, .. } => proposition_cites_dollar(body),
        Proposition::Claim { support, .. } => match support {
            Support::Witness { paths } => paths.iter().any(|path| path == "$"),
            Support::Sentence(inner) => proposition_cites_dollar(inner),
        },
        Proposition::Cert {
            support, imported, ..
        } => {
            imported.iter().any(proposition_cites_dollar)
                || match support {
                    Support::Witness { paths } => paths.iter().any(|path| path == "$"),
                    Support::Sentence(inner) => proposition_cites_dollar(inner),
                }
        }
        Proposition::Certified { certificate, .. } => {
            certificate.iter().any(proposition_cites_dollar)
        }
        Proposition::Grounded {
            witness,
            certificate,
            ..
        } => {
            witness.iter().any(|path| path == "$")
                || certificate.iter().any(proposition_cites_dollar)
        }
        Proposition::Scope { body, .. } => body.iter().any(proposition_cites_dollar),
        Proposition::Sentence(_) | Proposition::Assume(_) => false,
    }
}

/// Named `$name` witness identifiers cited anywhere in `claims` (excluding bare `$`).
pub fn cited_named_dollars(claims: &[Proposition]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for claim in claims {
        collect_named_dollars(claim, &mut out);
    }
    out
}

fn collect_named_dollars(proposition: &Proposition, out: &mut BTreeSet<String>) {
    let record = |paths: &[String], out: &mut BTreeSet<String>| {
        for path in paths {
            if let Some((name, _)) = parse_dollar_witness(path) {
                if !name.is_empty() {
                    out.insert(name.to_string());
                }
            }
        }
    };
    match proposition {
        Proposition::And(xs) | Proposition::Or(xs) | Proposition::Scope { body: xs } => {
            for x in xs {
                collect_named_dollars(x, out);
            }
        }
        Proposition::Not(inner) | Proposition::Defined { body: inner, .. } => {
            collect_named_dollars(inner, out);
        }
        Proposition::Claim { support, .. } => match support {
            Support::Witness { paths } => record(paths, out),
            Support::Sentence(inner) => collect_named_dollars(inner, out),
        },
        Proposition::Cert {
            support, imported, ..
        } => {
            for item in imported {
                collect_named_dollars(item, out);
            }
            match support {
                Support::Witness { paths } => record(paths, out),
                Support::Sentence(inner) => collect_named_dollars(inner, out),
            }
        }
        Proposition::Certified { certificate, .. } => {
            for item in certificate {
                collect_named_dollars(item, out);
            }
        }
        Proposition::Grounded {
            witness,
            certificate,
            ..
        } => {
            record(witness, out);
            for item in certificate {
                collect_named_dollars(item, out);
            }
        }
        Proposition::Sentence(_) | Proposition::Assume(_) => {}
    }
}

/// Enqueue every ticket for `claims`. Does not wait.
///
/// A brief that cites `$` needs `bound`. A `bound` file needs a brief that cites `$`.
/// Either mismatch is [`CheckError::Bind`] and submits nothing.
pub fn submit<O: Oracle>(
    claims: &[Proposition],
    base: &Path,
    budget: usize,
    bound: Option<&BoundFile>,
    oracle: &mut O,
) -> Result<Prepared, CheckError> {
    let bound = BoundWitnesses {
        default: bound.cloned(),
        named: HashMap::new(),
    };
    submit_with(claims, base, budget, &bound, oracle)
}

/// [`submit`], with bindings for `$`, `$name`, and `$name/rel` witnesses.
pub fn submit_with<O: Oracle>(
    claims: &[Proposition],
    base: &Path,
    budget: usize,
    bound: &BoundWitnesses,
    oracle: &mut O,
) -> Result<Prepared, CheckError> {
    match (cites_dollar(claims), &bound.default) {
        (true, None) => return Err(CheckError::Bind("`$` needs a file".into())),
        (false, Some(_)) => {
            return Err(CheckError::Bind("a file needs `(witness $)`".into()));
        }
        _ => {}
    }
    for name in cited_named_dollars(claims) {
        if !bound.named.contains_key(&name) {
            return Err(CheckError::Bind(format!("`${name}` needs a binding")));
        }
    }
    let defs = defined_heads(claims);
    let tree = Filesystem::at(base);
    let given = bound
        .default
        .as_ref()
        .map(|file| GivenFile::new(file.path.clone()));
    let sources = Sources {
        tree: &tree,
        given: given.as_ref(),
        named: &bound.named,
    };
    let mut imported_certs = Vec::new();
    let mut seen_certs = HashSet::new();
    let mut work = Vec::with_capacity(claims.len());
    for claim in claims {
        work.push(prepare(
            claim,
            &defs,
            &sources,
            bound,
            budget,
            oracle,
            &mut imported_certs,
            &mut seen_certs,
        )?);
    }
    let mut tickets = Vec::new();
    for cert in &imported_certs {
        for item in &cert.work {
            push_tickets(item, &mut tickets);
        }
    }
    for item in &work {
        push_tickets(item, &mut tickets);
    }
    Ok(Prepared {
        work,
        defs,
        imported_certs,
        tickets,
    })
}

/// Judge `claims` against the files they cite. A witness path is relative to `base`.
///
/// `budget` is the largest text body, in bytes, sent in one request. A longer
/// single text file is sent in parts. A joint witness whose text does not fit
/// is [`Failure::TooLarge`] and is not sent. An image does not spend this budget.
pub fn check<O: Oracle>(
    claims: &[Proposition],
    base: &Path,
    budget: usize,
    oracle: &mut O,
) -> Result<Report, CheckError> {
    check_bound(claims, base, budget, None, oracle)
}

/// [`check`], with `bound` standing for every `(witness $)`.
pub fn check_bound<O: Oracle>(
    claims: &[Proposition],
    base: &Path,
    budget: usize,
    bound: Option<&BoundFile>,
    oracle: &mut O,
) -> Result<Report, CheckError> {
    let bound = BoundWitnesses {
        default: bound.cloned(),
        named: HashMap::new(),
    };
    check_bound_with(claims, base, budget, &bound, oracle)
}

/// [`check`], with bindings for `$`, `$name`, and `$name/rel` witnesses.
pub fn check_bound_with<O: Oracle>(
    claims: &[Proposition],
    base: &Path,
    budget: usize,
    bound: &BoundWitnesses,
    oracle: &mut O,
) -> Result<Report, CheckError> {
    let prepared = submit_with(claims, base, budget, bound, oracle)?;
    let answers = oracle.wait_many(prepared.tickets());
    prepared.settle(&answers)
}

fn defined_heads(claims: &[Proposition]) -> HashSet<String> {
    let mut heads = HashSet::new();
    for claim in claims {
        collect_heads(claim, &mut heads);
    }
    heads
}

fn collect_heads(proposition: &Proposition, heads: &mut HashSet<String>) {
    match proposition {
        Proposition::And(xs) | Proposition::Or(xs) => {
            for proposition in xs {
                collect_heads(proposition, heads);
            }
        }
        Proposition::Not(inner) => collect_heads(inner, heads),
        Proposition::Sentence(_)
        | Proposition::Grounded { .. }
        | Proposition::Certified { .. } => {}
        Proposition::Defined { body, .. } => collect_heads(body, heads),
        Proposition::Claim { sentence, support } => {
            heads.insert(sentence.text.clone());
            if let Support::Sentence(inner) = support {
                collect_heads(inner, heads);
            }
        }
        Proposition::Cert {
            cert_id, support, ..
        } => {
            heads.insert(cert_id.clone());
            if let Support::Sentence(inner) = support {
                collect_heads(inner, heads);
            }
        }
        Proposition::Assume(sentence) => {
            heads.insert(sentence.text.clone());
        }
        Proposition::Scope { body, .. } => {
            for proposition in body {
                collect_heads(proposition, heads);
            }
        }
    }
}

fn collect_cert_ids(props: &[Proposition], out: &mut Vec<String>) {
    for prop in props {
        match prop {
            Proposition::And(xs) | Proposition::Or(xs) | Proposition::Scope { body: xs } => {
                collect_cert_ids(xs, out);
            }
            Proposition::Not(inner) | Proposition::Defined { body: inner, .. } => {
                collect_cert_ids(std::slice::from_ref(inner), out);
            }
            Proposition::Claim { support, .. } => {
                if let Support::Sentence(inner) = support {
                    collect_cert_ids(std::slice::from_ref(inner), out);
                }
            }
            Proposition::Cert {
                cert_id, support, ..
            } => {
                if let Support::Sentence(inner) = support {
                    collect_cert_ids(std::slice::from_ref(inner), out);
                }
                if !out.contains(cert_id) {
                    out.push(cert_id.clone());
                }
            }
            Proposition::Sentence(_)
            | Proposition::Assume(_)
            | Proposition::Grounded { .. }
            | Proposition::Certified { .. } => {}
        }
    }
}

/// The tree, one step per line. A failure class is a trailing comment.
pub fn write_report(report: &Report) -> String {
    let mut out = String::new();
    for claim in &report.claims {
        write_node(claim, 0, false, &mut out);
    }
    out
}

fn write_node(node: &Node, indent: usize, parent_holds: bool, out: &mut String) {
    for _ in 0..indent {
        out.push_str("  ");
    }
    out.push_str(&node.value.to_string());
    out.push_str("  ");
    out.push_str(&node.text);
    if !parent_holds {
        if let Some(failure) = &node.failure {
            out.push_str("  ;; ");
            out.push_str(&format_failure(failure, node.verdict.as_ref()));
        }
    }
    out.push('\n');
    if !parent_holds && node.failure.is_some() {
        if let Some(expanded) = &node.expanded {
            for _ in 0..(indent + 1) {
                out.push_str("  ");
            }
            out.push_str(";; expanded: ");
            out.push_str(expanded);
            out.push('\n');
        }
    }
    for cite in &node.cites {
        for _ in 0..(indent + 1) {
            out.push_str("  ");
        }
        out.push_str(cite);
        out.push('\n');
    }
    let holds = parent_holds || node.value == Value::True;
    for child in &node.children {
        write_node(child, indent + 1, holds, out);
    }
    if let Some(implication) = &node.implication {
        write_node(implication, indent + 1, holds, out);
    }
}

struct Asked {
    ticket: Ticket,
    /// Set when this ticket is one slice of a file.
    part: Option<String>,
}

fn expanded_text(sentence: &Sentence) -> Option<String> {
    (sentence.grounded != sentence.text).then(|| sentence.grounded.clone())
}

struct Work {
    text: String,
    expanded: Option<String>,
    cert_id: Option<String>,
    requires: Vec<String>,
    ground_mode: Option<GroundMode>,
    failure: Option<Failure>,
    cites: Vec<String>,
    children: Vec<Work>,
    implication: Option<Box<Work>>,
    asked: Vec<Asked>,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Leaf,
    /// A sentence defined by a claim or an assumption. Its value is that definition's value.
    Use,
    /// A claim supported by a sentence. True when the support is true and the
    /// implication is entailed. False when the support is true and the
    /// implication is contradicted.
    Claim,
    /// A sentence defined by a `define` form. Takes the exact Kleene value of its body.
    Defined,
    /// A `ground` certificate.
    Cert,
    /// Reference to a `ground` certificate's settled value.
    CertUse,
    /// A sentence grounded via a certified `ground` witness (`=>` soundness).
    Grounded,
    Assume,
    Scope,
    And,
    Or,
    Not,
}

#[allow(clippy::too_many_arguments)]
fn prepare<O: Oracle>(
    proposition: &Proposition,
    defs: &HashSet<String>,
    sources: &Sources<'_>,
    bound: &BoundWitnesses,
    budget: usize,
    oracle: &mut O,
    imported_certs: &mut Vec<PreparedCert>,
    seen_certs: &mut HashSet<String>,
) -> Result<Work, CheckError> {
    match proposition {
        Proposition::Sentence(sentence) => {
            let defined = defs.contains(&sentence.text);
            Ok(Work {
                text: sentence.text.clone(),
                expanded: expanded_text(sentence),
                cert_id: None,
                requires: Vec::new(),
                ground_mode: None,
                failure: if defined {
                    None
                } else {
                    Some(Failure::Unpinned)
                },
                cites: Vec::new(),
                children: Vec::new(),
                implication: None,
                asked: Vec::new(),
                kind: if defined { Kind::Use } else { Kind::Leaf },
            })
        }
        Proposition::Defined { sentence, body } => {
            let child = prepare(
                body,
                defs,
                sources,
                bound,
                budget,
                oracle,
                imported_certs,
                seen_certs,
            )?;
            Ok(Work {
                text: sentence.text.clone(),
                expanded: expanded_text(sentence),
                cert_id: None,
                requires: Vec::new(),
                ground_mode: None,
                failure: None,
                cites: Vec::new(),
                children: vec![child],
                implication: None,
                asked: Vec::new(),
                kind: Kind::Defined,
            })
        }
        Proposition::Claim { sentence, support } => match support {
            Support::Witness { paths } => {
                prepare_witness(sentence, paths, sources, bound, budget, oracle)
            }
            Support::Sentence(support) => {
                let child = prepare(
                    support,
                    defs,
                    sources,
                    bound,
                    budget,
                    oracle,
                    imported_certs,
                    seen_certs,
                )?;
                let implication = Box::new(prepare_implication(
                    sentence,
                    support,
                    IMPLICATION_TEXT,
                    None,
                    oracle,
                ));
                Ok(Work {
                    text: sentence.text.clone(),
                    expanded: expanded_text(sentence),
                    cert_id: None,
                    requires: Vec::new(),
                    ground_mode: None,
                    failure: None,
                    cites: Vec::new(),
                    children: vec![child],
                    implication: Some(implication),
                    asked: Vec::new(),
                    kind: Kind::Claim,
                })
            }
        },
        Proposition::Cert {
            cert_id,
            label,
            targets,
            support,
            requires,
            imported,
        } => {
            if !imported.is_empty() && seen_certs.insert(format!("deps:{cert_id}")) {
                let cert_defs = defined_heads(imported);
                let mut cert_ids = Vec::new();
                collect_cert_ids(imported, &mut cert_ids);
                let mut cert_work = Vec::with_capacity(imported.len());
                for item in imported {
                    cert_work.push(prepare(
                        item,
                        &cert_defs,
                        sources,
                        bound,
                        budget,
                        oracle,
                        imported_certs,
                        seen_certs,
                    )?);
                }
                imported_certs.push(PreparedCert {
                    cert_ids,
                    work: cert_work,
                    defs: cert_defs,
                });
            }
            match support {
                Support::Witness { paths } => {
                    let mut children = Vec::with_capacity(targets.len());
                    for target in targets {
                        children.push(prepare_witness(
                            target, paths, sources, bound, budget, oracle,
                        )?);
                    }
                    Ok(Work {
                        text: label.clone(),
                        expanded: None,
                        cert_id: Some(cert_id.clone()),
                        requires: requires.clone(),
                        ground_mode: None,
                        failure: None,
                        cites: Vec::new(),
                        children,
                        implication: None,
                        asked: Vec::new(),
                        kind: Kind::Cert,
                    })
                }
                Support::Sentence(support) => {
                    let child = prepare(
                        support,
                        defs,
                        sources,
                        bound,
                        budget,
                        oracle,
                        imported_certs,
                        seen_certs,
                    )?;
                    let implication = if targets.len() == 1 {
                        Box::new(prepare_implication(
                            &targets[0],
                            support,
                            &targets[0].text,
                            expanded_text(&targets[0]),
                            oracle,
                        ))
                    } else {
                        let steps = targets
                            .iter()
                            .map(|target| {
                                prepare_implication(
                                    target,
                                    support,
                                    &target.text,
                                    expanded_text(target),
                                    oracle,
                                )
                            })
                            .collect();
                        Box::new(Work {
                            text: IMPLICATION_TEXT.to_string(),
                            expanded: None,
                            cert_id: None,
                            requires: Vec::new(),
                            ground_mode: None,
                            failure: None,
                            cites: Vec::new(),
                            children: steps,
                            implication: None,
                            asked: Vec::new(),
                            kind: Kind::And,
                        })
                    };
                    Ok(Work {
                        text: label.clone(),
                        expanded: None,
                        cert_id: Some(cert_id.clone()),
                        requires: requires.clone(),
                        ground_mode: None,
                        failure: None,
                        cites: Vec::new(),
                        children: vec![child],
                        implication: Some(implication),
                        asked: Vec::new(),
                        kind: Kind::Cert,
                    })
                }
            }
        }
        Proposition::Certified {
            sentence,
            cert_id,
            certificate,
        } => {
            register_imported_cert(
                cert_id,
                certificate,
                sources,
                bound,
                budget,
                oracle,
                imported_certs,
                seen_certs,
            )?;
            Ok(Work {
                text: sentence.text.clone(),
                expanded: expanded_text(sentence),
                cert_id: Some(cert_id.clone()),
                requires: Vec::new(),
                ground_mode: None,
                failure: None,
                cites: Vec::new(),
                children: Vec::new(),
                implication: None,
                asked: Vec::new(),
                kind: Kind::CertUse,
            })
        }
        Proposition::Grounded {
            sentence,
            cert_id,
            certificate,
            witness,
            mode,
        } => {
            register_imported_cert(
                cert_id,
                certificate,
                sources,
                bound,
                budget,
                oracle,
                imported_certs,
                seen_certs,
            )?;
            let cert_use = Work {
                text: cert_id.clone(),
                expanded: None,
                cert_id: Some(cert_id.clone()),
                requires: Vec::new(),
                ground_mode: None,
                failure: None,
                cites: Vec::new(),
                children: Vec::new(),
                implication: None,
                asked: Vec::new(),
                kind: Kind::CertUse,
            };
            let mut witness_work =
                prepare_witness(sentence, witness, sources, bound, budget, oracle)?;
            witness_work.expanded = None;
            Ok(Work {
                text: sentence.text.clone(),
                expanded: expanded_text(sentence),
                cert_id: None,
                requires: Vec::new(),
                ground_mode: Some(*mode),
                failure: None,
                cites: Vec::new(),
                children: vec![cert_use, witness_work],
                implication: None,
                asked: Vec::new(),
                kind: Kind::Grounded,
            })
        }
        Proposition::Assume(sentence) => Ok(Work {
            text: sentence.text.clone(),
            expanded: expanded_text(sentence),
            cert_id: None,
            requires: Vec::new(),
            ground_mode: None,
            failure: None,
            cites: Vec::new(),
            children: Vec::new(),
            implication: None,
            asked: Vec::new(),
            kind: Kind::Assume,
        }),
        Proposition::Scope { body } => {
            let mut children = Vec::with_capacity(body.len());
            for claim in body {
                children.push(prepare(
                    claim,
                    defs,
                    sources,
                    bound,
                    budget,
                    oracle,
                    imported_certs,
                    seen_certs,
                )?);
            }
            Ok(Work {
                text: "detail".to_string(),
                expanded: None,
                cert_id: None,
                requires: Vec::new(),
                ground_mode: None,
                failure: None,
                cites: Vec::new(),
                children,
                implication: None,
                asked: Vec::new(),
                kind: Kind::Scope,
            })
        }
        Proposition::And(xs) => prepare_bool(
            "and",
            Kind::And,
            xs,
            defs,
            sources,
            bound,
            budget,
            oracle,
            imported_certs,
            seen_certs,
        ),
        Proposition::Or(xs) => prepare_bool(
            "or",
            Kind::Or,
            xs,
            defs,
            sources,
            bound,
            budget,
            oracle,
            imported_certs,
            seen_certs,
        ),
        Proposition::Not(inner) => {
            let child = prepare(
                inner,
                defs,
                sources,
                bound,
                budget,
                oracle,
                imported_certs,
                seen_certs,
            )?;
            Ok(Work {
                text: "not".to_string(),
                expanded: None,
                cert_id: None,
                requires: Vec::new(),
                ground_mode: None,
                failure: None,
                cites: Vec::new(),
                children: vec![child],
                implication: None,
                asked: Vec::new(),
                kind: Kind::Not,
            })
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn register_imported_cert<O: Oracle>(
    cert_id: &str,
    certificate: &[Proposition],
    sources: &Sources<'_>,
    bound: &BoundWitnesses,
    budget: usize,
    oracle: &mut O,
    imported_certs: &mut Vec<PreparedCert>,
    seen_certs: &mut HashSet<String>,
) -> Result<(), CheckError> {
    if certificate.is_empty() || !seen_certs.insert(cert_id.to_string()) {
        return Ok(());
    }
    let cert_defs = defined_heads(certificate);
    let mut cert_ids = Vec::new();
    collect_cert_ids(certificate, &mut cert_ids);
    if !cert_ids.iter().any(|id| id == cert_id) {
        cert_ids.push(cert_id.to_string());
    }
    let mut cert_work = Vec::with_capacity(certificate.len());
    for item in certificate {
        cert_work.push(prepare(
            item,
            &cert_defs,
            sources,
            bound,
            budget,
            oracle,
            imported_certs,
            seen_certs,
        )?);
    }
    imported_certs.push(PreparedCert {
        cert_ids,
        work: cert_work,
        defs: cert_defs,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn prepare_bool<O: Oracle>(
    text: &str,
    kind: Kind,
    xs: &[Proposition],
    defs: &HashSet<String>,
    sources: &Sources<'_>,
    bound: &BoundWitnesses,
    budget: usize,
    oracle: &mut O,
    imported_certs: &mut Vec<PreparedCert>,
    seen_certs: &mut HashSet<String>,
) -> Result<Work, CheckError> {
    let mut children = Vec::with_capacity(xs.len());
    for proposition in xs {
        children.push(prepare(
            proposition,
            defs,
            sources,
            bound,
            budget,
            oracle,
            imported_certs,
            seen_certs,
        )?);
    }
    Ok(Work {
        text: text.to_string(),
        expanded: None,
        cert_id: None,
        requires: Vec::new(),
        ground_mode: None,
        failure: None,
        cites: Vec::new(),
        children,
        implication: None,
        asked: Vec::new(),
        kind,
    })
}

fn prepare_witness<O: Oracle>(
    sentence: &Sentence,
    paths: &[String],
    sources: &Sources<'_>,
    bound: &BoundWitnesses,
    budget: usize,
    oracle: &mut O,
) -> Result<Work, CheckError> {
    let cites: Vec<String> = paths.iter().map(|path| cite_path(path, bound)).collect();
    let mut work = Work {
        text: sentence.text.clone(),
        expanded: expanded_text(sentence),
        cert_id: None,
        requires: Vec::new(),
        ground_mode: None,
        failure: None,
        cites: cites.clone(),
        children: Vec::new(),
        implication: None,
        asked: Vec::new(),
        kind: Kind::Leaf,
    };
    if paths
        .iter()
        .zip(&cites)
        .any(|(path, cite)| is_brief_file(path) || is_brief_file(cite))
    {
        work.failure = Some(Failure::BriefWitness);
        return Ok(work);
    }
    let mut located = Vec::with_capacity(paths.len());
    for (path, cite) in paths.iter().zip(cites) {
        match locate(sources, path, &cite)? {
            None => {
                work.failure = Some(Failure::MissingFile { path: cite.clone() });
                work.cites = vec![cite];
                return Ok(work);
            }
            Some((len, origin)) => located.push((cite, origin, len)),
        }
    }
    let mut files = Vec::with_capacity(located.len());
    for (path, origin, len) in located {
        match load_witness(sources, &path, origin, len)? {
            WitnessLoad::Reject(failure) => {
                work.failure = Some(failure);
                return Ok(work);
            }
            WitnessLoad::File(file) => files.push(file),
        }
    }
    let budget = budget.max(1);
    if files.len() == 1 {
        return submit_one(
            &sentence.grounded,
            files.pop().unwrap(),
            sources,
            budget,
            oracle,
            work,
        );
    }
    submit_joint(&sentence.grounded, files, sources, budget, oracle, work)
}

enum WitnessLoad {
    File(WitnessFile),
    Reject(Failure),
}

enum WitnessFile {
    Text {
        path: String,
        origin: Origin,
        len: u64,
    },
    Image {
        path: String,
        asset: Asset,
    },
}

fn load_witness(
    sources: &Sources<'_>,
    path: &str,
    origin: Origin,
    len: u64,
) -> Result<WitnessLoad, CheckError> {
    let Some(format) = image_extension(path).or_else(|| image_extension(&origin.opened())) else {
        return Ok(WitnessLoad::File(WitnessFile::Text {
            path: path.to_string(),
            origin,
            len,
        }));
    };
    if len > MAX_IMAGE_BYTES as u64 {
        return Ok(WitnessLoad::Reject(Failure::ImageTooLarge));
    }
    let bytes = read_origin(sources, &origin, path)?;
    match image_asset(&bytes, format) {
        Ok(asset) => Ok(WitnessLoad::File(WitnessFile::Image {
            path: path.to_string(),
            asset,
        })),
        Err(err) => Ok(WitnessLoad::Reject(image_failure(err))),
    }
}

fn image_failure(err: ImageError) -> Failure {
    match err {
        ImageError::Unsupported => Failure::UnsupportedImage,
        ImageError::TooSmall => Failure::ImageTooSmall,
        ImageError::TooLarge => Failure::ImageTooLarge,
    }
}

fn submit_one<O: Oracle>(
    sentence: &str,
    file: WitnessFile,
    sources: &Sources<'_>,
    budget: usize,
    oracle: &mut O,
    mut work: Work,
) -> Result<Work, CheckError> {
    match file {
        WitnessFile::Image { path, asset } => {
            let class = document_image(sentence, &path, asset);
            work.asked.push(Asked {
                ticket: oracle.submit(class),
                part: None,
            });
            Ok(work)
        }
        WitnessFile::Text { path, origin, len } => {
            if len > MAX_SLICED_BYTES as u64 {
                work.failure = Some(Failure::TooLarge);
                return Ok(work);
            }
            let body = read_text(sources, &origin, &path)?;
            if body.len() <= budget {
                let class = document_question(sentence, &path, &body, None);
                work.asked.push(Asked {
                    ticket: oracle.submit(class),
                    part: None,
                });
                return Ok(work);
            }
            let parts = split_body(&body, budget);
            let total_parts = parts.len() as u32;
            for (index, part) in parts.iter().enumerate() {
                let n = (index as u32) + 1;
                let class = document_question(sentence, &path, part, Some((n, total_parts)));
                work.asked.push(Asked {
                    ticket: oracle.submit(class),
                    part: Some(format!("{path} part {n}/{total_parts}")),
                });
            }
            Ok(work)
        }
    }
}

fn submit_joint<O: Oracle>(
    sentence: &str,
    files: Vec<WitnessFile>,
    sources: &Sources<'_>,
    budget: usize,
    oracle: &mut O,
    mut work: Work,
) -> Result<Work, CheckError> {
    let text_total: u64 = files
        .iter()
        .map(|file| match file {
            WitnessFile::Text { len, .. } => *len,
            WitnessFile::Image { .. } => 0,
        })
        .sum();
    let text_over = files.iter().any(|file| match file {
        WitnessFile::Text { len, .. } => *len > budget as u64,
        WitnessFile::Image { .. } => false,
    });
    if text_over || text_total > budget as u64 {
        work.failure = Some(Failure::TooLarge);
        return Ok(work);
    }
    let mut bodies = Vec::with_capacity(files.len());
    let mut assets = Vec::new();
    for file in files {
        match file {
            WitnessFile::Text { path, origin, .. } => {
                bodies.push(json!({ "path": path, "body": read_text(sources, &origin, &path)? }));
            }
            WitnessFile::Image { path, asset } => {
                bodies.push(json!({ "path": path, "body": asset.reference() }));
                assets.push(asset);
            }
        }
    }
    let class = joint_question(sentence, bodies, dedup_assets(assets));
    work.asked.push(Asked {
        ticket: oracle.submit(class),
        part: None,
    });
    Ok(work)
}

fn dedup_assets(assets: Vec<Asset>) -> Vec<Asset> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for asset in assets {
        if seen.insert(asset.reference().to_string()) {
            out.push(asset);
        }
    }
    out
}

/// A `.brief` file is a model, not evidence a witness can cite.
fn is_brief_file(path: &str) -> bool {
    let Some(name) = Path::new(path).file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    name.eq_ignore_ascii_case(".brief")
        || (name.len() > ".brief".len()
            && name[name.len() - ".brief".len()..].eq_ignore_ascii_case(".brief"))
}

fn prepare_implication<O: Oracle>(
    head: &Sentence,
    support: &Proposition,
    label: &str,
    expanded: Option<String>,
    oracle: &mut O,
) -> Work {
    let premises = premise_sentences(std::slice::from_ref(support));
    let mut work = Work {
        text: label.to_string(),
        expanded,
        cert_id: None,
        requires: Vec::new(),
        ground_mode: None,
        failure: Some(Failure::NotEntailed),
        cites: Vec::new(),
        children: Vec::new(),
        implication: None,
        asked: Vec::new(),
        kind: Kind::Leaf,
    };
    if premises.is_empty() {
        return work;
    }
    let class = implication_question(&head.grounded, &premises);
    work.failure = None;
    work.asked.push(Asked {
        ticket: oracle.submit(class),
        part: None,
    });
    work
}

fn document_question(
    sentence: &str,
    path: &str,
    body: &str,
    part: Option<(u32, u32)>,
) -> Classification {
    DefaultStrategy::document_classification(sentence, path, body, part)
}

fn document_image(sentence: &str, path: &str, asset: Asset) -> Classification {
    DefaultStrategy::document_image(sentence, path, asset)
}

fn joint_question(sentence: &str, files: Vec<Json>, assets: Vec<Asset>) -> Classification {
    DefaultStrategy::joint_with_assets(sentence, files, assets)
}

fn implication_question(head: &str, premises: &[String]) -> Classification {
    DefaultStrategy::implication_classification(head, premises)
}

/// Sentences the implication may use. A nested claim contributes its sentence.
/// An `and` contributes each conjunct. An `or` or a `not` contributes one
/// sentence, because those connectives are not a list of premises.
fn premise_sentences(body: &[Proposition]) -> Vec<String> {
    let mut sentences = Vec::new();
    for claim in body {
        push_premises(claim, &mut sentences);
    }
    sentences
}

fn push_premises(proposition: &Proposition, sentences: &mut Vec<String>) {
    match proposition {
        Proposition::Sentence(sentence) | Proposition::Assume(sentence) => {
            sentences.push(sentence.grounded.clone());
        }
        Proposition::Claim { sentence, .. }
        | Proposition::Defined { sentence, .. }
        | Proposition::Certified { sentence, .. }
        | Proposition::Grounded { sentence, .. } => sentences.push(sentence.grounded.clone()),
        Proposition::And(xs) => {
            for proposition in xs {
                push_premises(proposition, sentences);
            }
        }
        Proposition::Or(_) | Proposition::Not(_) => sentences.push(statement(proposition)),
        Proposition::Scope { .. } | Proposition::Cert { .. } => {}
    }
}

fn statement(proposition: &Proposition) -> String {
    match proposition {
        Proposition::Sentence(sentence) | Proposition::Assume(sentence) => {
            sentence.grounded.clone()
        }
        Proposition::Claim { sentence, .. }
        | Proposition::Defined { sentence, .. }
        | Proposition::Certified { sentence, .. }
        | Proposition::Grounded { sentence, .. } => sentence.grounded.clone(),
        Proposition::Cert { label, .. } => label.clone(),
        Proposition::And(xs) => xs.iter().map(statement).collect::<Vec<_>>().join(" and "),
        Proposition::Or(xs) => xs.iter().map(statement).collect::<Vec<_>>().join(" or "),
        Proposition::Not(inner) => format!("not ({})", statement(inner)),
        Proposition::Scope { .. } => "detail".to_string(),
    }
}

/// Which universe holds a witness, and the path used for image detection.
enum Origin {
    Tree { id: String },
    Bound { opened: String },
    NamedFile { path: PathBuf },
    NamedDir { root: PathBuf, id: String },
}

impl Origin {
    fn opened(&self) -> String {
        match self {
            Origin::Tree { id } => id.clone(),
            Origin::Bound { opened } => opened.clone(),
            Origin::NamedFile { path } => path.display().to_string(),
            Origin::NamedDir { id, .. } => id.clone(),
        }
    }
}

fn cite_path(path: &str, bound: &BoundWitnesses) -> String {
    match parse_dollar_witness(path) {
        Some(("", None)) => bound
            .default
            .as_ref()
            .map(|bound| bound.cite.clone())
            .unwrap_or_else(|| "$".to_string()),
        Some((name, None)) => bound
            .named
            .get(name)
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| path.to_string()),
        Some((_, Some(rel))) => rel.to_string(),
        None => path.to_string(),
    }
}

fn locate(
    sources: &Sources<'_>,
    pin: &str,
    cite: &str,
) -> Result<Option<(u64, Origin)>, CheckError> {
    match parse_dollar_witness(pin) {
        Some(("", None)) => {
            let Some(given) = sources.given else {
                return Ok(None);
            };
            let opened = given.path().display().to_string();
            match open_err(cite, given.stat(pin))? {
                Some(info) => Ok(Some((info.len, Origin::Bound { opened }))),
                None => Ok(None),
            }
        }
        Some((name, None)) => {
            let Some(path) = sources.named.get(name) else {
                return Ok(None);
            };
            let given = GivenFile::new(path.clone());
            match open_err(cite, given.stat(pin))? {
                Some(info) => Ok(Some((info.len, Origin::NamedFile { path: path.clone() }))),
                None => Ok(None),
            }
        }
        Some((name, Some(rel))) => {
            let Some(root) = sources.named.get(name) else {
                return Ok(None);
            };
            let fs = Filesystem::at(root);
            match open_err(cite, fs.stat(rel))? {
                Some(info) => Ok(Some((
                    info.len,
                    Origin::NamedDir {
                        root: root.clone(),
                        id: rel.to_string(),
                    },
                ))),
                None => Ok(None),
            }
        }
        None => match open_err(cite, sources.tree.stat(pin))? {
            Some(info) => Ok(Some((
                info.len,
                Origin::Tree {
                    id: pin.to_string(),
                },
            ))),
            None => Ok(None),
        },
    }
}

fn open_err<T>(cite: &str, result: Result<T, UniverseError>) -> Result<T, CheckError> {
    result.map_err(|err| match err {
        UniverseError::Io(err) => CheckError::Io(format!("{cite}: {err}")),
        UniverseError::Missing(_) => CheckError::Io(format!("{cite}: not found")),
    })
}

fn read_origin(sources: &Sources<'_>, origin: &Origin, cite: &str) -> Result<Vec<u8>, CheckError> {
    let result = match origin {
        Origin::Tree { id } => sources.tree.read(id),
        Origin::Bound { .. } => {
            let Some(given) = sources.given else {
                return Err(CheckError::Bind("`$` needs a file".into()));
            };
            given.read("$")
        }
        Origin::NamedFile { path } => GivenFile::new(path.clone()).read("$"),
        Origin::NamedDir { root, id } => Filesystem::at(root).read(id),
    };
    open_err(cite, result)
}

fn read_text(sources: &Sources<'_>, origin: &Origin, cite: &str) -> Result<String, CheckError> {
    let bytes = read_origin(sources, origin, cite)?;
    if bytes.contains(&0) || std::str::from_utf8(&bytes).is_err() {
        return Ok(format!("<binary {} bytes>", bytes.len()));
    }
    Ok(String::from_utf8(bytes).expect("utf-8 checked"))
}

fn push_tickets(work: &Work, tickets: &mut Vec<Ticket>) {
    for child in &work.children {
        push_tickets(child, tickets);
    }
    if let Some(implication) = &work.implication {
        push_tickets(implication, tickets);
    }
    for asked in &work.asked {
        tickets.push(asked.ticket);
    }
}

struct LeafResult {
    value: Value,
    failure: Option<Failure>,
    verdict: Option<Verdict>,
    cites: Vec<String>,
}

/// A settled step, before lemma uses are filled in.
///
/// A use names a detail that may be settled later in the brief, so its value
/// waits until every detail has a value.
struct Judged {
    text: String,
    expanded: Option<String>,
    cert_id: Option<String>,
    requires: Vec<String>,
    ground_mode: Option<GroundMode>,
    kind: Kind,
    children: Vec<Judged>,
    implication: Option<Box<Judged>>,
    leaf: Option<LeafResult>,
}

fn settle(
    mut work: Work,
    answers: &[Result<Answer, OracleError>],
    cursor: &mut usize,
) -> Result<Judged, CheckError> {
    let child_work = std::mem::take(&mut work.children);
    let implication_work = work.implication.take();
    let mut children = Vec::with_capacity(child_work.len());
    for child in child_work {
        children.push(settle(child, answers, cursor)?);
    }
    let implication = match implication_work {
        Some(implication) => Some(Box::new(settle(*implication, answers, cursor)?)),
        None => None,
    };
    let asked = take_answers(&work.asked, answers, cursor)?;
    let leaf = match work.kind {
        Kind::Leaf => Some(judge_leaf(&work, &asked)),
        Kind::Use
        | Kind::Claim
        | Kind::Defined
        | Kind::Cert
        | Kind::CertUse
        | Kind::Grounded
        | Kind::Assume
        | Kind::Scope
        | Kind::And
        | Kind::Or
        | Kind::Not => None,
    };
    Ok(Judged {
        text: work.text,
        expanded: work.expanded,
        cert_id: work.cert_id,
        requires: work.requires,
        ground_mode: work.ground_mode,
        kind: work.kind,
        children,
        implication,
        leaf,
    })
}

fn lemma_values_with_seed(
    nodes: &[Judged],
    defs: &HashSet<String>,
    seed: &HashMap<String, Value>,
) -> HashMap<String, Value> {
    let mut values = seed.clone();
    let steps = count_nodes(nodes);
    for _ in 0..=steps {
        if !propagate(nodes, defs, &mut values) {
            break;
        }
    }
    values
}

fn count_nodes(nodes: &[Judged]) -> usize {
    let mut count = 0;
    for node in nodes {
        count += 1;
        count += count_nodes(&node.children);
        if let Some(implication) = &node.implication {
            count += count_nodes(std::slice::from_ref(implication));
        }
    }
    count
}

fn propagate(
    nodes: &[Judged],
    defs: &HashSet<String>,
    values: &mut HashMap<String, Value>,
) -> bool {
    let mut changed = false;
    for node in nodes {
        changed |= propagate(&node.children, defs, values);
        if let Some(implication) = &node.implication {
            changed |= propagate(std::slice::from_ref(implication), defs, values);
        }
        let key = match node.kind {
            Kind::Claim | Kind::Assume => Some(node.text.as_str()),
            Kind::Cert => node.cert_id.as_deref(),
            Kind::Leaf if defs.contains(&node.text) => Some(node.text.as_str()),
            Kind::Leaf
            | Kind::Use
            | Kind::Defined
            | Kind::CertUse
            | Kind::Grounded
            | Kind::Scope
            | Kind::And
            | Kind::Or
            | Kind::Not => None,
        };
        if let Some(key) = key {
            let value = eval_value(node, values);
            if values.get(key) != Some(&value) {
                values.insert(key.to_string(), value);
                changed = true;
            }
        }
    }
    changed
}

fn eval_value(node: &Judged, lemmas: &HashMap<String, Value>) -> Value {
    match node.kind {
        Kind::Leaf => node
            .leaf
            .as_ref()
            .map(|leaf| leaf.value)
            .unwrap_or(Value::Unknown),
        Kind::Use => lemmas.get(&node.text).copied().unwrap_or(Value::Unknown),
        Kind::CertUse => node
            .cert_id
            .as_deref()
            .and_then(|id| lemmas.get(id).copied())
            .unwrap_or(Value::Unknown),
        Kind::Assume => Value::True,
        Kind::Defined => node
            .children
            .first()
            .map(|child| eval_value(child, lemmas))
            .unwrap_or(Value::Unknown),
        Kind::And => node
            .children
            .iter()
            .fold(Value::True, |acc, child| acc.and(eval_value(child, lemmas))),
        Kind::Or => node
            .children
            .iter()
            .fold(Value::False, |acc, child| acc.or(eval_value(child, lemmas))),
        Kind::Not => node
            .children
            .first()
            .map(|child| eval_value(child, lemmas).not())
            .unwrap_or(Value::Unknown),
        Kind::Scope => node
            .children
            .iter()
            .fold(Value::True, |acc, child| acc.and(eval_value(child, lemmas))),
        Kind::Claim => {
            let support = node
                .children
                .first()
                .map(|child| eval_value(child, lemmas))
                .unwrap_or(Value::Unknown);
            if support != Value::True {
                Value::Unknown
            } else {
                node.implication
                    .as_ref()
                    .map(|step| eval_value(step, lemmas))
                    .unwrap_or(Value::Unknown)
            }
        }
        Kind::Cert => {
            if node
                .requires
                .iter()
                .any(|req| lemmas.get(req).copied() != Some(Value::True))
            {
                return Value::Unknown;
            }
            if let Some(step) = &node.implication {
                let support = node
                    .children
                    .first()
                    .map(|child| eval_value(child, lemmas))
                    .unwrap_or(Value::Unknown);
                if support != Value::True {
                    Value::Unknown
                } else {
                    eval_value(step, lemmas)
                }
            } else {
                node.children
                    .iter()
                    .fold(Value::True, |acc, child| acc.and(eval_value(child, lemmas)))
            }
        }
        Kind::Grounded => {
            let cert = node
                .children
                .first()
                .map(|child| eval_value(child, lemmas))
                .unwrap_or(Value::Unknown);
            let wit = node
                .children
                .get(1)
                .map(|child| eval_value(child, lemmas))
                .unwrap_or(Value::Unknown);
            if cert != Value::True {
                return Value::Unknown;
            }
            match node.ground_mode.unwrap_or(GroundMode::Positive) {
                GroundMode::Positive => {
                    if wit == Value::True {
                        Value::True
                    } else {
                        Value::Unknown
                    }
                }
                GroundMode::Negative => {
                    if wit == Value::False {
                        Value::False
                    } else {
                        Value::Unknown
                    }
                }
                GroundMode::Iff => wit,
            }
        }
    }
}

fn resolve_cert_root(id: &str, roots: &HashMap<String, String>) -> String {
    let mut cur = id;
    let mut seen = HashSet::new();
    while let Some(next) = roots.get(cur) {
        if next == cur || !seen.insert(cur) {
            break;
        }
        cur = next;
    }
    cur.to_string()
}

fn first_failed_cert_use(node: &Judged, lemmas: &HashMap<String, Value>) -> Option<String> {
    if node.kind == Kind::CertUse {
        if let Some(id) = &node.cert_id {
            if lemmas.get(id).copied() != Some(Value::True) {
                return Some(id.clone());
            }
        }
        return None;
    }
    for child in &node.children {
        if let Some(id) = first_failed_cert_use(child, lemmas) {
            return Some(id);
        }
    }
    None
}

fn record_cert_failures(
    nodes: &[Judged],
    lemmas: &HashMap<String, Value>,
    roots: &mut HashMap<String, String>,
) {
    for node in nodes {
        record_cert_failures(&node.children, lemmas, roots);
        if let Some(implication) = &node.implication {
            record_cert_failures(std::slice::from_ref(implication), lemmas, roots);
        }
        if node.kind == Kind::Cert {
            if let Some(id) = &node.cert_id {
                if lemmas.get(id).copied() != Some(Value::True) {
                    let root = node
                        .requires
                        .iter()
                        .find(|req| lemmas.get(*req).copied() != Some(Value::True))
                        .map(|req| resolve_cert_root(req, roots))
                        .or_else(|| {
                            node.children
                                .iter()
                                .find_map(|child| first_failed_cert_use(child, lemmas))
                                .map(|req| resolve_cert_root(&req, roots))
                        })
                        .unwrap_or_else(|| id.clone());
                    roots.insert(id.clone(), root);
                }
            }
        }
    }
}

fn render(
    node: &Judged,
    lemmas: &HashMap<String, Value>,
    cert_roots: &HashMap<String, String>,
) -> Node {
    let children = node
        .children
        .iter()
        .map(|child| render(child, lemmas, cert_roots))
        .collect();
    let implication = node
        .implication
        .as_ref()
        .map(|step| Box::new(render(step, lemmas, cert_roots)));
    let (failure, verdict, cites) = match node.kind {
        Kind::Claim | Kind::Cert => {
            let (failure, verdict) = claim_failure(node, lemmas, cert_roots);
            (failure, verdict, Vec::new())
        }
        Kind::Defined => {
            let (failure, verdict) = defined_failure(node, lemmas);
            (failure, verdict, Vec::new())
        }
        Kind::CertUse => {
            let failure = (eval_value(node, lemmas) != Value::True).then(|| {
                let cert = node
                    .cert_id
                    .as_ref()
                    .map(|id| resolve_cert_root(id, cert_roots))
                    .unwrap_or_else(|| "certificate".to_string());
                Failure::CertificateFailed { cert }
            });
            (failure, None, Vec::new())
        }
        Kind::Grounded => {
            let (failure, verdict) = grounded_failure(node, lemmas, cert_roots);
            (failure, verdict, Vec::new())
        }
        _ => match &node.leaf {
            Some(leaf) => (
                leaf.failure.clone(),
                leaf.verdict.clone(),
                leaf.cites.clone(),
            ),
            None => (None, None, Vec::new()),
        },
    };
    Node {
        text: node.text.clone(),
        expanded: node.expanded.clone(),
        value: eval_value(node, lemmas),
        failure,
        verdict,
        cites,
        children,
        implication,
        assumed: matches!(node.kind, Kind::Assume),
    }
}

/// The implication's failure, once the support holds. A support that failed
/// leaves the claim unknown and keeps the comment on the support.
fn claim_failure(
    node: &Judged,
    lemmas: &HashMap<String, Value>,
    cert_roots: &HashMap<String, String>,
) -> (Option<Failure>, Option<Verdict>) {
    if let Some(step) = &node.implication {
        let support_holds = node
            .children
            .first()
            .is_some_and(|child| eval_value(child, lemmas) == Value::True);
        if !support_holds {
            return (None, None);
        }
        if eval_value(step, lemmas) != Value::True {
            return first_failure(step, lemmas);
        }
        if node.kind == Kind::Cert {
            return (failed_prereq_cert(node, lemmas, cert_roots), None);
        }
        return (None, None);
    }
    if node.kind == Kind::Cert && eval_value(node, lemmas) != Value::True {
        let (failure, verdict) = first_failure(node, lemmas);
        if failure.is_some() {
            return (failure, verdict);
        }
        return (failed_prereq_cert(node, lemmas, cert_roots), None);
    }
    (None, None)
}

fn failed_prereq_cert(
    node: &Judged,
    lemmas: &HashMap<String, Value>,
    cert_roots: &HashMap<String, String>,
) -> Option<Failure> {
    node.requires
        .iter()
        .find(|req| lemmas.get(*req).copied() != Some(Value::True))
        .map(|req| Failure::CertificateFailed {
            cert: resolve_cert_root(req, cert_roots),
        })
}

fn defined_failure(
    node: &Judged,
    lemmas: &HashMap<String, Value>,
) -> (Option<Failure>, Option<Verdict>) {
    if eval_value(node, lemmas) == Value::True {
        return (None, None);
    }
    node.children
        .first()
        .map(|child| first_failure(child, lemmas))
        .unwrap_or((None, None))
}

fn grounded_failure(
    node: &Judged,
    lemmas: &HashMap<String, Value>,
    cert_roots: &HashMap<String, String>,
) -> (Option<Failure>, Option<Verdict>) {
    let cert_holds = node
        .children
        .first()
        .is_some_and(|child| eval_value(child, lemmas) == Value::True);
    if !cert_holds {
        let cert = node
            .children
            .first()
            .and_then(|child| child.cert_id.as_ref())
            .map(|id| resolve_cert_root(id, cert_roots))
            .unwrap_or_else(|| "certificate".to_string());
        return (Some(Failure::CertificateFailed { cert }), None);
    }
    let witness_verdict = node
        .children
        .get(1)
        .and_then(|child| child.leaf.as_ref())
        .and_then(|leaf| leaf.verdict.clone());
    if eval_value(node, lemmas) == Value::True {
        return (None, witness_verdict);
    }
    let (failure, verdict) = node
        .children
        .get(1)
        .map(|child| first_failure(child, lemmas))
        .unwrap_or((None, None));
    (failure, verdict.or(witness_verdict))
}

fn first_failure(
    node: &Judged,
    lemmas: &HashMap<String, Value>,
) -> (Option<Failure>, Option<Verdict>) {
    if eval_value(node, lemmas) == Value::True {
        return (None, None);
    }
    if let Some(leaf) = &node.leaf {
        if let Some(failure) = &leaf.failure {
            return (Some(failure.clone()), leaf.verdict.clone());
        }
    }
    for child in &node.children {
        let (failure, verdict) = first_failure(child, lemmas);
        if failure.is_some() {
            return (failure, verdict);
        }
    }
    node.implication
        .as_deref()
        .map(|step| first_failure(step, lemmas))
        .unwrap_or((None, None))
}

fn take_answers(
    asked: &[Asked],
    answers: &[Result<Answer, OracleError>],
    cursor: &mut usize,
) -> Result<Vec<(Answer, Option<String>)>, CheckError> {
    let mut out = Vec::with_capacity(asked.len());
    for asked in asked {
        let answer = answers.get(*cursor).ok_or_else(|| {
            CheckError::Oracle(OracleError::Parse("missing oracle answer".into()))
        })?;
        *cursor += 1;
        let answer = answer
            .as_ref()
            .map_err(|err| CheckError::Oracle(err.clone()))?;
        out.push((answer.clone(), asked.part.clone()));
    }
    Ok(out)
}

fn judge_leaf(work: &Work, asked: &[(Answer, Option<String>)]) -> LeafResult {
    if work.asked.is_empty() {
        return LeafResult {
            value: Value::Unknown,
            failure: work.failure.clone(),
            verdict: None,
            cites: work.cites.clone(),
        };
    }
    let mut entailed = Vec::new();
    let mut contradicted = Vec::new();
    let mut unsettled = Vec::new();
    let parts = asked.iter().any(|(_, part)| part.is_some());
    for (answer, part) in asked {
        let cite = part.clone().unwrap_or_default();
        let verdict = DefaultStrategy::settle_choice(answer, crate::confidence::SUPPORT);
        match verdict.settled {
            Some(Value::True) => entailed.push((cite, verdict)),
            Some(Value::False) => contradicted.push((cite, verdict)),
            _ => unsettled.push(verdict),
        }
    }
    if !entailed.is_empty() {
        let best = strongest_by_confidence(entailed.iter().map(|(_, v)| v));
        let cites = if parts {
            entailed.into_iter().map(|(cite, _)| cite).collect()
        } else {
            work.cites.clone()
        };
        LeafResult {
            value: Value::True,
            failure: None,
            verdict: best,
            cites,
        }
    } else if !contradicted.is_empty() {
        let best = strongest_by_confidence(contradicted.iter().map(|(_, v)| v));
        let cites = if parts {
            contradicted.into_iter().map(|(cite, _)| cite).collect()
        } else {
            work.cites.clone()
        };
        LeafResult {
            value: Value::False,
            failure: Some(Failure::Contradicted),
            verdict: best,
            cites,
        }
    } else {
        let best = most_informative_unsettled(&unsettled);
        let cites = if parts {
            asked.iter().filter_map(|(_, part)| part.clone()).collect()
        } else {
            work.cites.clone()
        };
        LeafResult {
            value: Value::Unknown,
            failure: Some(Failure::NotEntailed),
            verdict: best,
            cites,
        }
    }
}

fn strongest_by_confidence<'a>(verdicts: impl Iterator<Item = &'a Verdict>) -> Option<Verdict> {
    verdicts
        .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
        .cloned()
}

fn most_informative_unsettled(verdicts: &[Verdict]) -> Option<Verdict> {
    verdicts
        .iter()
        .max_by(|a, b| {
            let rank = |k: VerdictKind| match k {
                VerdictKind::Entailed => 2u8,
                VerdictKind::Contradicted => 1,
                VerdictKind::Neutral => 0,
            };
            let entailed_p = |v: &Verdict| {
                v.probabilities
                    .as_ref()
                    .and_then(|p| p.get("entailed"))
                    .copied()
                    .unwrap_or(0.0)
            };
            rank(a.kind)
                .cmp(&rank(b.kind))
                .then_with(|| entailed_p(a).total_cmp(&entailed_p(b)))
                .then_with(|| a.confidence.total_cmp(&b.confidence))
        })
        .cloned()
}

/// Split `text` into the fewest pieces that each fit in `budget`.
///
/// A piece ends on a newline when one fits. A line longer than `budget` is
/// cut on a character boundary. The pieces concatenate back to `text`.
pub(crate) fn split_body(text: &str, budget: usize) -> Vec<String> {
    if text.len() <= budget {
        return vec![text.to_string()];
    }
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if rest.len() <= budget {
            parts.push(rest.to_string());
            break;
        }
        let cut = cut_at(rest, budget);
        parts.push(rest[..cut].to_string());
        rest = &rest[cut..];
    }
    parts
}

fn cut_at(text: &str, budget: usize) -> usize {
    let end = floor_char_boundary(text, budget.min(text.len()));
    if end == 0 {
        return text.chars().next().map(|c| c.len_utf8()).unwrap_or(0);
    }
    if let Some(newline) = text[..end].rfind('\n') {
        let cut = newline + 1;
        if cut < text.len() {
            return cut;
        }
    }
    end
}

fn floor_char_boundary(text: &str, mut index: usize) -> usize {
    if index >= text.len() {
        return text.len();
    }
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

#[cfg(test)]
mod tests;
