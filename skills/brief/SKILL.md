---
name: brief
description: Build and verify a grounded explanation or conceptual model of any aspect of a codebase the user is interested in. Use when the user runs /brief.
argument-hint: "[instructions]"
disable-model-invocation: true
compatibility: Requires the autoground CLI on PATH.
license: MIT
---

At the speed agents are moving, any dormant misunderstandings between collaborators get amplified much more quickly than before. Different terminology for the same concept leaks into the codebase at every level of granularity. As a result, everyone's mental model of the system ends up drifting from the conceptual model that is actually implemented.

Help the user realign their mental model with the current state of the codebase by producing a grounded explanation backed by a verified `brief`.

## Workflow

### 1. Explore and draft unaided first

Before writing any `brief` syntax, explore the codebase broadly enough to answer the user's question thoroughly and at the right level of abstraction.

Draft your explanation in natural language first. Prioritize clarity, conceptual framing, and completeness—covering architecture, invariants, lifecycles, and edge cases.

### 2. Distill into a `brief` and ground it

Translate the substantive claims from your draft into a `.brief` file (refer to `references/` for documentation of the brief language) and validate it with `autoground check`.

- **No silent weakening:** every substantive factual claim in your final explanation must either pass `autoground check` or be weakened to an `(assume ...)`. Call out assumptions to the user.
- **Treat failures as findings:** when a drafted claim fails `autoground check`, re-read the code and check your own assumptions. If the draft was imprecise or wrong, fix both the brief and your explanation. If the user's prompt contained a false premise, report that misalignment explicitly.
- **Bridge abstractions instead of flattening them:** keep high-level conceptual terms in your explanation and top-level brief claims, and use nullary senses and `(detail ...)` scopes to ground them down to concrete code identifiers and source witnesses. Keep the *user-facing explanation* focused, while letting the brief hold whatever detail it needs to discharge the full argument.

### 3. Pressure-test for completeness

`autoground check` verifies soundness (what you said is true), not completeness (what you left out). Once your brief passes, actively pressure-test its key concepts, relationships, and invariants within the scope of the user's question:

- **Exhaustiveness:** are there other callers, writers, state transitions, entry points, or variants not mentioned?
- **Exceptions and boundaries:** when does a stated relationship *not* hold? Are there special cases, overrides, or error paths?
- **Terminology drift:** does the codebase use a different name for the same concept elsewhere, or reuse the same name to mean something subtly different?

When the topic spans multiple modules or files, consider spawning focused research subagents in parallel to investigate specific completeness questions (e.g., *"what are all callers or mutators of X?"*, *"what exceptions bypass Y?"*). Ground any newly discovered facts—including exhaustiveness or negative claims where helpful—into the brief and re-run `autoground check`.

### 4. Present in the conversation

Present the revised, grounded explanation directly in chat in whatever format best fits the user's question and instructions (usually concise prose, tables, or inline diagrams when helpful).

Include:
- **The `.brief` path** so the user can inspect it or re-run `autoground check`.
- **What verification caught:** briefly call out any initial assumptions or draft claims that `autoground check` or pressure-testing falsified or refined—along with any claims that could not be verified, any `assume`s used, and any terminology mismatches with the user's prompt. This can be immensly important for the user to trust the explanation.

## Guidelines for writing an effective brief

Refer to `references/` for documentation of the brief language.

- **Consistent terminology:** aligning mental models requires using the same name for things that relate in the same way. Tie concepts cleanly to actual names in the codebase where they exist, and use the same name for the same concept throughout. When introducing a higher-level conceptual name that has no single identifier in code, define it with a nullary sense. If the user uses a different name than the codebase, point it out.
- **Prefer source witnesses:** strongly prefer source files as witnesses. Use derived documentation (e.g. markdown files) cautiously, as it may have drifted, and call it out to the user when a non-source witness is needed.
- **Decompose rather than game the judge:** if `autoground check` rejects a claim, break it into smaller, more atomic propositions combined via `and`, `or`, `not`, or `(detail ...)`. Remember the goal is real understanding, not passing the check at all costs—if you have to contort wording to get a claim accepted, stop and surface that back to the user.
- **Use `assume` sparingly and visibly:** never use `assume` for claims about the codebase; always use `claim` with a witness. Reserve `assume` for user-provided principles or explicit scope boundaries, and flag every `assume` to the user.
- **Expect mild nondeterminism:** `autoground check` is not perfectly deterministic. A robust brief with the occasional near miss is expected and acceptable.
