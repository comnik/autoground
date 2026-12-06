# Oracle execution, budgets, and traces

`autoground` evaluates claims against TypeSafe's System One API (`JevOracle`), batching same-state questions, overlapping HTTP requests, caching identical probes in memory, capping per-run spend, and writing a full JSONL audit trace of every exchange and verdict.

## Sub-features

- **System One HTTP client (`JevOracle`):** posts batched `Choice` questions to `/v1/systemone` with retries, backoff, and bounded concurrency.
- **In-memory deduplication (`CachingOracle`):** hashes `(kind, state, instructions, criteria)` with SHA-256 to share tickets across identical probes within a run.
- **Spend budgeting (`--budget`):** tracks cumulative USD spend per oracle instance and refuses new POSTs once the run cap is reached.
- **Session traces and structured reports:** records every oracle exchange and check verdict to an append-only `trace.jsonl` file, renders a terminal summary (with assumptions box and throughput/latency sparklines), or outputs machine-readable JSON via `--json`.

<!--
```brief
(ns autoground.features.oracle-budget-and-traces)

(claim "JevOracle posts to the /v1/systemone endpoint"
  (witness "../../src/oracle/jev.rs"))

(claim "CachingOracle deduplicates identical oracle requests by SHA-256 digest"
  (witness "../../src/oracle/cache.rs"))

(claim "Log::create_under opens trace.jsonl inside a fresh session directory and Log::append writes one JSON value per line"
  (witness "../../src/log.rs"))
```
-->

## How to reach it

Environment variables:
- `TYPESAFE_API_KEY` — required Bearer token for TypeSafe API requests.
- `TYPESAFE_BASE_URL` — optional API base URL override (defaults to `https://api.typesafe.ai`).
- `TYPESAFE_DEFAULT_MODEL` — optional model override (defaults to `jev-latest`).

CLI flags on `autoground check`:
- `--budget <CENTS>` — maximum spend for the run in cents (default: `1`).
- `--out <DIR>` — parent directory for session trace subdirectories (default: `/tmp/autoground`).
- `--json` — print structured JSON report to stdout.

<!--
```brief
(claim "JevOracle::from_env requires TYPESAFE_API_KEY and defaults base URL to https://api.typesafe.ai and model to jev-latest"
  (witness "../../src/oracle/jev.rs"))

(claim "DEFAULT_TRACE_DIR is /tmp/autoground"
  (witness "../../src/log.rs"))
```
-->

## Behavior & invariants

- **Batching and concurrency:** `JevOracle` groups queued questions that share the same `State` digest into a single POST of at most `QUESTION_BUDGET` (`100`) questions, and runs up to `POST_PARALLELISM` (`16`) POSTs concurrently.
- **Retries and timeout:** `post_json_with_retries` uses a 120-second timeout per request and retries up to `MAX_RETRIES` (`4`) attempts with exponential backoff starting at 200 ms on HTTP 429, 529, 500, 502, 503, and transport errors.
- **Budget enforcement:** `DEFAULT_RUN_COST_CENTS` is `1` (`$0.01`). Once recorded `spent_usd >= cost_limit_usd`, `pump` resolves remaining pending tickets with `OracleError::Limit`, while requests already in flight still complete. Cost prefers `usage.cost_usd` or `usage.cost` from the API response, falling back to `input_tokens` billed at `$0.042` per million tokens.
- **LRU caching with error eviction:** `CachingOracle` retains up to `DEFAULT_CACHE_CAPACITY` (`4096`) entries using LRU eviction. If `wait` returns an error for a ticket, that entry is evicted so transient failures are not reused.
- **Trace redaction:** before logging an exchange event to `trace.jsonl`, `redact_image_bytes` strips `data_base64` from image assets and records `byte_length` instead.
- **Run summary & JSON schema:** `print_run_summary` prints any `(assume ...)` sentences in a `┌ assumed, not checked` box above the summary rule, followed by trace path, throughput, latency percentiles, utilization, and overall verdict. `--json` emits `verdict`, `claims` (or `files` for directory checks), `assumptions`, `trace`, `duration_ms`, and `usage`.

<!--
```brief
(claim "QUESTION_BUDGET is 100 and POST_PARALLELISM is 16"
  (witness "../../src/oracle/jev.rs"))

(claim "MAX_RETRIES is 4 and post_json_with_retries retries HTTP 429, 529, 500, 502, and 503"
  (witness "../../src/oracle/jev.rs"))

(claim "DEFAULT_RUN_COST_CENTS is 1"
  (witness "../../src/oracle/jev.rs"))

(claim "when spent_usd reaches or exceeds cost_limit_usd, pump resolves pending tickets with OracleError::Limit"
  (witness "../../src/oracle/jev.rs"))

(claim "DEFAULT_CACHE_CAPACITY is 4096"
  (witness "../../src/oracle/cache.rs"))

(claim "CachingOracle evicts a cached entry when wait returns an error"
  (witness "../../src/oracle/cache.rs"))

(claim "redact_image_bytes removes data_base64 from request assets and replaces it with byte_length"
  (witness "../../src/oracle/jev.rs"))

(claim "check_report emits verdict, claims, assumptions, trace, duration_ms, and usage fields"
  (witness "../../src/report/json.rs"))

(claim "print_run_summary draws an assumed, not checked box before the summary rule when assumptions is non-empty"
  (witness "../../src/report/summary.rs"))
```
-->

## Gotchas & boundaries

- **Missing API key fails fast:** `JevOracle::require_api_key` fails with `OracleError::Config` before issuing any HTTP request when `TYPESAFE_API_KEY` is unset.
- **Budget cap is soft on in-flight work:** because up to `POST_PARALLELISM` requests overlap, requests already in flight when the spend cap is crossed still finish; only subsequent queued POSTs are rejected with `OracleError::Limit`.
- **Shared budget on directory checks:** `check_dir` creates one `JevOracle` wrapped in `CachingOracle` for the whole directory run, so all briefs share a single `--budget` cap (and benefit from cross-file cache hits).
- **Cache is per-process only:** `CachingOracle` is an in-memory cache; there is no on-disk cross-run response cache.
- **Image requests send a special header:** any POST containing image assets automatically attaches the HTTP header `TypeSafe-Danger-Zone-Images: true`.
- **Non-deterministic oracle verdicts:** because the proof kernel is a System One LLM, borderline claims near the `0.85` confidence threshold can occasionally flip between runs.

<!--
```brief
(claim "JevOracle::require_api_key returns OracleError::Config when TYPESAFE_API_KEY is not set"
  (witness "../../src/oracle/jev.rs"))

(claim "check_dir creates a single JevOracle wrapped in CachingOracle for all briefs in the directory"
  (witness "../../src/main.rs"))

(claim "image_headers returns the TypeSafe-Danger-Zone-Images header with value true when requests_images is true"
  (witness "../../src/oracle/jev.rs"))

(assume "TypeSafe System One API responses are non-deterministic across runs")
```
-->
