# Preparing non-file targets (`prepare`)

`autoground prepare` materializes structured inputs that do not live as individual source files—specifically `git diff` patches and agent `chat_history.jsonl` transcripts—into a temporary directory of plain files so downstream briefs can witness them via `--bind`.

## Sub-features

- **`prepare diff`:** run `git diff` from the current directory and split the output into one patch file per changed repository path.
- **`prepare transcript`:** parse a `chat_history.jsonl` agent transcript into one file per tool call or assistant text reply, pairing each tool call with its prompt, result, and reaction.

<!--
```brief
(ns autoground.features.preparing-targets)

(claim "the CLI defines a prepare subcommand with transcript and diff subcommands"
  (witness "../../src/main.rs"))

(claim "prepare_cmd prints the created directory path to stdout and returns Ok(0)"
  (witness "../../src/main.rs"))
```
-->

## How to reach it

```bash
# Materialize current worktree diff, or pass any git diff flags/ranges/pathspecs
autoground prepare diff
autoground prepare diff --cached -U0 origin/main...HEAD -- src

# Materialize an agent transcript (file or directory containing chat_history.jsonl)
autoground prepare transcript path/to/chat_history.jsonl
autoground prepare transcript path/to/session-dir
```

Both commands print the path to the generated directory under `/tmp/autoground/prepare-<nanos>-<pid>-<n>` on stdout so callers can bind it directly (for example, `--bind diff="$(autoground prepare diff)"`).

<!--
```brief
(claim "PrepareKind::Diff forwards trailing hyphenated arguments to git diff"
  (witness "../../src/main.rs"))

(claim "create_dir creates a prepare directory under /tmp/autoground"
  (witness "../../src/prepare/mod.rs"))
```
-->

## Behavior & invariants

- **Persistent output with cleanup on error:** the created directory remains on disk after `prepare` returns; if writing any file fails before returning, `finish` removes the directory.
- **Diff splitting and path naming:** `prepare::diff` invokes `git diff --raw -z -p --no-ext-diff --no-color` before caller arguments so `--` pathspecs remain intact. Each output file keeps its `diff --git` header and is written at its relative path (using the destination path for renames and copies).
- **Brief files omitted from diffs:** changed files whose basename ends with `.brief` are omitted from the materialized diff directory so briefs are never offered as diff witnesses.
- **Transcript file layout:** `prepare::transcript` accepts either a `chat_history.jsonl` file or a directory containing `chat_history.jsonl`. Tool calls are written to `p<prompt>/c<cycle>/<index>-<tool_slug>` (containing `prompt:`, `tool:`, `result:`, and `reaction:` sections) and assistant text-only cycles are written to `p<prompt>/c<cycle>/message`.
- **Transcript filtering and pairing:** each `tool_result` is paired with its matching call via `tool_call_id`. System entries, `user` entries with `synthetic_reason`, and non-turn `user` context (missing both `prompt_index` and `<user_query>`) are omitted, while `<user_query>` turns without `prompt_index` (e.g. after compaction) are preserved.

<!--
```brief
(claim "finish deletes the created directory if writing fails"
  (witness "../../src/prepare/mod.rs"))

(claim "changes filters out .brief files via visible"
  (witness "../../src/prepare/diff.rs"))

(claim "parse_diff uses the destination path for rename and copy entries"
  (witness "../../src/prepare/diff.rs"))

(claim "exchanges reads chat_history.jsonl inside the given path when path is a directory"
  (witness "../../src/prepare/transcript.rs"))

(claim "read_prompts skips user entries that have synthetic_reason"
  (witness "../../src/prepare/transcript.rs"))

(assume "read_prompts omits user entries lacking both a numeric prompt_index and a user_query tag")

(claim "is_user_turn checks whether the text contains a user_query tag"
  (witness "../../src/prepare/transcript.rs"))

(claim "read_prompts inserts tool_result text into cycle.results keyed by tool_call_id"
  (witness "../../src/prepare/transcript.rs"))
```
-->

## Gotchas & boundaries

- **Empty diff vs. empty transcript:** an empty `git diff` succeeds and returns an empty prepared directory, whereas a transcript with zero user prompts fails with `transcript has no user prompts` (exit code `3`).
- **Diff format flags that suppress patches fail:** passing flags such as `--quiet` that make `git diff` exit with status `1` and empty stdout fails (`git diff produced no patch`).
- **Path safety guards:** both `prepare::write_bodies` and `diff::guard_id` reject absolute paths and `..` (`Component::ParentDir`) components.
- **Temporary directories are not auto-cleaned:** successful `prepare` runs leave `/tmp/autoground/prepare-*` directories on disk for subsequent `check` commands to read; callers are responsible for cleanup if desired.

<!--
```brief
(claim "pub fn parse returns Err with transcript has no user prompts when prompts is empty"
  (witness "../../src/prepare/transcript.rs"))

(claim "run_git returns an error when git diff exits with 1 and empty stdout"
  (witness "../../src/prepare/diff.rs"))

(claim "write_bodies rejects absolute paths and parent directory components"
  (witness "../../src/prepare/mod.rs"))
```
-->
