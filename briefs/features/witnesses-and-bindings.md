# Witnesses and runtime bindings

Claims ground themselves in files through `(witness ...)`. `autoground` supports relative source files, multi-file joint witnesses, PNG/JPEG image witnesses, automatic slicing of large text files, and runtime parameter/file bindings via `$`, `--bind`, and `--params`.

## Sub-features

- **Relative and joint text witnesses:** cite one or more files relative to the brief's directory; multiple paths under a single `(witness ...)` are sent together in one oracle state.
- **Automatic single-file slicing:** single text files exceeding the per-request body budget are split into chunks on newline boundaries so a claim passes if any chunk entails it.
- **Image witnesses:** PNG and JPEG screenshots or diagrams can be cited directly or mixed with text files in a joint witness, with automatic orientation, resizing, white-padding, and baseline JPEG normalization.
- **Runtime bindings and parameters:** bind `(witness $)` to a positional file or stdin (`-`), bind `(witness $name)` and `(witness $name/rel/path)` to files or directories, and substitute `(name $key)` runtime parameters via `--bind` or `--params`.

<!--
```brief
(ns autoground.features.witnesses-and-bindings)

(claim "a witness can cite relative paths, the positional $ file, $name, or $name/rel paths"
  (witness "../../src/check/mod.rs"))

(claim "a joint witness can combine text files and image assets in one oracle request"
  (witness "../../src/check/mod.rs"))
```
-->

## How to reach it

In a brief:
- `(witness "path/to/file.rs")` — file relative to the brief's directory.
- `(witness "a.rs" "b.rs" "shot.png")` — joint witness judged as a single state.
- `(witness $)` — positional file passed to `autoground check <brief> <file>` (or `-` to read from stdin).
- `(witness $diff)` / `(witness $run/out.csv)` — named file or file inside a bound directory.
- `(name $customer)` — top-level runtime parameter substituted into sentences.

From the CLI:
```bash
autoground check brief.brief path/to/file.txt
cat file.txt | autoground check brief.brief -
autoground check brief.brief --params run/params.json --bind customer=Acme --bind run=run/
```

<!--
```brief
(claim "parse_bindings loads string, number, and boolean entries from a JSON object passed via params"
  (witness "../../src/main.rs"))

(claim "explicit bind flags override keys loaded from params"
  (witness "../../src/main.rs"))

(claim "passing dash as the positional file reads witness bytes from stdin into a temporary file"
  (witness "../../src/main.rs"))
```
-->

## Behavior & invariants

- **Body budget and slicing:** `DEFAULT_BODY_BYTES` is 128 KiB (`128 * 1024`). A single text witness larger than the body budget is split into chunks (ending on newlines when possible) up to `MAX_SLICED_BYTES` (`64 * DEFAULT_BODY_BYTES`, i.e., 8 MiB). A sliced witness succeeds (`True`) if any part entails the claim, fails (`False`) if no part entails it and at least one contradicts it, and is `Unknown` otherwise.
- **Joint witness text limit:** multi-file witnesses are never sliced; the sum of their text file sizes must fit within `DEFAULT_BODY_BYTES` (128 KiB), or the claim fails with `Failure::TooLarge`. Image files do not count against the text body budget.
- **Image normalization:** PNG (`.png`) and JPEG (`.jpg`, `.jpeg`) witnesses up to `MAX_IMAGE_BYTES` (16 MiB) are accepted. Before sending, `image_asset` rotates EXIF-oriented images upright, scales down sides over 1568 px, scales up or center-pads on white when under 280 px per side or 78,400 total pixels, and re-encodes progressive JPEGs as baseline, without modifying the file on disk. Images that already fit upright and non-progressive are sent unchanged.
- **Content-addressed image deduplication:** images are referenced by `img-<sha256>` and deduplicated within a joint witness.
- **Stdin cleanup:** when `-` is passed as `[FILE]`, stdin is written to a temporary file under `/tmp/autoground` and removed when `check_cmd` finishes.

<!--
```brief
(claim "DEFAULT_BODY_BYTES is 128 KiB"
  (witness "../../src/check/mod.rs"))

(claim "MAX_SLICED_BYTES is defined as DEFAULT_BODY_BYTES.saturating_mul(64)"
  (witness "../../src/check/mod.rs"))

(claim "submit_joint rejects a joint witness with Failure::TooLarge when total text bytes exceed the budget"
  (witness "../../src/check/mod.rs"))

(claim "image files count as zero bytes toward the joint witness text total"
  (witness "../../src/check/mod.rs"))

(claim "MAX_IMAGE_BYTES is 16 MiB"
  (witness "../../src/oracle/image.rs"))

(claim "image_asset enforces side bounds of 280 to 1568 pixels and area bounds of 78400 to 2458624 pixels"
  (witness "../../src/oracle/image.rs"))

(claim "check_cmd removes the temporary stdin file after finishing the check"
  (witness "../../src/main.rs"))
```
-->

## Gotchas & boundaries

- **Briefs cannot witness other briefs:** any witness whose path or bound cite ends in `.brief` (case-insensitive) is rejected with `Failure::BriefWitness` (`briefs can't be witnesses`).
- **Absolute paths rejected for relative witnesses:** `Filesystem` rejects absolute paths and Windows prefixes for normal `(witness "...")` paths, treating them as missing files. Bound files (`$` and `$name`) use `GivenFile` and *do* allow absolute paths.
- **Strict `$` and `--bind` matching:** citing `$` without passing `[FILE]`, or passing `[FILE]` when the brief does not cite `$`, fails with a binding error. Every explicit `--bind KEY=VALUE` must be referenced by either a `(name $KEY)` parameter or a `$KEY` witness; unused `--bind` keys fail with `unused binding`. By contrast, extra keys in `--params` JSON files are silently ignored (and non-scalar values like objects/arrays/null in `--params` are skipped).
- **Non-UTF-8 / binary non-image files:** non-image files containing NUL bytes or invalid UTF-8 are not sent raw; `read_text` replaces their body with `<binary N bytes>`.
- **Animated PNGs rejected:** PNG files containing an `acTL` chunk are rejected as `ImageError::Unsupported` (`Failure::UnsupportedImage`).
- **Directory traversal in `$name/rel`:** relative paths after `$name/` cannot use `..` (enforced by witness path parsing).

<!--
```brief
(claim "prepare_witness rejects .brief files with Failure::BriefWitness"
  (witness "../../src/check/mod.rs"))

(claim "Filesystem::resolve returns None for absolute paths so stat yields Ok(None) and read yields UniverseError::Missing"
  (witness "../../src/universe/fs.rs"))

(claim "submit_with returns CheckError::Bind when $ is cited without a default bound file or a default bound file is given without $"
  (witness "../../src/check/mod.rs"))

(claim "check_cmd returns an error for any explicit bind key not used by a program parameter or named dollar witness"
  (witness "../../src/main.rs"))

(claim "read_text replaces non-UTF-8 or NUL-containing bytes with a binary byte count placeholder"
  (witness "../../src/check/mod.rs"))

(claim "png_size rejects PNG files containing an acTL chunk as ImageError::Unsupported"
  (witness "../../src/oracle/image.rs"))
```
-->
