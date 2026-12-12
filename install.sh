#!/usr/bin/env bash
# Install skills/*/ into each detected coding agent's skills directory.
#
# Usage:
#   ./install.sh            copy each skill into detected agents
#   ./install.sh --all      also install for agents that are not detected
#   ./install.sh --dry-run  print the actions without writing
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SKILLS_DIR="$ROOT/skills"

ALL=0
DRY=0

usage() {
  cat <<'EOF'
Usage: ./install.sh [--all] [--dry-run]

Copy each skills/<name>/ directory that contains a SKILL.md into the skills
directory of every detected agent. Re-run after editing a skill.
EOF
}

for arg in "$@"; do
  case "$arg" in
    --all) ALL=1 ;;
    --dry-run) DRY=1 ;;
    -h|--help) usage; exit 0 ;;
    *)
      echo "Unknown argument: $arg" >&2
      usage >&2
      exit 2
      ;;
  esac
done

have() { command -v "$1" >/dev/null 2>&1; }

# An agent counts as present when its home directory exists or its binary is on PATH.
want() { # $1 home dir, $2 binary
  [ "$ALL" = 1 ] && return 0
  [ -d "$1" ] || have "$2"
}

front_name() {
  awk '
    BEGIN { part = 0 }
    /^---[ \t]*$/ { part++; next }
    part == 1 && /^name:/ {
      sub(/^name:[ \t]*/, "")
      sub(/[ \t]*$/, "")
      gsub(/^["'\'']|["'\'']$/, "")
      print
      exit
    }
    part >= 2 { exit }
  ' "$1"
}

skills=()
if [ -d "$SKILLS_DIR" ]; then
  for dir in "$SKILLS_DIR"/*/; do
    [ -d "$dir" ] || continue
    [ -f "${dir}SKILL.md" ] || continue
    skills+=("$(basename "$dir")")
  done
fi

if [ "${#skills[@]}" -eq 0 ]; then
  echo "No skills found in $SKILLS_DIR. Each skill needs skills/<name>/SKILL.md." >&2
  exit 1
fi

for name in "${skills[@]}"; do
  declared="$(front_name "$SKILLS_DIR/$name/SKILL.md")"
  if [ -n "$declared" ] && [ "$declared" != "$name" ]; then
    echo "Warning: skills/$name/SKILL.md declares name '$declared'." >&2
  fi
done

place() { # $1 dest root, $2 skill name
  local src="$SKILLS_DIR/$2"
  local dest="$1/$2"

  if [ "$DRY" = 1 ]; then
    echo "copy $src -> $dest"
    return
  fi

  mkdir -p "$1"
  rm -rf "$dest"
  cp -R "$src" "$dest"
}

INSTALLED=()

install_into() { # $1 label, $2 skills root
  local name
  for name in "${skills[@]}"; do
    place "$2" "$name"
  done
  INSTALLED+=("$1  $2")
}

if want "$HOME/.grok" grok; then
  install_into "Grok" "$HOME/.grok/skills"
fi

if want "$HOME/.claude" claude; then
  install_into "Claude Code" "$HOME/.claude/skills"
fi

if want "$HOME/.cursor" cursor; then
  install_into "Cursor" "$HOME/.cursor/skills"
fi

if want "$HOME/.codex" codex; then
  install_into "Codex" "$HOME/.codex/skills"
fi

if want "$HOME/.hermes" hermes; then
  install_into "Hermes" "$HOME/.hermes/skills"
fi

OC_CFG="${XDG_CONFIG_HOME:-$HOME/.config}/opencode"
if want "$OC_CFG" opencode; then
  install_into "opencode" "$OC_CFG/skills"
fi

# Codex, Cursor, Gemini, Copilot, and Grok also read this vendor-neutral home.
# Grok and Claude already have their own directories, so this is only added when
# the directory is already there, or when --all is set.
if [ "$ALL" = 1 ] || [ -d "$HOME/.agents" ]; then
  install_into "Agent Skills" "$HOME/.agents/skills"
fi

if [ "${#INSTALLED[@]}" -eq 0 ]; then
  echo "No supported agents detected. Re-run with --all to install for every supported agent." >&2
  exit 1
fi

echo
printf '  %s\n' "${INSTALLED[@]}"
echo
if [ "$DRY" = 1 ]; then
  echo "Dry run. Nothing written."
else
  echo "Copied. Re-run ./install.sh after editing a skill."
fi
