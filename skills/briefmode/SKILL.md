---
name: briefmode
description: Compile a judgment or decision task into an executable decision framework calibrated on examples. Use when the user runs /briefmode.
argument-hint: "[decision problem or task]"
disable-model-invocation: true
compatibility: Requires the autoground CLI on PATH (use the setup-autoground skill if missing).
license: MIT
---

The user wants you to **compile a decision framework**, not solve their problem directly in prose.

Normally, when asked to screen a PR, detect doc-to-code drift, triage changes, or review an artifact, an agent reads context and emits a one-off judgment. That is expensive to repeat, opaque to inspect, and drifts from run to run.

In `/briefmode`, your deliverable is an **executable decision bundle** split cleanly across deterministic collection and declarative, verified semantics:

1. **Ontology brief (`ontology.brief`)**: pure domain vocabulary, requirements, and definitions (`name`, `term`, `sense`, `requirement`, `define`, optional `(spec ...)`). No witnesses, no collector mechanics, no runtime paths. This is the rosetta stone in terms of which the user will judge whether your understanding of the domain aligns with their own.
2. **Certified context gatherer (code)**: deterministic code that reads `<run_dir>/params.json` and gathers/parses raw evidence into `<run_dir>/`. Context can come from a repository, files, databases, tool calls—anything.
3. **Certificate / grounding brief (*.brief)**:  a `certificate.brief`, verified via `autoground check --against ontology.brief`, that grounds the ontology in the gathered context using `certify` and `ground` claims.
4. **Runner (code)**: an executable that orchestrates the decision—gather context, run the decision briefs with `autoground check ... --json`, and either report or take appropriate action on the resulting verdicts.


The actual answer for the user's current target should come from *running* the compiled bundle, not from your own one-off conclusion.

## Workflow

### 1. Frame the decision and align with the user

Inspect the repository or target enough to see what concrete evidence exists.

- **If the rubric is clear** (e.g. PR screening criteria): list the decision dimensions, possible outcomes (such as pass, flag, block, escalate), and what witnesses each dimension needs — distinguishing which dimensions can be summarized completely by a deterministic parser/query vs. which need raw diffs or source read directly by the oracle.
- **If the problem is open-ended** (e.g. doc-to-implementation drift): survey the codebase first and propose a concrete taxonomy of failure modes specific to this repo, along with how each doc surface pairs with its source of truth.

Pause briefly to confirm the proposed dimensions, witness sources, escalation policy, and assumptions with the user before building—unless the user asked you to proceed end-to-end without checking in. Making the framework introspectible and agreed-upon is half the value.

### 2. Build a calibration set before compiling

Before writing the production briefs and collectors, assemble an appropriate calibration set with expected outcomes, or create some other evaluation mechanism.

Grab real historic examples where possible, e.g. from the git history or old tickets.

Consider synthetic perturbations when real examples are scarce or when the explicit goal is drift detection or catching rare failures.

Never tune a framework on passing examples alone—a vacuous brief or broken collector can pass 100% of clean cases while catching nothing. Also test that breaking a collector causes its `certify`/`ground` certificate to fail closed (`unknown`).

### 3. Implement collectors and briefs (keep the boundary strict)

#### Context gatherers and runner (code)

- **Collect raw or structurally parsed facts, never uncertified verdicts.** Collectors should fetch, filter, parse, slice, and format evidence. Whenever a collector summarizes or filters evidence (e.g. extracting modified trait signatures or running a SQL view), do not trust it silently—certify its soundness (and completeness, if it clears negative cases) via `certify` / `ground` against the collector's own source file.
- **Share one `params.json` per run.** Have the collector read `<run_dir>/params.json` and pass the same file to `autoground check --params <run_dir>/params.json --bind run=<run_dir>` so parameters cannot drift between context gathering and verification (`--params` tolerates extra collector-only keys; explicit `--bind` flags stay strict and catch typos).
- **Make exhaustiveness explicit inside complete derived witnesses.** If a collector produces a closed-world table/JSON for `ground (iff ...)` or `ground (implies ... (not ...))`, include an explicit completeness header/description inside the artifact (e.g. `"Exhaustive list of all ...; any item not listed was not ..."`), and certify that exhaustiveness in the `ground` proof. Keep each file scoped to what was actually checked so an empty `"complete": true` file cannot be queried out of scope.
- **Keep witnesses compact and focused.** Stay well below the ~128 KiB per-state body budget so joint witnesses fit in one state without slicing, and prefer focused slices over multi-thousand-token dumps — the System 1 oracle is noticeably sharper on concise evidence.
- **Avoid silent omission.** Be careful not to drop untracked files, relevant hunks, or sections in ways that would make a negative claim falsely pass. Call out any known collector blind spots or scope limits explicitly as `assume`s rather than hiding them in code.
- **Relevant `autoground` functionality:**
  - `(witness $run/file.json)` / `(witness $diff)` with `--bind run=<run_dir>` or `--bind diff=<file>` — no need to copy or symlink `.brief` files into temporary directories.
  - `(witness $)` for simple single-item fan-out: `autoground check rule.brief path/to/item` (or `-` for stdin).
  - Pass `--json` to `autoground check` to get structured JSON on stdout (`verdict`: `"true" | "false" | "unknown"`, `claims` tree — including `source`, `expanded` when terms are substituted, `failure`, and `oracle`: `{ choice, confidence, probabilities }` on leaf claims — plus `assumptions`, `usage`, `duration_ms`, and `trace`) instead of scraping terminal output or `trace.jsonl`. Match top-level probes in the runner by exact `claim["source"]` (e.g. `"(and (affects_architecture ThePR))"`) rather than hardcoding English reading substrings from `text`.
  - Exit status is `0` when all top-level claims are `true`, `1` otherwise (including a settled `"false"` verdict on a screening disjunction), and `3` on compile/IO/oracle error. Treat `0`/`1` as a completed check and inspect `verdict` / `claims` from `--json`; treat `3` as an error. Use `--budget <cents>` if a multi-item run legitimately exceeds the 1-cent default cap.

#### Layered decision briefs (`*.brief`)

Refer to the `brief-language` skill for the full `brief` language grammar and constructs.

- **Consistent terminology (`name` vs. `term` vs. `sense`):**
  - Use `(name ...)` for real identifiers grounded in the codebase or witnesses, and `(name $foo)` for top-level runtime parameters.
  - Use `(term ...)` only as a short, claim-free stipulative abbreviation when a concept has no single identifier in code (e.g. a group of boundary types). Avoid packing ungrounded claims into a `term` — it expands inline into every claim that uses it; inspect `;; expanded:` (or `"expanded"` in `--json`) whenever a claim with a `term` fails.
  - Use `(sense ...)` for relations and standalone propositions.
- **Separate domain semantics from mechanics.** Put reusable vocabulary, closed obligations, and sense definitions in `ontology.brief` (`name`, `term`, `sense`, `requirement`, `define`, optional `(spec ...)`), separate from `certify` / `ground` and runtime `decision.brief`. Use `(requirement <expr>)` or `(requirement <name> <body>)` for closed invariants/facts (certified as `(certify <expr> ...)` or `(certify (<name>) ...)`) and `(define (<sense> <params>...) <body>)` for sense definitions that can be certified one layer at a time, unfolded, and grounded. Use `autoground check impl/certificate.brief --against ontology.brief [--assumptions impl/assumptions.brief]` when verifying a standalone implementation layer against an ontology.
- **Use named `define` probes for multi-probe screening briefs.** When one brief evaluates multiple independent probes/dimensions in a single batched check (e.g. PR screening), define each probe as a named `(define (probe_name args...) <body>)` over `ground`ed (or leaf-claimed) atomic predicates, and evaluate it at top level as a clean one-line clause such as `(and (probe_name Oracle))` or `(not (probe_name Oracle))`:
  - `define` unfolds directly with full deterministic Kleene 3-valued propagation (`true` / `false` / `unknown`), **zero extra implication oracle calls**, and a short, stable `claim["source"]` string in `--json` that the runner can match verbatim (no regex-parsing nested Lisp or matching English `text` substrings).
  - Do not wrap decomposed boolean probes in `(requirement ...)` + `(certify ...)`: certifying against `(witness $)` flattens the requirement body into one compound sentence (losing Kleene decomposition), while certifying against a formula support collapses `false` into `unknown` at the outer `certify` node (`support != true → unknown`) and adds an extra implication oracle call. Reserve `requirement` + `certify` (with `--against`) for closed policy invariants and coverage auditing, or atomic witness-backed requirements.
  - Note: a `define`d sense cannot also be the head of a `(claim ...)`; attach witnesses to its `ground` contracts or to the leaf senses referenced inside its body.
- **Match the `ground` contract to what the collector actually proves:**
  - `(ground (implies (witness $run/out.csv) (pred x)) <proof>)` — **positive-only (`True | Unknown`)**: sound collector that establishes positive facts without promising exhaustiveness.
  - `(ground (implies (witness $run/anchors.json) (not (pred x))) <proof>)` — **negative-only (`False | Unknown`)**: fast pre-filter that safely clears negative cases without proving positives.
  - `(ground (iff (witness $run/surface.json) (pred x)) <proof>)` — **two-sided (`True | False | Unknown`)**: sound *and* complete collector; unlocks `False` propagation so a single `(or (dim_1) (dim_2) ...)` directly evaluates to `true` (flag), `false` (clear), or `unknown` (escalate) without duplicating `FLAG` and `CLEAR` forms.
- **Keep briefs propositional; keep routing outside.** A brief proves propositions (`true` / `false` / `unknown`) with explicit `assume`s and proof trees. Let the thin runner map `--json` verdicts to actions (auto-approve, flag, escalate to human or frontier model).
- **Decompose for System 1.** `autoground` checks claims with a System 1 oracle (`jev`) that judges atomic steps well and rejects big leaps. Break non-trivial code-to-spec or code-to-completeness proofs into small atomic claims combined with `and`, `or`, `not`, and `(detail ...)`. Avoid vague one-liners like `(claim "This PR is safe to merge" (witness $))`.
- **Stay strictly open-world on `unknown`.** Never collapse `unknown` to `false` or `true` in runner code. When Jev reads raw diffs directly and tends to return `neutral` rather than `contradicted` on clean edits, either switch that dimension to a certified complete witness via `ground (iff ...)` or pair it with an affirmative invariant sense (`keeps_*`) and check both propositions via `--json`.
- **Use `assume` sparingly and visibly—never assume the conclusion.** `assume` is only for agreed policy premises and explicit external trust boundaries (e.g. "this diff is the complete PR diff", "this DB is ground truth"), never to hide unverified collector logic. **Never restate a `certify` or `ground` obligation verbatim as an `(assume ...)`** (e.g. `"For all x, if <file> supports that P, then P"`) to make a proof pass—that short-circuits the implication check so the oracle never verifies whether your collector claims actually establish the contract. If a `certify` or `ground` implication still fails after atomic decomposition, surface that limitation to the user instead of assuming it away.
- **Syntax constraints:** never use backticks in readings or string arguments (reserved by `autoground`), and never cite a `.brief` file as a witness. Keep `and`/`or`/`not`/`implies` outside `claim` and `assume` heads (only `sentence | exists | forall` head a `claim` or `assume`), always write `ground` with an explicit `implies` / `implies ... (not ...)` / `iff` contract, and apply named requirements with parens (`(certify (inv) ...)` and `(inv)`).

### 4. Iterate against the calibration set and pressure-test for blind spots

Run the collector + brief bundle on every calibration case and inspect `--json` output (especially `oracle.choice`, `oracle.confidence`, `oracle.probabilities`, and `expanded`) for misses:

- A claim fails or returns `unknown` on a clear case because the logical leap is too big → decompose it into smaller atomic claims.
- A `ground (iff ...)` certificate fails or passes intermittently → check whether the collector is actually complete (e.g. a brittle regex won't pass completeness; use a real parser/query) and decompose any long compound collector claim into shorter atomic lemmas until the certificate passes reliably on a single run. **Never add a retry loop in the runner to mask a flaky certificate**—retrying until green multiplies cost and statistically weakens the soundness bar.
- A claim returns `unknown` because the witness is noisy, truncated, or missing paired context → improve how the collector slices or summarizes witnesses.
- A negative or synthetically perturbed case still passes → you found a gap in the brief or an omission in the collector; fix it.

**Pressure-test completeness before finalizing.** `autoground check` verifies soundness, not completeness, and calibration sets are small. Actively try to break your collector and brief on blind spots—such as diff context truncation (`git diff -U3` hiding enclosing trait/function headers), inline `#[cfg(test)]` blocks, untracked or renamed files, alternate entry points, or unanchored paths. When the scope spans multiple modules, spawn a focused subagent to try to construct an adversarial case that slips past the collector or brief, and add any real break to the calibration set.

**No silent weakening and bounded polish:** do not contort wording, overfit heuristics to a single calibration example, or quietly drop a failing dimension. Keep iteration passes focused; if a judgment remains borderline after atomic decomposition and cleaner witness pairing, record it explicitly as an `(assume ...)` or escalation boundary rather than faking precision.

`autoground check` is not perfectly deterministic; aim for clear, well-separated claims rather than brittle phrasing.

### 5. Package, run on the live target, and hand off

Put the compiled framework in a clean, self-contained directory (ask the user or pick a sensible location such as `briefs/<name>/`) containing:

- The ontology and decision/grounding brief(s) (`*.brief`)
- The context gatherer / runner script (executable, with clear usage and `params.json` contract)
- A calibration runner or fixture script so the user can re-verify the framework as it evolves

Run the finished bundle against the user's live target so they see it working on real input, then report back concisely:

1. **The decision framework**: ontology requirements and probe definitions, grounding contracts (`implies` / `implies not` / `iff`), any conceptual `term`s introduced for disambiguation, and every `assume` used.
2. **Witness collection**: what raw or parsed artifacts are gathered, plus any known blind spots or trust boundaries surfaced during completeness pressure-testing.
3. **Calibration results**: how the bundle performed on positive, negative/synthetic, and borderline cases (including how `unknown` is handled and whether broken collectors fail closed).
4. **Live run output, cost, and latency**: the actual result produced by running the bundle, along with observed `autoground check` spend and runtime.
5. **How to re-run**: the exact command for running the framework and its calibration check.
