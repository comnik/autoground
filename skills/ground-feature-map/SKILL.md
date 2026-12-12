---
name: ground-feature-map
description: Re-ground and maintain a feature map against the current codebase using autoground check, fixing drifted docs, retrofitting ungrounded feature files, and catching missing features. Use when the user runs /ground-feature-map.
argument-hint: "[map-dir]"
disable-model-invocation: true
compatibility: Requires the autoground CLI on PATH (use the setup-autoground skill if missing).
license: MIT
---

# Ground a feature map

A feature map drifts as soon as the codebase moves. Use `autoground check` as a fast static drift detector so you only inspect what actually failed or lacks grounding, then sweep recent changes for newly added features.

This skill works both for **maintaining** a map created with `/create-grounded-feature-map` and for **retrofitting** an existing ungrounded feature map with hidden `brief` fences.

## Outcomes

Pick one outcome at the end and state it clearly:

- **clean** — index is accurate, every feature file is grounded and passes `autoground check`, and no missing features were found.
- **changed** — map updated (drifted claims fixed, ungrounded files grounded, and/or missing features added) and re-verified with `autoground check`.
- **blocked** — grounding could not finish (for example, missing `TYPESAFE_API_KEY`, an oversized witness that cannot be cleanly cited, or an unresolved ambiguity). State exactly what blocked it.

## Edit scope

Only edit files inside the feature map directory (`README.md`, `<feature>.md`, and `vocabulary.brief` if present). **Never edit product code during a grounding pass:** if a claim fails because the code no longer behaves as documented, distinguish between **map drift** (an intentional code change—update both prose and `brief` fences) and a **product regression** (a bug in the codebase—report it to the user and do not paper over it in the map).

## Workflow

### 0. Locate the map

Use the directory passed as an argument if provided. Otherwise look for `briefs/features/`, `docs/features/`, or `features/`.
- If multiple candidates exist, ask the user which one to ground.
- If none exists, stop and point the user at `/create-grounded-feature-map`.

### 1. Index hygiene

Read `<map-dir>/README.md` and list its sibling `.md` files. Fix missing, dead, or duplicate index entries so `README.md` matches the directory.

### 2. Run the static drift check

Run a full directory check first:

```bash
autoground check <map-dir> --budget 10
```

Raise `--budget` if the map is large (directory checks share one budget cap). From the output and file list, partition the sibling feature `.md` files into three buckets:
1. **Passing** — leave untouched unless Step 4 turns up a material omission.
2. **Failing** — record the exact failing claims and any `;; expanded:` lines.
3. **Ungrounded** — feature `.md` files skipped by `autoground check` because they contain no `brief` fences yet.

### 3. Repair drift and retrofit ungrounded files

Refer to the `brief-language` skill for `brief` syntax.

- **For each failing file:** inspect the failing claims and their cited source witnesses (check recent `git log` on those files if needed to tell intentional changes from regressions).
  - If the behavior intentionally changed (**map drift**): update both the Markdown prose and the hidden `brief` fences so they agree with the current code.
  - If the failure looks like a **product regression**: leave the claim flagged and report it clearly to the user—do not edit product code or quietly weaken the map to hide it.
  - **No silent weakening:** never delete a failing claim from a `brief` fence while keeping the unverified claim in prose. Either update the prose, decompose a compound claim, or weaken it explicitly to `(assume ...)`.
- **For each ungrounded feature `.md` file:** read its prose alongside the relevant source files and add hidden `brief` fences grounding its load-bearing facts (entry points, behavioral invariants, preconditions/gotchas—not every prose bullet). Wrap each fence in an HTML comment with `<!--` and `-->` on their own lines:

      <!--
      ```brief
      (claim "..."
        (witness "../../src/example.rs"))
      ```
      -->

  Keep `(ns ...)` / `(:require ...)` at most once in the first fence of a file, resolve `(witness "...")` paths relative to that `.md` file's directory, and avoid unused `(name ...)` declarations.
- Check each edited file individually with `autoground check <file>` as you iterate (1–2 quick passes per file).

### 4. Sweep recent churn for missing features

Check recent git history and top-level user-facing entry points (CLI commands, public exports, routes, modules) for user-facing capabilities that are missing from the map.
- Require concrete source paths before calling a feature missing.
- For small, clear additions, create a grounded `<feature>.md` following the map's existing sections and add it to `README.md`. If several large features are missing, list them with their source paths and ask the user how much to add now.

### 5. Re-check and report

Re-run `autoground check <map-dir> --budget <cents>` across the whole directory to confirm everything passes (remember `autoground check` is mildly nondeterministic—re-run a single borderline file once before rewriting a sound claim).

Report concisely to the user:
- The outcome (**clean**, **changed**, or **blocked**).
- Files checked, updated, retrofitted, or added.
- Confirmed drift fixed, any suspected product regressions, and any `(assume ...)`s in the map.

If the repo does not already run `autoground check <map-dir>` automatically, offer—without editing CI or git hooks unasked—to wire it into CI (a PR or scheduled workflow using `TYPESAFE_API_KEY` as a secret is recommended over a blocking `pre-commit` hook, since `autoground check` uses the network/API and is mildly nondeterministic) or into an opt-in local pre-push / pre-commit hook.
