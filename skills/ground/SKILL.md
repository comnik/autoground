---
name: ground
description: Establish a verified link between a derived artifact and ground truth. Use when the user runs /ground.
argument-hint: "[instructions]"
disable-model-invocation: true
compatibility: Requires the autoground CLI on PATH (use the setup-autoground skill if missing).
license: MIT
---

Working with a codebase or system often involves creating derived artifacts such as documentation, formal specifications (e.g. TLA+ or Lean), or implementations derived from specs. Even if an artifact is faithful when created, subtle misunderstandings creep in immediately and drift compounds as either side evolves.

What is derived and what is ground truth depends on the context:
- Codebase as ground truth → documentation or a formal specification as derived.
- System documentation or requirements (specs, RFCs, transcripts) as ground truth → a TLA+/Lean specification or implementation as derived.

Help the user establish a verified, inspectable link between the derived artifact and the ground truth by producing a `brief` certificate checked with `autoground check`, surfacing any inconsistencies, ambiguities, or modeling abstractions along the way, and verifying that the resulting briefs reliably catch future drift on either side.

## Workflow

### 1. Frame the boundary and extract the ground-truth contract blindly

Before writing any `brief` syntax, confirm what is **derived** and what is **ground truth**.

- **Respect edit boundaries:** never silently modify the ground truth. Unless the user asked you to repair the derived artifact as part of grounding, treat discrepancies as findings to report rather than silently rewriting the artifact to match.
- **Prepare formatted documentation witnesses cleanly:** `autoground` witnesses plain text and PNG/JPEG images, not raw PDFs. When ground truth is a PDF or multi-column document, extract verbatim plain text preserving column/table reading order (never hand-editing prose) and spot-check key tables, figures, and page boundaries before citing it—garbled tables cause spurious contradictions and clipped lines cause false neutrals. For visual diagrams or complex multi-column tables in a PDF, you can also render individual pages to PNG and cite them as image witnesses.
- **Choose the right grounding structure:**
  - **Direct grounding (one `.brief` or hidden Markdown `brief` fences):** works well when grounding concise docs in source files, or compact localized pairs via direct or joint witnesses.
  - **Two-sided grounding via a blind ground-truth contract (`contract.brief`):** strongly preferred when bridging two rich or differently structured artifacts (such as a TLA+/Lean spec and system documentation or source code). **Do not read the derived artifact before `truth.brief --against contract.brief` passes** (or delegate extraction to a blind subagent that reads only the ground-truth files), and never pre-filter `contract.brief` to the intersection of both sides.
    - **Keep `contract.brief` artifact-agnostic and single-clause:** state behavioral/domain rules without referencing source-specific structure (never write *"Figure 2 lists X..."* in the contract—the derived artifact cannot certify what Figure 2 lists). Split multi-condition rules into separate single-clause `(requirement ...)` forms rather than bundling multiple conjuncts into one requirement; compound requirements let the oracle rubber-stamp a rule even when one guard is missing.
    - Verify the ground truth against the contract with `autoground check truth.brief --against contract.brief` before moving to Step 2.

### 2. Certify the derived artifact against the contract and classify failures

Now inspect the derived artifact and attempt to certify every requirement in `contract.brief` from the artifact via `autoground check artifact.brief --against contract.brief` (refer to the `brief-language` skill for full syntax). Using `--against` mechanically enforces 100% coverage of every ground-truth requirement so discrepancies surface directly as failing `(certify ...)` checks rather than silent omissions.

- **Raise one level of abstraction per join:** keep leaf claims short, atomic, and close to the witness text (one concrete fact per claim), then bridge upward from concrete identifiers or clauses to shared domain statements via intermediate lemmas (`(sense ...)` / `(define ...)` / `(detail ...)`). Jumping directly from raw formal syntax to abstract English in a single hop is the main cause of spurious `unknown` misses.
- **Treat failures as findings, not puzzles to game:** `autoground` only proves that the two sides disagree—attributing which side has the bug requires evidence (internal self-contradiction, cross-doc agreement, or explicit design notes), never assuming the formal spec is automatically right. Classify each failure cleanly:
  - **Bug or invariant violation in the derived artifact:** the artifact contradicts an internally consistent ground truth—leave the requirement flagged/failing and report clearly (noting whether it affects core safety or auxiliary invariants) rather than deleting the requirement from `contract.brief` or massaging wording to pass.
  - **Bug, ambiguity, or underspecification in ground truth:** the ground truth contradicts itself (e.g. a broken doc example or inconsistent prose) or leaves a case unspecified—cite the concrete evidence and record any chosen interpretation as an explicit `(assume ...)`.
  - **Accepted intentional modeling relaxation or scope cut:** the derived artifact deliberately weakens, refines, or omits a detail (e.g. weaker self-messaging, split atomic steps, omitted diagnostics or liveness)—keep the requirement visible rather than silently dropping it, recording the waiver explicitly (e.g. via a human-reviewable `--assumptions waivers.brief` allowlist or explicit divergence note in `correspondence.brief`).
  - **Logical leap too big for System 1:** decompose into smaller atomic leaf claims bridged by intermediate domain statements (`and`, `or`, `not`, `implies`, or `(detail ...)`).
- **Iterate cleanly on fixable misses:** fix real factual errors and missing witnesses first, then decompose fixable borderline (`unknown` with high `e`) claims using intermediate domain bridges so that only genuine divergences and true confidence-boundary cases remain failing.

### 3. Audit the reverse direction (Artifact → Ground Truth) and completeness

`autoground check` verifies soundness (what you claimed holds), not completeness (what you left out). **Do not skip this step**, even when Step 2 already found divergences—bugs hidden inside extra guards, missing preconditions, or subtle transitions in the artifact often only appear when auditing backwards from the artifact:

- **Artifact → ground truth (no ungrounded axioms or silent liberalizations):** walk through every non-trivial definition, axiom, transition, guard, invariant, or parameter in the derived artifact and check whether it traces back to ground truth—or to an explicit modeling `(assume ...)`. Record symbol-to-concept mappings, extra fields/liberalizations, proof-only variables, and ground-truth underspecifications clarified by the artifact in `correspondence.brief`.
- **Ground truth → artifact (second pass for missed rules):** check whether any documented rules, edge cases, failure modes, or invariants in the ground truth were missed during Step 1 extraction.
- **Terminology drift:** does the derived artifact reuse a ground-truth name with subtly different semantics, or rename/split a concept without calling it out?

When the scope spans multiple files or sections, spawn focused read-only research subagents in parallel and hand each one a specific slice to challenge (one auditing artifact → ground truth, another auditing ground truth → artifact).

Fold newly discovered facts, gaps, or abstractions into the brief(s) and re-run `autoground check` (pass `--budget <cents>` if a multi-file check legitimately exceeds the 1-cent default cap):

- **No silent weakening:** every substantive correspondence you claim in your summary must either pass `autoground check` or be explicitly recorded as an `(assume ...)`. Never quietly delete a failing requirement or claim while leaving the unverified link standing.
- **Know what belongs in `(assume ...)`:** intentional modeling abstractions, explicit resolutions of ambiguous ground truth, external formal-tool verdicts (e.g. *"TLC verified invariants X and Y"* or *"Lean type-checked theorem Z"*—let formal tools verify formal properties while `autoground` verifies faithfulness to ground truth), repo-wide absence claims (*"no other callers/sections"*), or out-of-repo dependencies. Never assume the conclusion or restate a `certify` obligation verbatim as an `(assume ...)`.

### 4. Adversarial drift-injection testing

A brief that passes on the clean pair can still be vacuous or overly loose. Before handing off, verify that the briefs actually catch future drift on **both** sides:

- **Mutate isolated temporary copies of the real witness files:** copy the relevant brief(s) and the actual witness file(s) (preserving relative paths, e.g. the real spec/code and ground-truth text) into a temporary directory (e.g. `/tmp`)—never leave mutations in the user's repository or ground truth.
- **Target currently passing (`✓`) claims only:** mutating a claim that is already `✗` or `?` tests nothing. Induce 2–4 subtle, realistic semantic drifts across both sides (not trivial syntax breaks), especially targeting individual guards or clauses of multi-part rules:
  - *Derived artifact (e.g. TLA+/Lean/code):* flip a boundary condition (`>=` → `>`), drop one guard from a multi-guard condition (e.g. remove a term check, monotonicity check, or `forbid` precedence check), drop a persisted field on restart, or invert a condition.
  - *Ground truth (e.g. docs/RFC/code):* subtly alter a normative rule in prose (invert precedence, change an initial value, drop a precondition, or weaken an invariant).
- **Verify fail-closed behavior:** run `autoground check` on each mutated copy and confirm the targeted passing claim flips from `✓` to `✗` or `?`.
- **Tighten vacuous claims:** if a subtle semantic mutation still passes `✓`, your brief is too loose or missing a constraint (often because a compound requirement hid an unchecked clause)—split or tighten the leaf claims and `contract.brief` requirement, re-verify both the clean pair and the mutant, and remove the temporary directory when done.

### 5. Present the grounding report and certificate

Present a concise report in chat (or in whatever format best fits the user's request), including:

- **The brief path(s) and exact re-check command** (including `--against`, `--assumptions`, or `--budget` if used) so the user can inspect the certificate and re-verify as either side evolves.
- **Correspondence & terminology:** what was grounded, how key artifact symbols map to ground-truth concepts, and any conceptual `(term ...)`s introduced for disambiguation (skip pure brief-internal shorthands).
- **What verification caught:** classify findings clearly into (a) bugs or invariant violations in the derived artifact, (b) ground-truth bugs, ambiguities, or underspecifications (citing evidence for why attribution points to ground truth), (c) intentional modeling relaxations or scope cuts, and (d) any claims that remained at the confidence boundary and could not be verified.
- **Assumptions & abstraction boundaries:** every `(assume ...)` used—especially modeling simplifications, chosen interpretations of ambiguous docs, and formal-tool boundaries.
- **Adversarial drift-test results:** the subtle mutations injected on each side, whether the brief caught them (failed closed), and any vacuous claims tightened as a result.

## Guidelines for writing an effective brief

Refer to the `brief-language` skill for full `brief` grammar and constructs.

- **Consistent terminology (`name` vs. `term` vs. `sense`):**
  - Use `(name ...)` for real identifiers that appear in the artifact or ground truth, and prove what they mean in separate grounded claims. Avoid unused `(name ...)` declarations.
  - Use `(term ...)` only as a short, claim-free stipulative abbreviation when a concept has no single identifier (write its reading without a leading article so it splices cleanly). Avoid packing ungrounded claims into a `term`—it expands inline into every claim that uses it; inspect `;; expanded:` (or `"expanded"` in `--json`) whenever a claim with a `term` fails.
  - Use `(sense ...)` for relations and standalone propositions. Nullary senses are for named lemmas, invariants, or propositions—not term abbreviations.
- **Witness discipline & size limits:**
  - **Cite live source files directly—never slice source files into copied excerpts:** do not split code or specs (like `.tla`, `.lean`, `.rs`, `.md`) into copied line-range files (`slices/*.tla`, etc.). Copied slices break live re-checking when the source evolves and destroy prompt prefix caching across claims (making checks slower and more expensive). Only create extracted text or rendered page PNGs when the source format itself cannot be witnessed directly (such as a PDF).
  - Single-file witnesses auto-chunk at 128 KiB, while multi-file joint witnesses under one claim share the 128 KiB per-state body budget. Keep joint witnesses compact and focused; when files are large or conceptually distant, ground each side against its own witness up to a shared domain statement instead.
  - Never cite a `.brief` file as a witness.
  - When grounding a Markdown document in place, you can embed hidden `brief` fences wrapped in HTML comments (`<!--` and `-->` on their own lines) so `autoground check <doc.md>` verifies the document directly (witness paths resolve relative to the `.md` file).
- **Syntax constraints:** never use backticks in readings or string arguments (reserved by `autoground`); avoid literal `{...}` braces inside `(sense ...)` declarations and applied inline templates `("..." arg+)` where braces denote `{role}` holes (bare zero-arg string sentences and `(term ...)` readings accept literal braces); keep `and`/`or`/`not`/`implies` outside `claim` and `assume` heads (`claim`/`assume` take `sentence | exists | forall`); apply named requirements with parens (`(certify (inv) ...)` and `(inv)`).
- **Decompose rather than game the judge:** break failing claims into smaller atomic propositions combined via `and`, `or`, `not`, `implies`, or `(detail ...)`. Avoid packing universal claims across many actions/macros (e.g. *"all 10 other actions leave X unchanged"*) or broad negative absence claims over large documents (*"this spec never mentions Y"*) into one witness call—split multi-action checks into small per-action claims and report broad absence or borderline synthesis scores honestly instead of contorting wording. Use `autoground check --json` to inspect `oracle` choice/confidence/probabilities and `expanded` text when diagnosing misses.
- **Expect mild nondeterminism:** `autoground check` is not perfectly deterministic. Aim for crisp, well-separated claims rather than brittle phrasing; an occasional near miss is expected and acceptable.
