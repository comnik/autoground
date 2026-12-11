---
name: ground
description: Establish a verified link between a derived artifact and ground truth. Use when the user runs /ground.
argument-hint: "[instructions]"
disable-model-invocation: true
compatibility: Requires the autoground CLI on PATH.
license: MIT
---

Working with a codebase or system often involves creating derived artifacts such as documentation, formal specifications (e.g. TLA+ or Lean), or implementations derived from specs. Even if an artifact is faithful when created, subtle misunderstandings creep in immediately and drift compounds as either side evolves.

What is derived and what is ground truth depends on the context:
- Codebase as ground truth → documentation or a formal specification as derived.
- System documentation or requirements (specs, RFCs, transcripts) as ground truth → a TLA+/Lean specification or implementation as derived.

Help the user establish a verified, inspectable link between the derived artifact and the ground truth by producing a `brief` certificate checked with `autoground check`, surfacing any inconsistencies, ambiguities, or modeling abstractions along the way.

## Workflow

### 1. Frame the boundary and survey both sides

Before writing any `brief` syntax, confirm what is **derived** and what is **ground truth**, and explore both sides broadly enough to inventory the key concepts, rules, transitions, invariants, and obvious gaps or simplifications.

- **Respect edit boundaries:** never silently modify the ground truth. Unless the user asked you to repair the derived artifact as part of grounding, treat discrepancies as findings to report rather than silently rewriting the artifact to match.
- **Prepare formatted documentation witnesses cleanly:** `autoground` witnesses plain text and PNG/JPEG images, not raw PDFs. When ground truth is a PDF or multi-column document, extract verbatim plain text preserving column/table reading order (never hand-editing prose) and spot-check key tables, figures, and page boundaries before citing it—garbled tables cause spurious contradictions and clipped lines cause false neutrals. For visual diagrams or complex multi-column tables in a PDF, you can also render individual pages to PNG and cite them as image witnesses.
- **Choose the right grounding structure:**
  - **Direct grounding (one `.brief` or hidden Markdown `brief` fences):** works well when grounding concise docs in source files, or compact localized pairs via direct or joint witnesses.
  - **Two-sided grounding via a shared contract/ontology:** strongly preferred when bridging two rich or differently structured artifacts (such as a TLA+/Lean spec and system documentation or source code). State the shared domain rules once (as domain `sense`s, or as single-concern `(requirement ...)` / `(define ...)` forms in a contract/ontology brief—avoid bundling multiple behaviors into one compound requirement), prove them independently from the derived artifact and from the ground truth, and explicitly map artifact symbols to ground-truth concepts plus any modeling abstractions. When strict coverage and assumption auditing matter, use `requirement` / `define` (and optional `(spec ...)`) with `certify` and `autoground check <cert.brief> --against <contract.brief> [--assumptions <allow.brief>]`.

### 2. Draft the grounding brief(s) and run a first check

Translate the correspondence into `.brief` file(s) (refer to `references/language.md` for full syntax) and run `autoground check`.

- **Raise one level of abstraction per join:** keep leaf claims short, atomic, and close to the witness text (one concrete fact per claim), then bridge upward from concrete identifiers or clauses to shared domain statements via intermediate lemmas and `(detail ...)` scopes. Avoid asking the System 1 oracle to verify a big semantic leap between prose and formal syntax in a single hop.
- **Treat failures as findings, not puzzles to game:** when a claim fails `autoground check`, re-read both sides and classify the cause:
  - **Inconsistency or bug in the derived artifact:** the artifact contradicts ground truth or violates a stated invariant—surface it clearly (and note whether it affects core safety or auxiliary invariants) rather than massaging wording to pass.
  - **Ground-truth ambiguity, gap, or underspecification:** the source is underspecified or inconsistent (common when formalizing prose documentation into TLA+ or Lean, where the formal spec often makes implicit rules or base cases explicit)—surface it clearly and record any chosen interpretation as an explicit `(assume ...)`.
  - **Intentional modeling relaxation or scope cut:** the derived artifact deliberately weakens, refines, or omits a detail (e.g. weaker self-messaging, split atomic steps, unit costs, omitting liveness)—record the abstraction boundary explicitly as an `(assume ...)`.
  - **Logical leap too big for System 1:** decompose into smaller atomic claims combined with `and`, `or`, `not`, `implies`, or `(detail ...)`.
- **Keep the first pass bounded (1–2 runs):** fix real factual errors and missing witnesses first; leave borderline near-misses to settle after completeness pressure-testing.

### 3. Pressure-test completeness in both directions, then finalize

`autoground check` verifies soundness (what you claimed holds), not completeness (what you left out). Treat your brief(s) as a checklist to audit bidirectionally before polishing to 100% green:

- **Artifact → ground truth (no ungrounded axioms):** does every non-trivial definition, axiom, transition, guard, invariant, or parameter in the derived artifact trace back to ground truth—or to an explicit modeling `(assume ...)`?
- **Ground truth → artifact (no silently dropped rules):** are there documented rules, edge cases, exceptions, failure modes, or invariants in the ground truth that the derived artifact omitted without acknowledging?
- **Terminology drift:** does the derived artifact reuse a ground-truth name with subtly different semantics, or rename/split a concept without calling it out?

When the scope spans multiple files or sections, spawn focused read-only research subagents in parallel and hand each one a specific slice to challenge (for example, one auditing artifact → ground truth for baked-in assumptions, another auditing ground truth → artifact for dropped requirements or edge cases).

Fold newly discovered facts, gaps, or abstractions into the brief(s) and run a final `autoground check` (at most 1–2 quick decomposition passes; pass `--budget <cents>` if a multi-file check legitimately exceeds the 1-cent default cap):

- **No silent weakening:** every substantive correspondence you claim in your summary must either pass `autoground check` or be explicitly recorded as an `(assume ...)`. Never quietly delete a failing claim while leaving the unverified link standing.
- **Know what belongs in `(assume ...)`:** intentional modeling abstractions, explicit resolutions of ambiguous ground truth, external formal-tool verdicts (e.g. *"TLC verified invariants X and Y"* or *"Lean type-checked theorem Z"*—let formal tools verify formal properties while `autoground` verifies faithfulness to ground truth), repo-wide absence claims (*"no other callers/sections"*), or out-of-repo dependencies. Never assume the conclusion or restate a `certify` obligation verbatim as an `(assume ...)`.

### 4. Present the grounding report and certificate

Present a concise report in chat (or in whatever format best fits the user's request), including:

- **The brief path(s) and exact re-check command** (including `--against`, `--assumptions`, or `--budget` if used) so the user can inspect the certificate and re-verify as either side evolves.
- **Correspondence & terminology:** what was grounded, how key artifact symbols map to ground-truth concepts, and any conceptual `(term ...)`s introduced for disambiguation (skip pure brief-internal shorthands).
- **What verification caught:** classify findings clearly into (a) bugs or invariant violations in the derived artifact, (b) ground-truth ambiguities or underspecifications clarified by the artifact, (c) intentional modeling relaxations or scope cuts, and (d) any claims that remained at the confidence boundary and could not be verified.
- **Assumptions & abstraction boundaries:** every `(assume ...)` used—especially modeling simplifications, chosen interpretations of ambiguous docs, and formal-tool boundaries.

## Guidelines for writing an effective brief

Refer to `references/language.md` for full `brief` grammar and constructs.

- **Consistent terminology (`name` vs. `term` vs. `sense`):**
  - Use `(name ...)` for real identifiers that appear in the artifact or ground truth, and prove what they mean in separate grounded claims. Avoid unused `(name ...)` declarations.
  - Use `(term ...)` only as a short, claim-free stipulative abbreviation when a concept has no single identifier (write its reading without a leading article so it splices cleanly). Avoid packing ungrounded claims into a `term`—it expands inline into every claim that uses it; inspect `;; expanded:` (or `"expanded"` in `--json`) whenever a claim with a `term` fails.
  - Use `(sense ...)` for relations and standalone propositions. Nullary senses are for named lemmas, invariants, or propositions—not term abbreviations.
- **Witness discipline & size limits:**
  - Single-file witnesses auto-chunk at 128 KiB, while multi-file joint witnesses under one claim share the 128 KiB per-state body budget. Keep joint witnesses compact and focused; when files are large or conceptually distant, ground each side against its own witness up to a shared domain statement instead.
  - Never cite a `.brief` file as a witness.
  - When grounding a Markdown document in place, you can embed hidden `brief` fences wrapped in HTML comments (`<!--` and `-->` on their own lines) so `autoground check <doc.md>` verifies the document directly (witness paths resolve relative to the `.md` file).
- **Syntax constraints:** never use backticks in readings or string arguments (reserved by `autoground`); avoid literal `{...}` braces inside `(sense ...)` declarations and applied inline templates `("..." arg+)` where braces denote `{role}` holes (bare zero-arg string sentences and `(term ...)` readings accept literal braces); keep `and`/`or`/`not`/`implies` outside `claim` and `assume` heads (`claim`/`assume` take `sentence | exists | forall`); apply named requirements with parens (`(certify (inv) ...)` and `(inv)`).
- **Decompose rather than game the judge:** break failing claims into smaller atomic propositions combined via `and`, `or`, `not`, `implies`, or `(detail ...)`. Avoid packing universal claims across many actions/macros (e.g. *"all 10 other actions leave X unchanged"*) or broad negative absence claims over large documents (*"this spec never mentions Y"*) into one witness call—split multi-action checks into small per-action claims and report broad absence or borderline synthesis scores honestly instead of contorting wording. Use `autoground check --json` to inspect `oracle` choice/confidence/probabilities and `expanded` text when diagnosing misses.
- **Expect mild nondeterminism:** `autoground check` is not perfectly deterministic. Aim for crisp, well-separated claims rather than brittle phrasing; an occasional near miss is expected and acceptable.
