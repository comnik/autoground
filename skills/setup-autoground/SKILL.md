---
name: setup-autoground
description: Install the autoground CLI binary from GitHub Releases and configure TYPESAFE_API_KEY. Use when the user runs /setup-autoground, or whenever autoground is missing from PATH or TYPESAFE_API_KEY is unset.
license: MIT
---

# Set up `autoground`

Install the `autoground` CLI binary and ensure `TYPESAFE_API_KEY` is configured so `autoground check` can run.

## 1. Check current state

Check whether `autoground` is already available and whether `TYPESAFE_API_KEY` is set (never print the key's value):

```bash
command -v autoground && autoground --version
test -n "${TYPESAFE_API_KEY:-}" && echo "TYPESAFE_API_KEY is set" || echo "TYPESAFE_API_KEY is missing"
```

Skip any step below that is already satisfied.

## 2. Install the `autoground` binary

Detect OS and CPU architecture (`uname -s` and `uname -m`) and map to the GitHub Release target:

| OS | Architecture | Target |
|---|---|---|
| Linux | `x86_64` / `amd64` | `x86_64-unknown-linux-musl` |
| Linux | `aarch64` / `arm64` | `aarch64-unknown-linux-musl` |
| Darwin | `arm64` / `aarch64` | `aarch64-apple-darwin` |
| Darwin | `x86_64` | `x86_64-apple-darwin` |

Download the tarball and `SHA256SUMS.txt` into a temporary directory, verify the checksum, and extract `autoground` into `~/.local/bin`:

```bash
set -euo pipefail
TARGET="<target-from-table>"
BASE="https://github.com/comnik/autoground/releases/latest/download"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

curl -fsSL "$BASE/autoground-${TARGET}.tar.gz" -o "$TMP/autoground-${TARGET}.tar.gz"
curl -fsSL "$BASE/SHA256SUMS.txt" -o "$TMP/SHA256SUMS.txt"

(
  cd "$TMP"
  if command -v sha256sum >/dev/null 2>&1; then
    grep "autoground-${TARGET}.tar.gz" SHA256SUMS.txt | sha256sum -c -
  else
    grep "autoground-${TARGET}.tar.gz" SHA256SUMS.txt | shasum -a 256 -c -
  fi
)

mkdir -p "$HOME/.local/bin"
tar -xzf "$TMP/autoground-${TARGET}.tar.gz" -C "$HOME/.local/bin" autoground
chmod +x "$HOME/.local/bin/autoground"
```

Ensure `~/.local/bin` is on `PATH`. If `command -v autoground` still fails, add `export PATH="$HOME/.local/bin:$PATH"` to the user's shell profile (e.g. `~/.zshrc`, `~/.bashrc`, or `~/.profile`) and export it for the current session.

If the platform is not in the release table or release downloads are unavailable, fall back to building from source (requires Rust 1.88+):

```bash
cargo install --git https://github.com/comnik/autoground.git --locked
```

## 3. Configure `TYPESAFE_API_KEY`

If `TYPESAFE_API_KEY` is not set:

1. Explain to the user that `autoground` calls the TypeSafe Jev API, which incurs API usage (capped at 1 cent per run by default via `--budget`).
2. Ask them to create a key at https://console.typesafe.ai/keys and set `TYPESAFE_API_KEY` in their environment (or bot secrets/env config).
3. If they provide a key to persist locally, store it in their shell profile or environment config outside any git repository—never commit it or echo it into project files.

## 4. Verify the installation

Confirm the binary runs:

```bash
autoground --version
```

Once `TYPESAFE_API_KEY` is set, run a minimal end-to-end smoke check in a temporary directory:

```bash
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
printf 'Status: ok\n' > "$TMP/fact.txt"
printf '(claim "Status is ok" (witness $))\n' > "$TMP/smoke.brief"
autoground check "$TMP/smoke.brief" "$TMP/fact.txt"
```

Confirm exit status `0`, then report back that `autoground` is installed and ready.
