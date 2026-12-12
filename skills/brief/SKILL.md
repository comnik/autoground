---
name: brief
description: Build and verify a grounded explanation or conceptual model of any aspect of a codebase the user is interested in. Use when the user runs /brief.
argument-hint: "[instructions]"
disable-model-invocation: true
compatibility: Requires the autoground CLI on PATH (use the setup-autoground skill if missing).
license: MIT
---

At the speed agents are moving, any dormant misunderstandings between collaborators get amplified much more quickly than before. Different terminology for the same concept leaks into the codebase at every level of granularity. As a result, everyone's mental model of the system ends up drifting from the conceptual model that is actually implemented.

Help the user realign their mental model with the current state of the codebase by producing a grounded explanation backed by a verified `brief`.

## Workflow

### 1. Explore and draft unaided first

Before writing any `brief` syntax, explore the codebase broadly enough to answer the user's question thoroughly and at the right level of abstraction.

Draft your explanation in natural language first. Prioritize clarity, conceptual framing, and completeness—covering architecture, invariants, lifecycles, and edge cases.

### 2. Distill into a `brief` and run a first check

Translate the substantive claims from your draft into a `.brief` file (refer to the `brief-language` skill for documentation of the brief language) and run `autoground check`.

- **Keep claims short and atomic:** aim for one concrete fact per claim rather than multi-clause paragraphs—long compound claims sit near the judge's confidence boundary and become flaky.
- **Treat failures as findings:** when a drafted claim fails `autoground check`, re-read the code and check your own assumptions. If the draft was imprecise or wrong, fix both the brief and your explanation. If the user's prompt contained a false premise, report that misalignment explicitly.
- **Bridge abstractions instead of flattening them:** keep high-level conceptual terms in your explanation and top-level brief claims, and use `(term ...)` abbreviations and `(detail ...)` scopes to ground them down to concrete code identifiers and source witnesses. Keep the *user-facing explanation* focused, while letting the brief hold whatever detail it needs to discharge the full argument.
- **Don't over-polish yet:** limit this pass to fixing real factual errors and obvious missing witnesses (1–2 runs). Leave borderline near-misses to settle after completeness testing.

### 3. Pressure-test the brief for completeness, then finalize

`autoground check` verifies soundness (what you said is true), not completeness (what you left out). Treat the concepts, claims, and open threads in your `.brief` as a checklist to audit for blind spots within the scope of the user's question—do not wait for a 100% green check to do this step:

- **Exhaustiveness:** are there other callers, writers, state transitions, entry points, or variants not mentioned?
- **Exceptions and boundaries:** when does a stated relationship *not* hold? Are there special cases, overrides, or error paths?
- **Terminology drift:** does the codebase use a different name for the same concept elsewhere, or reuse the same name to mean something subtly different?

When the topic spans multiple modules or files, spawn focused research subagents in parallel and hand each one a specific slice of the brief to challenge (e.g., *"here are our claims about X—what callers, mutators, or sibling remnants are missing?"*, *"what exceptions bypass Y?"*).

Fold any newly discovered facts into the brief and run a final `autoground check` (at most 1–2 quick decomposition passes):

- **No silent weakening:** every substantive factual claim in your final explanation must either pass `autoground check` or be weakened to an `(assume ...)`. Never quietly delete a failing conclusion from the brief while keeping it in your explanation.
- **Know when to use `(assume ...)`:** if a claim still sits on the confidence boundary after atomic decomposition, or depends on repo-wide absence (*"no other callers in the repo"*) or code outside the repository, record it as an explicit `(assume ...)` rather than contorting wording or citing non-portable paths outside the repo.

### 4. Present in the conversation

Present the revised, grounded explanation directly in chat in whatever format best fits the user's question and instructions (usually concise prose, tables, or inline diagrams when helpful).

Include:
- **The `.brief` path** so the user can inspect it or re-run `autoground check`.
- **What verification caught:** briefly call out any initial assumptions or draft claims that `autoground check` or pressure-testing falsified or refined—along with any claims that could not be verified, any `assume`s used, any terminology mismatches with the user's prompt, and any conceptual `term`s you introduced to disambiguate things with no single identifier in code (skip pure brief-internal shorthands). This can be immensely important for the user to trust the explanation.

## Guidelines for writing an effective brief

Refer to the `brief-language` skill for documentation of the brief language.

- **Consistent terminology (`name` vs. `term` vs. `sense`):** aligning mental models requires using the same name for things that relate in the same way.
  - Use `(name ...)` for identifiers that actually appear in the codebase, and prove what they do in separate grounded claims.
  - Use `(term ...)` only as a short, claim-free stipulative abbreviation when a concept has no single identifier in code (e.g. an endpoint path or a list of types). Avoid packing multi-clause explanations or ungrounded qualifiers into a `term` — because `term` expands inline into every claim that uses it, every phrase in its reading must be grounded by that claim's witness or premises. When a claim with a `term` fails, inspect the `;; expanded:` line printed by `autoground check` (or `"expanded"` in `--json`) to see the exact sentence judged.
  - Use `(sense ...)` for relations and standalone propositions.
  - If the user uses a different name than the codebase, point it out.
- **Prefer source witnesses:** strongly prefer source files as witnesses. Use derived documentation (e.g. markdown files) cautiously, as it may have drifted, and call it out to the user when a non-source witness is needed.
- **Decompose rather than game the judge:** if `autoground check` rejects a claim, break it into smaller, more atomic propositions combined via `and`, `or`, `not`, or `(detail ...)`. Remember the goal is real understanding, not passing the check at all costs—if you have to contort wording to get a claim accepted, stop and surface that back to the user.
- **Use `assume` sparingly and visibly:** new assumptions should be introduced as sparingly as possible; always prefer `claim` with a witness. `assume` is ok for user-provided principles, explicit scope boundaries, or claims that cannot be cleanly witnessed within the repo. Flag every `assume` to the user.
- **Expect mild nondeterminism:** `autoground check` is not perfectly deterministic. A robust brief with the occasional near miss is expected and acceptable.
