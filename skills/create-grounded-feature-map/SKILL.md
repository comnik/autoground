---
name: create-grounded-feature-map
description: Create a grounded, multi-file feature map of a codebase using Markdown with hidden brief fences verified by autoground check. Use when the user runs /create-grounded-feature-map.
argument-hint: "[path or scope]"
disable-model-invocation: true
compatibility: Requires the autoground CLI on PATH (use the setup-autoground skill if missing).
license: MIT
---

# Create a grounded feature map

Feature documentation rots the moment the code changes. A grounded feature map pairs human-readable, user-POV Markdown with hidden `brief` fences so `autoground check <map-dir>` can verify the whole directory against the codebase in one pass—catching drift cheaply for both humans and cold agents reading the repo later.

## 1. Interview the repo, not the user

Explore the codebase before asking questions. Inspect user-facing surfaces and entry points—CLI subcommands, public API exports, HTTP routes, UI views, config schemas, core modules, and existing README/docs—to understand what capabilities the codebase actually provides.

- Default output directory: `briefs/features/` (use the path from the user's prompt if they specify one).
- Only ask the user what cannot be inferred from the repo (for example, if the repo is very large and needs scoping to a specific subsystem).

## 2. Plan the map layout

- When the user scopes the map to a specific subsystem or area, sweep that area's config schemas, CLI commands, and public API surface completely so no user-facing feature in scope is missed.
- When mapping an entire repository with no narrower scope, aim for the **top 3–7 user-facing features** to start (or cover all of them if the repo is small), and list any discovered secondary features you deferred in your final summary.

Put one `<feature>.md` per feature under the map directory:

```text
briefs/features/
  README.md            # Index of features and how to re-check the map
  vocabulary.brief     # Optional: shared (ns ...) declarations used across 2+ files
  <feature-1>.md
  <feature-2>.md
```

- Only create `vocabulary.brief` when multiple feature files share core domain concepts whose terminology must stay consistent across files. Do not create a namespace or declare symbols that no claim uses.

## 3. Write the feature map with hidden `brief` fences

### `README.md`

Write a concise index covering:
- What the codebase's user-facing surface is.
- A table or list linking every sibling `<feature>.md` with a one-line summary.
- The exact command to re-check the directory (e.g. `autoground check briefs/features --budget 10`).

`README.md` can be a pure index with no `brief` fences (`autoground check <dir>` skips Markdown files without `brief` blocks), or it can optionally ground top-level surface claims.

### Each `<feature>.md`

Write from the user's point of view—tailored to whatever surface this repo exposes (library, CLI, service, or UI). Organize each file around four H2 sections:

- **`## Sub-features`** — what this capability covers.
- **`## How to reach it`** — concrete user-facing entry points (CLI commands/flags, public API functions/types, routes, config keys, or UI paths).
- **`## Behavior & invariants`** — the rules, lifecycles, defaults, and guarantees that define how it works.
- **`## Gotchas & boundaries`** — preconditions, edge cases, failure modes, and explicit limitations.

Embed hidden `brief` fences directly beneath the sections they ground, wrapping each fence in an HTML comment with `<!--` and `-->` on their own lines so rendered Markdown stays clean while `autoground check` still extracts every fence:

    <!--
    ```brief
    (claim "..."
      (witness "../../src/example.rs"))
    ```
    -->

### Grounding guidelines

Refer to the `brief-language` skill for full `brief` syntax.

- **One program per `.md` file:** `autoground check` concatenates every ```` ```brief ```` fence in a Markdown file in document order. If a file uses `(ns ...)` or `(:require ...)`, put it once at the top of the **first** `brief` fence in that file.
- **Relative witness paths:** every `(witness "...")` path resolves relative to that `.md` file's own directory (for example, `../../src/...` from `briefs/features/<feature>.md`).
- **Ground what rots, not every bullet:** verify the load-bearing facts—entry points, flags/signatures/routes, key invariants, preconditions, and gotchas—rather than mirroring every prose sentence.
- **Keep claims short and atomic:** one concrete fact per claim. If a claim fails, decompose it with `and`, `or`, `not`, or `(detail ...)` instead of contorting wording to appease the judge.
- **Terminology (`name` vs. `term` vs. `sense`):**
  - Use `(name ...)` for real identifiers in code, and never leave unused `(name ...)` declarations.
  - Use `(term ...)` only as a short, claim-free abbreviation when a concept has no single identifier in code (write its reading without a leading article so it splices cleanly; inspect `;; expanded:` on failures).
  - Use `(sense ...)` for relations and standalone propositions.
- **Witness discipline:** prefer focused source files as witnesses. `autoground` automatically splits large single files into chunks (up to 128 KiB per chunk), so citing a large file works—it just uses more tokens; multi-file joint witnesses under one `and` share the 128 KiB limit. Flag derived docs if used.
- **Use `assume` sparingly and visibly:** record out-of-repo dependencies, explicit scope boundaries, or repo-wide absence claims (*"no other callers in the repo"*) as `(assume ...)` rather than stretching a single-file witness.

## 4. Prove the map before handing it over

A feature map that has not been checked is a draft, not a deliverable.

1. Check each `<feature>.md` individually as you write it (`autoground check briefs/features/<feature>.md`). Treat failures as findings: re-read the source and fix both the prose and the `brief` fence when you misread the code. Limit polishing to 1–2 passes per file.
2. **No silent weakening:** never delete a failing claim from a `brief` fence while leaving the unverified statement in the Markdown prose. Either fix the prose, decompose the claim, or weaken it explicitly to an `(assume ...)`.
3. Run a full directory check at the end:
   ```bash
   autoground check briefs/features --budget 10
   ```
   Directory checks share a single `--budget` cap (default `1` cent), so raise `--budget` if the map has many files or large witnesses. Expect mild nondeterminism—an occasional near-miss is normal.

Present a brief summary to the user: the map directory and files created, check results, any `(assume ...)`s used, and any conceptual `(term ...)`s introduced.

## 5. Offer upkeep and automation

Point the user at `/ground-feature-map` for keeping the map honest as the codebase evolves.

Also offer—without modifying CI configs or git hooks unless they ask—to wire `autoground check <map-dir>` into their workflow:
- **CI (recommended):** run `autoground check <map-dir> --budget <cents>` on PRs or on a schedule with `TYPESAFE_API_KEY` stored as a repository secret. This is usually a better fit than a blocking local hook because `autoground check` requires network access, an API key, and has mild nondeterminism.
- **Pre-push / pre-commit (opt-in):** available as a local alternative if they want immediate feedback before pushing, ideally scoped to commits touching source or the map directory.
