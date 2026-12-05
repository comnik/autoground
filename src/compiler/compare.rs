use std::collections::{HashMap, HashSet};

use crate::syntax::{Program, Proposition};

use super::link::{environment, link, link_module_with_bindings, resolve_dependencies};
use super::scan::Loaded;
use super::{
    compile_module, CompileError, Compiled, CompiledModule, DefinedBody, Imports, SenseKey,
};

#[derive(Debug, Clone)]
pub struct AgainstReport {
    pub compiled: Compiled,
    pub extra_claims: Vec<Proposition>,
    pub assumptions: Vec<String>,
    pub missing_certifies: Vec<String>,
    pub unaccepted_assumptions: Vec<String>,
}

impl AgainstReport {
    pub fn has_failures(&self) -> bool {
        !self.missing_certifies.is_empty() || !self.unaccepted_assumptions.is_empty()
    }

    pub fn format_failures(&self) -> String {
        let mut out = String::new();
        if !self.missing_certifies.is_empty() {
            out.push_str("missing certify:\n");
            for item in &self.missing_certifies {
                out.push_str("  ");
                out.push_str(item);
                out.push('\n');
            }
        }
        if !self.unaccepted_assumptions.is_empty() {
            out.push_str("unaccepted assumptions:\n");
            for item in &self.unaccepted_assumptions {
                out.push_str("  ");
                out.push_str(item);
                out.push('\n');
            }
        }
        out
    }
}

/// Compile `cert` against a trusted `ontology` and verify full `define` coverage
/// plus assumption allowlisting (before any oracle calls).
pub fn compare_against(
    cert: &Program,
    cert_path: Option<&str>,
    ontology: &Program,
    ontology_path: &str,
    accepted_assumptions: Option<(&Program, Option<&str>)>,
    scanned_files: &[Loaded],
) -> Result<AgainstReport, CompileError> {
    compare_against_with_bindings(
        cert,
        cert_path,
        ontology,
        ontology_path,
        accepted_assumptions,
        scanned_files,
        None,
    )
}

/// [`compare_against`], resolving `(name $...)` declarations in `cert` when `bindings` is given.
pub fn compare_against_with_bindings(
    cert: &Program,
    cert_path: Option<&str>,
    ontology: &Program,
    ontology_path: &str,
    accepted_assumptions: Option<(&Program, Option<&str>)>,
    scanned_files: &[Loaded],
    bindings: Option<&HashMap<String, String>>,
) -> Result<AgainstReport, CompileError> {
    let Some(onto_ns) = &ontology.namespace else {
        return Err(CompileError {
            message: "`--against` requires a namespaced ontology brief".into(),
        });
    };

    // Pin the trusted ontology namespace ahead of workspace-scanned files so a
    // local copy in the certificate's workspace cannot override it.
    let mut trusted_files: Vec<Loaded> = scanned_files
        .iter()
        .filter(|file| {
            file.program
                .namespace
                .as_ref()
                .is_none_or(|ns| ns.name != onto_ns.name)
        })
        .cloned()
        .collect();
    trusted_files.push(Loaded {
        path: ontology_path.to_string(),
        program: ontology.clone(),
    });

    let obligations = collect_ontology_obligations(ontology, ontology_path, &trusted_files)?;
    if obligations.rules.is_empty() && obligations.facts.is_empty() {
        return Err(CompileError {
            message: format!("ontology `{}` declares no definitions to certify", onto_ns.name),
        });
    }

    let (cert_module, cert_imports) =
        link_module_with_bindings(cert, cert_path, &trusted_files, bindings)?;

    let mut extra_claims = Vec::new();
    let mut seen_extra_certs = HashSet::new();
    let mut assumptions = cert_module.compiled.assumptions.clone();
    let mut missing_certifies = Vec::new();

    let mut push_imported = |used: ImportedUse<'_>| {
        if seen_extra_certs.insert(used.cert_id.to_string()) {
            extra_claims.push(Proposition::Scope {
                body: used.certificate.to_vec(),
            });
            for assumption in used.assumptions {
                if !assumptions.contains(assumption) {
                    assumptions.push(assumption.clone());
                }
            }
        }
    };

    for obligation in &obligations.rules {
        match obligation {
            RuleObligation::Constraint(key) => {
                if cert_module.certifies.contains_key(key) {
                    continue;
                }
                if let Some(imported) = cert_imports.certifies.get(key) {
                    push_imported(ImportedUse {
                        cert_id: &imported.cert_id,
                        certificate: &imported.certificate,
                        assumptions: &imported.assumptions,
                    });
                    continue;
                }
                missing_certifies.push(format_obligation_key(key, &onto_ns.name));
            }
            RuleObligation::Define(key) => {
                let mut visiting = HashSet::new();
                let mut used = Vec::new();
                if realize_sense(
                    key,
                    &obligations.define_bodies,
                    &cert_module,
                    &cert_imports,
                    &mut visiting,
                    &mut used,
                ) {
                    for item in used {
                        push_imported(item);
                    }
                    continue;
                }
                missing_certifies.push(format_obligation_key(key, &onto_ns.name));
            }
        }
    }

    for fact in &obligations.facts {
        if cert_module.certified_facts.contains_key(fact) {
            continue;
        }
        if let Some(imported) = cert_imports.certified_facts.get(fact) {
            push_imported(ImportedUse {
                cert_id: &imported.cert_id,
                certificate: &imported.certificate,
                assumptions: &imported.assumptions,
            });
            continue;
        }
        missing_certifies.push(fact.clone());
    }

    let accepted: HashSet<String> = match accepted_assumptions {
        Some((prog, path)) => link(prog, path, &trusted_files)?
            .assumptions
            .into_iter()
            .collect(),
        None => HashSet::new(),
    };

    let unaccepted_assumptions: Vec<String> = assumptions
        .iter()
        .filter(|a| !accepted.contains(*a))
        .cloned()
        .collect();

    Ok(AgainstReport {
        compiled: cert_module.compiled,
        extra_claims,
        assumptions,
        missing_certifies,
        unaccepted_assumptions,
    })
}

enum RuleObligation {
    Define(SenseKey),
    Constraint(SenseKey),
}

struct OntologyObligations {
    rules: Vec<RuleObligation>,
    define_bodies: HashMap<SenseKey, DefinedBody>,
    facts: Vec<String>,
}

struct ImportedUse<'a> {
    cert_id: &'a str,
    certificate: &'a [Proposition],
    assumptions: &'a [String],
}

fn format_obligation_key(key: &SenseKey, onto_ns: &str) -> String {
    if key.owner == onto_ns {
        key.name.clone()
    } else {
        key.display()
    }
}

/// Only trusted ontology `define`s are unfolded here; an untrusted certificate
/// cannot satisfy an ontology obligation by re-defining a leaf sense without proof.
fn realize_sense<'a>(
    key: &SenseKey,
    trusted_defines: &HashMap<SenseKey, DefinedBody>,
    cert_module: &'a CompiledModule,
    cert_imports: &'a Imports,
    visiting: &mut HashSet<SenseKey>,
    used: &mut Vec<ImportedUse<'a>>,
) -> bool {
    if cert_module.certifies.contains_key(key) || cert_module.grounds.contains_key(key) {
        return true;
    }
    let mut imported_direct = false;
    if let Some(imported) = cert_imports.certifies.get(key) {
        used.push(ImportedUse {
            cert_id: &imported.cert_id,
            certificate: &imported.certificate,
            assumptions: &imported.assumptions,
        });
        imported_direct = true;
    }
    if let Some(imported) = cert_imports.grounds.get(key) {
        used.push(ImportedUse {
            cert_id: &imported.cert_id,
            certificate: &imported.certificate,
            assumptions: &imported.assumptions,
        });
        imported_direct = true;
    }
    if imported_direct {
        return true;
    }
    let Some(body) = trusted_defines.get(key) else {
        return false;
    };
    if !visiting.insert(key.clone()) {
        return false;
    }
    let mut branch_used = Vec::new();
    let ok = realize_body(
        body,
        trusted_defines,
        cert_module,
        cert_imports,
        visiting,
        &mut branch_used,
    );
    visiting.remove(key);
    if ok {
        used.extend(branch_used);
    }
    ok
}

fn realize_body<'a>(
    body: &DefinedBody,
    trusted_defines: &HashMap<SenseKey, DefinedBody>,
    cert_module: &'a CompiledModule,
    cert_imports: &'a Imports,
    visiting: &mut HashSet<SenseKey>,
    used: &mut Vec<ImportedUse<'a>>,
) -> bool {
    match body {
        DefinedBody::And(xs) | DefinedBody::Or(xs) => {
            !xs.is_empty()
                && xs.iter().all(|x| {
                    realize_body(
                        x,
                        trusted_defines,
                        cert_module,
                        cert_imports,
                        visiting,
                        used,
                    )
                })
        }
        DefinedBody::Not(inner) => realize_body(
            inner,
            trusted_defines,
            cert_module,
            cert_imports,
            visiting,
            used,
        ),
        DefinedBody::Implies {
            antecedent,
            consequent,
        } => {
            realize_body(
                antecedent,
                trusted_defines,
                cert_module,
                cert_imports,
                visiting,
                used,
            ) && realize_body(
                consequent,
                trusted_defines,
                cert_module,
                cert_imports,
                visiting,
                used,
            )
        }
        DefinedBody::Apply {
            sense_key: Some(key),
            ..
        } => realize_sense(
            key,
            trusted_defines,
            cert_module,
            cert_imports,
            visiting,
            used,
        ),
        DefinedBody::Apply {
            sense_key: None, ..
        }
        | DefinedBody::Exists { .. }
        | DefinedBody::Forall { .. }
        | DefinedBody::Spec { .. } => false,
    }
}

fn collect_ontology_obligations(
    ontology: &Program,
    ontology_path: &str,
    files: &[Loaded],
) -> Result<OntologyObligations, CompileError> {
    let (index, order) = resolve_dependencies(ontology, Some(ontology_path), files)?;
    let mut modules: HashMap<String, CompiledModule> = HashMap::new();
    let mut rules = Vec::new();
    let mut define_bodies = HashMap::new();
    let mut facts = Vec::new();
    let mut seen_rules = HashSet::new();
    let mut seen_facts = HashSet::new();

    for ns in &order {
        let item = &index[ns];
        let imports = environment(item.program, item.path, &index, &modules)?;
        let module = compile_module(item.program, &imports).map_err(|err| CompileError {
            message: format!("in `{ns}`: {}", err.message),
        })?;
        for key in &module.define_order {
            if seen_rules.insert(key.clone()) {
                rules.push(RuleObligation::Define(key.clone()));
            }
            if let Some(def) = module.defines.get(key) {
                define_bodies.insert(key.clone(), def.body.clone());
            }
        }
        for key in &module.constraint_order {
            if seen_rules.insert(key.clone()) {
                rules.push(RuleObligation::Constraint(key.clone()));
            }
        }
        for fact in &module.fact_order {
            if seen_facts.insert(fact.clone()) {
                facts.push(fact.clone());
            }
        }
        modules.insert(ns.clone(), module);
    }

    let imports = environment(ontology, ontology_path, &index, &modules)?;
    let root = compile_module(ontology, &imports)?;
    for key in &root.define_order {
        if seen_rules.insert(key.clone()) {
            rules.push(RuleObligation::Define(key.clone()));
        }
        if let Some(def) = root.defines.get(key) {
            define_bodies.insert(key.clone(), def.body.clone());
        }
    }
    for key in &root.constraint_order {
        if seen_rules.insert(key.clone()) {
            rules.push(RuleObligation::Constraint(key.clone()));
        }
    }
    for fact in &root.fact_order {
        if seen_facts.insert(fact.clone()) {
            facts.push(fact.clone());
        }
    }
    Ok(OntologyObligations {
        rules,
        define_bodies,
        facts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::parse;

    fn loaded(path: &str, src: &str) -> Loaded {
        Loaded {
            path: path.into(),
            program: parse(src).unwrap(),
        }
    }

    #[test]
    fn compare_checks_full_coverage_assumption_allowlist_and_trusted_pinning() {
        let trusted_ontology = parse(
            r#"
(ns acme.ontology)
(name Customer)
(name EnterpriseCustomer)
(sense is_a "{Sub} is a sub-type of {Super}")
(sense active "{c} is active")
(sense hv "{c} is high value")
(requirement (is_a EnterpriseCustomer Customer))
(define (active c) ("{c} has paid order" c))
(define (hv c) (and (active c) ("{c} has sales > $25M" c)))
"#,
        )
        .unwrap();

        // A tampered local ontology in the workspace drops `hv` and `is_a`,
        // but `--against` pins `trusted_ontology` instead.
        let tampered_workspace = vec![loaded(
            "ontology.brief",
            r#"
(ns acme.ontology)
(sense active "{c} is active")
(define (active c) ("{c} has paid order" c))
"#,
        )];

        // Incomplete certificate + smuggled assumption: fails structurally.
        let partial_cert = parse(
            r#"
(ns impl.cert (:require [acme.ontology :refer :all]))
(assume "views.sql is correct")
(certify (active c) (witness "views.sql"))
"#,
        )
        .unwrap();
        let report = compare_against(
            &partial_cert,
            Some("impl/cert.brief"),
            &trusted_ontology,
            "trusted/ontology.brief",
            None,
            &tampered_workspace,
        )
        .unwrap();
        assert!(report.has_failures());
        assert_eq!(
            report.missing_certifies,
            vec!["hv", "EnterpriseCustomer is a sub-type of Customer"]
        );
        assert_eq!(report.unaccepted_assumptions, vec!["views.sql is correct"]);

        // Complete certificate with an accepted assumption log passes structural audit.
        let full_cert = parse(
            r#"
(ns impl.cert (:require [acme.ontology :refer :all]))
(assume "Postgres EXISTS checks non-emptiness")
(certify (is_a EnterpriseCustomer Customer) (witness "types.py"))
(certify (active c)
  (and
    (claim "active view uses EXISTS" (witness "views.sql"))
    "Postgres EXISTS checks non-emptiness"))
(certify (hv c) (witness "views.sql"))
"#,
        )
        .unwrap();
        let accepted = parse(
            r#"
(assume "Postgres EXISTS checks non-emptiness")
(assume "Extra unused accepted assumption is fine")
"#,
        )
        .unwrap();
        let ok = compare_against(
            &full_cert,
            Some("impl/cert.brief"),
            &trusted_ontology,
            "trusted/ontology.brief",
            Some((&accepted, Some("impl/assumptions.brief"))),
            &tampered_workspace,
        )
        .unwrap();
        assert!(!ok.has_failures(), "{}", ok.format_failures());

        // Shadowing an ontology sense locally does NOT satisfy coverage.
        let shadowed = parse(
            r#"
(ns impl.cheat (:require [acme.ontology :refer [Customer EnterpriseCustomer is_a hv]]))
(sense active "{c} is active")
(define (active c) ("{c} is anything" c))
(certify (is_a EnterpriseCustomer Customer) (witness "types.py"))
(certify (active c) (witness "views.sql"))
(certify (hv c) (witness "views.sql"))
"#,
        )
        .unwrap();
        let cheat_report = compare_against(
            &shadowed,
            Some("impl/cheat.brief"),
            &trusted_ontology,
            "trusted/ontology.brief",
            None,
            &tampered_workspace,
        )
        .unwrap();
        assert_eq!(cheat_report.missing_certifies, vec!["active"]);
    }

    #[test]
    fn compare_collects_certifies_from_required_sub_certificates() {
        let ontology = parse(
            r#"
(ns acme.ontology)
(name A)
(name B)
(sense is_a "{Sub} is a kind of {Super}")
(sense p "{x} holds")
(requirement (is_a A B))
(define (p x) ("{x} is positive" x))
(requirement all_p_nonneg
  (forall [x] (implies (p x) ("{x} is non-negative" x))))
"#,
        )
        .unwrap();
        let files = vec![
            loaded(
                "impl/facts.brief",
                r#"
(ns impl.facts (:require [acme.ontology :refer :all]))
(certify (is_a A B) (witness "types.py"))
"#,
            ),
            loaded(
                "impl/rules.brief",
                r#"
(ns impl.rules (:require [acme.ontology :as onto]))
(certify (onto/p x) (witness "rules.py"))
(certify (onto/all_p_nonneg) (witness "rules.py"))
"#,
            ),
        ];
        let umbrella = parse(
            r#"
(ns impl.all
  (:require
    [impl.facts]
    [impl.rules]))
"#,
        )
        .unwrap();
        let report = compare_against(
            &umbrella,
            Some("impl/all.brief"),
            &ontology,
            "ontology.brief",
            None,
            &files,
        )
        .unwrap();
        assert!(!report.has_failures(), "{}", report.format_failures());
        assert_eq!(report.extra_claims.len(), 3);

        // Omitting the named constraint fails coverage with its constraint name.
        let missing = parse(
            r#"
(ns impl.missing (:require [acme.ontology :refer :all]))
(certify (is_a A B) (witness "types.py"))
(certify (p x) (witness "rules.py"))
"#,
        )
        .unwrap();
        let missing_report = compare_against(
            &missing,
            Some("impl/missing.brief"),
            &ontology,
            "ontology.brief",
            None,
            &[],
        )
        .unwrap();
        assert_eq!(missing_report.missing_certifies, vec!["all_p_nonneg"]);
    }

    #[test]
    fn compare_realizes_compositional_defines_via_kernel_unfolding_and_ground() {
        let ontology = parse(
            r#"
(ns pr.ontology)
(sense touches_api "{pr} touches the public API")
(sense touches_cli "{pr} touches the CLI")
(sense is_internal "{pr} is internal-only")
(sense affects_ui "{pr} affects the UI")
(sense needs_review "{pr} needs review")
(define (affects_ui pr)
  (or (touches_api pr) (and (touches_cli pr) (not (is_internal pr)))))
(define (needs_review pr)
  (implies (not (is_internal pr)) (affects_ui pr)))
(requirement always_checkable
  (forall [pr] (implies (affects_ui pr) (needs_review pr))))
"#,
        )
        .unwrap();

        // Grounding the leaf senses directly realizes both compositional defines,
        // while the named requirement still needs direct `certify`.
        let grounded_cert = parse(
            r#"
(ns pr.cert (:require [pr.ontology :refer :all]))
(ground (iff (witness $run/surface.json) (touches_api pr)) (witness "collect.py"))
(ground (iff (witness $run/surface.json) (touches_cli pr)) (witness "collect.py"))
(ground (implies (witness $run/meta.json) (is_internal pr)) (witness "collect.py"))
(certify (always_checkable) (witness "collect.py"))
"#,
        )
        .unwrap();
        let ok = compare_against(
            &grounded_cert,
            Some("pr/cert.brief"),
            &ontology,
            "pr/ontology.brief",
            None,
            &[],
        )
        .unwrap();
        assert!(!ok.has_failures(), "{}", ok.format_failures());

        // Missing one leaf ground fails both defines that depend on it.
        let missing_leaf = parse(
            r#"
(ns pr.cert (:require [pr.ontology :refer :all]))
(ground (iff (witness $run/surface.json) (touches_api pr)) (witness "collect.py"))
(ground (implies (witness $run/meta.json) (is_internal pr)) (witness "collect.py"))
(certify (always_checkable) (witness "collect.py"))
"#,
        )
        .unwrap();
        let missing_report = compare_against(
            &missing_leaf,
            Some("pr/cert.brief"),
            &ontology,
            "pr/ontology.brief",
            None,
            &[],
        )
        .unwrap();
        assert_eq!(
            missing_report.missing_certifies,
            vec!["affects_ui", "needs_review"]
        );

        // An untrusted `define` in the certificate cannot bypass grounding a leaf sense.
        let smuggled_define = parse(
            r#"
(ns pr.cheat (:require [pr.ontology :refer :all]))
(sense dummy "{pr} is a PR")
(ground (iff (witness $run/surface.json) (dummy pr)) (witness "collect.py"))
(define (touches_cli pr) (dummy pr))
(ground (iff (witness $run/surface.json) (touches_api pr)) (witness "collect.py"))
(ground (implies (witness $run/meta.json) (is_internal pr)) (witness "collect.py"))
(certify (always_checkable) (witness "collect.py"))
"#,
        )
        .unwrap();
        let cheat_report = compare_against(
            &smuggled_define,
            Some("pr/cheat.brief"),
            &ontology,
            "pr/ontology.brief",
            None,
            &[],
        )
        .unwrap();
        assert_eq!(
            cheat_report.missing_certifies,
            vec!["affects_ui", "needs_review"]
        );

        // Umbrella requiring sub-certificates pulls imported `ground` certificates
        // and audits their assumptions.
        let files = vec![
            loaded(
                "pr/leaves.brief",
                r#"
(ns pr.leaves (:require [pr.ontology :refer :all]))
(assume "surface.json is complete")
(ground (iff (witness $run/surface.json) (touches_api pr))
  (and "surface.json is complete" (claim "collector writes api" (witness "collect.py"))))
(ground (iff (witness $run/surface.json) (touches_cli pr))
  (and "surface.json is complete" (claim "collector writes cli" (witness "collect.py"))))
(ground (implies (witness $run/meta.json) (is_internal pr)) (witness "collect.py"))
"#,
            ),
            loaded(
                "pr/req.brief",
                r#"
(ns pr.req (:require [pr.ontology :refer :all]))
(certify (always_checkable) (witness "collect.py"))
"#,
            ),
        ];
        let umbrella = parse(
            r#"
(ns pr.all
  (:require
    [pr.leaves]
    [pr.req]))
"#,
        )
        .unwrap();
        let umbrella_report = compare_against(
            &umbrella,
            Some("pr/all.brief"),
            &ontology,
            "pr/ontology.brief",
            None,
            &files,
        )
        .unwrap();
        assert!(umbrella_report.missing_certifies.is_empty());
        assert_eq!(umbrella_report.extra_claims.len(), 4);
        assert_eq!(
            umbrella_report.unaccepted_assumptions,
            vec!["surface.json is complete"]
        );
    }
}
