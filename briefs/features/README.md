# `autoground` Feature Map

`autoground` is an informal proof assistant CLI (`autoground check`, `autoground prepare`) and S-expression specification language (`brief`) that verifies claims in `.brief` and Markdown files against source files, images, diffs, and transcripts using TypeSafe's System One API.

## Features

| Feature | Summary |
| --- | --- |
| [Checking briefs](checking-briefs.md) | Verifying `.brief` files, Markdown `brief` blocks, inline source, and directories with three-valued logic, confidence gating, and exit codes. |
| [Witnesses and runtime bindings](witnesses-and-bindings.md) | Relative and joint witnesses, automatic text slicing, PNG/JPEG image normalization, stdin input, and `--bind` / `--params` parameterization. |
| [The `brief` language and namespaces](brief-language-and-namespaces.md) | Core `brief` declarations (`name`, `term`, `sense`, `claim`, `assume`, `detail`), Markdown fence extraction, and demand-driven workspace namespace linking. |
| [Ontologies, certification, and derived grounding](ontologies-and-certification.md) | Declaring `requirement` and `define` obligations, proving implementations with `certify`, grounding derived artifacts with `ground`, and auditing with `--against` / `--assumptions`. |
| [Oracle execution, budgets, and traces](oracle-budget-and-traces.md) | `JevOracle` batching, concurrency, retries, in-memory `CachingOracle` deduplication, `--budget` spend caps, JSON reports, and `trace.jsonl` logs. |
| [Preparing non-file targets (`prepare`)](preparing-targets.md) | Materializing `git diff` patches (`prepare diff`) and `chat_history.jsonl` transcripts (`prepare transcript`) into temporary directories for witnessing. |

## Re-checking this map

Verify every feature document in this directory against the codebase:

```bash
autoground check briefs/features --budget 10
```

Requires `TYPESAFE_API_KEY` in the environment.
