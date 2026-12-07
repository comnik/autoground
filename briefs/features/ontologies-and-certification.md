# Ontologies, certification, and derived grounding

`autoground` lets teams separate *what* a domain requires (an ontology of `requirement` and `define` forms) from *how* an implementation proves conformance (`certify`) and links materialized runtime artifacts (`ground`), then audit completeness and assumption hygiene structurally with `--against` and `--assumptions`.

## Sub-features

- **Ontology declarations (`requirement`, `define`, `spec`):** declare closed invariants (named or unnamed `requirement`s), definitional equivalences (`define`), quantifiers (`exists`, `forall`), implications (`implies`), and external formal specification files (`(spec "...")`).
- **Implementation certification (`certify`):** prove that source code satisfies a `requirement` or `define` directly against witnesses or via supporting lemmas, with prerequisite `define` certificates tracked automatically.
- **Derived artifact grounding (`ground`):** certify a provenance contract connecting a data artifact (such as a CSV or JSON output) to a sense using positive soundness (`implies`), negative refutation (`implies ... (not ...)`), or two-sided completeness (`iff`).
- **Structural conformance auditing (`--against`, `--assumptions`):** pin a trusted ontology, verify complete coverage of all obligations (including across required sub-certificates), and enforce an assumption allowlist before making any oracle calls.

<!--
```brief
(ns autoground.features.ontologies-and-certification)

(claim "struct Requirement has an optional name field and a body Formula"
  (witness "../../src/syntax/ast.rs"))

(claim "struct Define has sense, params, and body fields"
  (witness "../../src/syntax/ast.rs"))

(claim "Formula includes Exists, Forall, Implies, and Spec variants"
  (witness "../../src/syntax/ast.rs"))

(claim "GroundMode has Positive, Negative, and Iff variants"
  (witness "../../src/syntax/ast.rs"))
```
-->

## How to reach it

Declare obligations in a namespaced ontology brief:

```text
(ns acme.ontology)
(sense active "{c} is active")
(define (active c) ("{c} has a paid order" c))
(requirement all_active_valid (forall [c] (implies (active c) ("{c} is valid" c))))
```

Prove conformance and artifact provenance in a certificate brief:

```text
(ns impl.cert (:require [acme.ontology :refer :all]))
(certify (active c) (witness "impl/views.sql"))
(certify (all_active_valid) (witness "impl/views.sql"))
(ground (iff (witness $run/active.csv) (active c)) (witness "impl/export.py"))
```

Audit the certificate against the trusted ontology from the CLI:

```bash
autoground check impl/cert.brief --against trusted/ontology.brief --assumptions impl/assumptions.brief
```

<!--
```brief
(claim "check accepts against and assumptions CLI flags for auditing a certificate brief"
  (witness "../../src/main.rs"))

(claim "compare_against_with_bindings audits a certificate program against a trusted ontology and optional accepted assumptions"
  (witness "../../src/compiler/compare.rs"))
```
-->

## Behavior & invariants

- **Trusted ontology pinning:** `compare_against_with_bindings` filters out any workspace-scanned file declaring the same namespace as the `--against` ontology and injects the trusted ontology file instead, so a tampered local copy cannot override obligations.
- **Complete coverage & compositional unfolding:** every `requirement` (named constraint or unnamed fact) must be certified locally or via a required sub-certificate. Every `define` must be realized via `certify` or `ground` (locally or via sub-certificates), or by unfolding through `and`, `or`, `not`, and `implies` into realized senses using only the trusted ontology's own `define` bodies.
- **Pre-oracle structural audit:** if `compare_against_with_bindings` reports any `missing_certifies` or `unaccepted_assumptions`, `check_cmd` prints the failures (or emits JSON with `verdict: "false"`, `missing_certifies`, and `unaccepted_assumptions`) and exits `1` without calling the oracle.
- **Assumption allowlisting:** all assumptions used by the certificate and any pulled-in sub-certificates must appear in the `--assumptions` file; if `--assumptions` is omitted, no assumptions are accepted.
- **Fail-closed grounding semantics (`Kind::Grounded`):**
  - If the grounding certificate does not evaluate to `Value::True`, the grounded claim fails closed to `Value::Unknown` (with `Failure::CertificateFailed`).
  - When the certificate holds: `GroundMode::Positive` returns `True` if the artifact witness evaluates to `True` and `Unknown` otherwise; `GroundMode::Negative` returns `False` if the witness evaluates to `False` and `Unknown` otherwise; `GroundMode::Iff` preserves the witness's exact three-valued result (`True`, `False`, or `Unknown`).
- **Prerequisite certificate gating (`Kind::Cert`):** if any prerequisite certificate listed in `requires` did not evaluate to `Value::True`, the dependent certificate evaluates to `Value::Unknown`.

<!--
```brief
(claim "compare_against_with_bindings filters out workspace files sharing the ontology namespace and inserts the trusted ontology"
  (witness "../../src/compiler/compare.rs"))

(claim "realize_sense unfolds only trusted ontology defines and accepts local or imported certifies and grounds"
  (witness "../../src/compiler/compare.rs"))

(claim "check_cmd exits with 1 before creating JevOracle when compare_against_with_bindings reports failures"
  (witness "../../src/main.rs"))

(claim "when accepted_assumptions is None, compare_against_with_bindings treats the accepted assumption set as empty"
  (witness "../../src/compiler/compare.rs"))

(claim "Kind::Grounded evaluates to Value::Unknown whenever its certificate is not Value::True"
  (witness "../../src/check/mod.rs"))

(claim "when its certificate is True, Kind::Grounded maps Positive to True or Unknown, Negative to False or Unknown, and Iff to the witness value"
  (witness "../../src/check/mod.rs"))

(claim "Kind::Cert evaluates to Value::Unknown if any required prerequisite certificate is not Value::True"
  (witness "../../src/check/mod.rs"))
```
-->

## Gotchas & boundaries

- **Ontology must be namespaced and non-empty:** `--against` rejects an ontology without a `(ns ...)` declaration and rejects an ontology that declares no `define` or `requirement` obligations to certify.
- **Shadowing and smuggled `define`s do not satisfy coverage:** redefining an ontology sense locally in a certificate (shadowing the sense or adding an untrusted `define` over a leaf sense) does not satisfy the ontology's obligation.
- **Quantifiers and `spec` bodies do not auto-unfold:** during `--against` coverage checking, `realize_body` returns `false` for `Exists`, `Forall`, `Spec`, and inline readings without a sense key, so those `define`s must be directly certified or grounded.
- **No `--against` on directory checks:** `--against` only works on a single certificate brief; passing it to a directory check is rejected.

<!--
```brief
(claim "compare_against_with_bindings returns a CompileError when the ontology has no namespace"
  (witness "../../src/compiler/compare.rs"))

(claim "compare_against_with_bindings returns a CompileError when the ontology declares no obligations to certify"
  (witness "../../src/compiler/compare.rs"))

(claim "realize_sense does not unfold untrusted certificate defines to bypass leaf ontology obligations"
  (witness "../../src/compiler/compare.rs"))

(assume "realize_body returns false for Exists, Forall, Spec, and Apply with sense_key None during --against coverage checking")
```
-->
