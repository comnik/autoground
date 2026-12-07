# Checking briefs

`autoground check` verifies claims written in `.brief` files, Markdown files containing `brief` code fences, inline brief source strings, or entire directories of briefs against the files they cite.

## Sub-features

- **Single-target check:** verify a `.brief` file, a `.md` file with fenced `brief` blocks, or an inline brief source string passed directly on the command line.
- **Directory check:** recursively scan a directory for `.brief` files and Markdown files that contain `brief` fences, checking all of them in sorted path order under one shared oracle budget.
- **Three-valued deductive proof evaluation:** combine oracle judgments on leaf witnesses and implication steps with deterministic Kleene three-valued logic (`true`, `false`, `unknown`) for `and`, `or`, `not`, and `implies`.
- **Adaptive output modes:** annotated brief source on interactive terminals, an indented proof tree when piped, or structured JSON via `--json`.

<!--
```brief
(ns autoground.features.checking-briefs)

(claim "check accepts a brief file, a Markdown file, inline source, or a directory as input"
  (witness "../../src/main.rs"))

(claim "Value implements Kleene three-valued logic with True, False, and Unknown"
  (witness "../../src/value.rs"))
```
-->

## How to reach it

Invoke the `check` subcommand from the CLI:

```bash
autoground check <INPUT> [FILE] [OPTIONS]
```

Key options:
- `<INPUT>` — path to a `.brief` file, a `.md` file with `brief` blocks, a directory, or an inline brief expression.
- `[FILE]` — optional positional file (or `-` for stdin) bound to `(witness $)`.
- `--budget <CENTS>` — per-run spend cap in cents (defaults to `1`).
- `--out <DIR>` — base directory for `trace.jsonl` session logs (defaults to `/tmp/autoground`).
- `--json` — emit a structured JSON report to stdout instead of terminal/tree output.
- `--bind KEY=VALUE` / `--params <FILE>` — bind runtime `$KEY` parameters and named witnesses.
- `--against <ONTOLOGY>` / `--assumptions <FILE>` — audit a certificate brief against an ontology and optional assumption allowlist.

<!--
```brief
(claim "the CLI defines a check subcommand with budget, out, against, assumptions, json, bind, and params flags"
  (witness "../../src/main.rs"))

(claim "check defaults budget to DEFAULT_RUN_COST_CENTS"
  (witness "../../src/main.rs"))
```
-->

## Behavior & invariants

- **Confidence trust bar:** each oracle `Choice` answer returns `entailed`, `contradicted`, or `neutral` with a `confidence` score. `DefaultStrategy` only settles a verdict to `True` or `False` when `confidence >= SUPPORT` (`0.85`); anything below `0.85` or labeled `neutral` settles to `Unknown`.
- **Deterministic connectives & lemma reuse:** `and`, `or`, and `not` are evaluated deterministically via `Value`, without calling the oracle. A sentence defined by a `claim` or `assume` is evaluated once and its settled value is propagated to all references.
- **Exit codes:**
  - `0` — every top-level claim evaluates to `True` (or a directory scan finds no briefs).
  - `1` — at least one top-level claim evaluates to `False` or `Unknown`, or `--against` finds missing certifications or unaccepted assumptions.
  - `3` — compile, parse, IO, binding, or oracle failure (including any brief failing preparation during a directory check).
- **Directory scanning:** `scan_briefs` walks the directory in sorted relative-path order, skips `.git` and paths matched by the directory's `.gitignore`, includes every `.brief` file (even unparseable ones so errors surface), and silently skips `.md` files that have no `brief` fences.
- **TTY vs. pipe output:** when stdout is a terminal, `check` prints the brief source annotated with `✓`, `✗`, and `?` gutter marks and inline failure comments; when piped, it prints an indented proof tree via `write_report`.

<!--
```brief
(claim "SUPPORT is 0.85"
  (witness "../../src/confidence.rs"))

(claim "DefaultStrategy::settle_choice sets settled to None when answer.confidence is below threshold"
  (witness "../../src/check/strategy.rs"))

(claim "finish_check returns Ok(0) when every claim has Value::True and Ok(1) otherwise"
  (witness "../../src/main.rs"))

(claim "fail prints an error to stderr and returns ExitCode::from(3)"
  (witness "../../src/main.rs"))

(claim "scan_briefs skips gitignored paths, .git, and Markdown files without brief fences"
  (witness "../../src/compiler/scan.rs"))

(claim "print_report calls autoground::report::run::write_brief when stdout is a terminal"
  (witness "../../src/main.rs"))
```
-->

## Gotchas & boundaries

- **Flags forbidden on directory checks:** directory checks reject a positional `[FILE]`, `--against`, `--bind`, and `--params`.
- **Unbound templates in directories:** if any brief in a directory cites `$` or `$name`, it fails preparation and causes the directory run to exit with code `3`. If *every* brief in the directory fails preparation, `check` exits `3` without calling the oracle.
- **`--assumptions` requires `--against`:** passing `--assumptions` alone fails immediately with exit code `3`.
- **Relative witness base directory:** file inputs (`.brief` and `.md`) resolve relative witness paths against the file's parent directory (falling back to `.` when there is no parent); inline brief source strings resolve them against `.`.
- **Missing `.brief` / `.md` paths:** a nonexistent path (not starting with `(`) ending in `.brief` or `.md` returns a `model file not found` error instead of falling back to inline brief parsing.
- **Empty directory:** scanning a directory with zero briefs prints `no briefs` in non-JSON mode (or a JSON report with an empty `files` array when `--json` is set) and exits `0`.

<!--
```brief
(claim "a directory check rejects a positional file, against, bind, and params"
  (witness "../../src/main.rs"))

(claim "passing assumptions without against returns an error"
  (witness "../../src/main.rs"))

(claim "brief_dir returns a file's non-empty parent directory and falls back to the current directory otherwise"
  (witness "../../src/main.rs"))

(claim "model_source returns input as inline source when trimmed input starts with an open parenthesis"
  (witness "../../src/main.rs"))

(claim "model_source returns an error containing model file not found when input is not a file, trimmed input does not start with an open parenthesis, and has_ext matches brief or md"
  (witness "../../src/main.rs"))

(claim "when scan_briefs returns an empty list, check_dir prints no briefs in non-JSON mode and returns Ok(0)"
  (witness "../../src/main.rs"))
```
-->
