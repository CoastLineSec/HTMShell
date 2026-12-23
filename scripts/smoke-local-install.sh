#!/usr/bin/env bash
set -euo pipefail

if (( $# != 1 )) || [[ ! -f "$1" || ! -x "$1" ]]; then
  echo "usage: scripts/smoke-local-install.sh <path-to-htmshell-live>" >&2
  exit 2
fi

unset CDPATH
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
work="$(mktemp -d -- "${TMPDIR:-/tmp}/htmshell-install.XXXXXXXX")"
work="$(realpath -- "$work")"
trap 'rm -rf -- "$work"' EXIT

previous="$work/release 1"
candidate="$work/release 2"
tutorial="$work/first shell"
install -Dm755 -- "$1" "$previous/bin/htmshell-live"
cp -R -- "$root/examples/package-graph" "$previous/shell"

# Use the actual walkthrough, not the larger static-panel example.
snippet() {
  awk -v heading="## $1" '
    $0 == heading { section = 1; next }
    /^## / { section = 0 }
    section && /^```/ { if (inside) exit; inside = 1; next }
    inside { print }
  ' "$root/docs/guide/first-shell.md" > "$tutorial/$2"
  if [[ ! -s "$tutorial/$2" ]]; then
    echo "missing first-shell snippet: $1" >&2
    exit 1
  fi
}
mkdir -p -- "$work/empty" "$work/home" "$tutorial/assets"
snippet Manifest shell.json
snippet "Panel HTML" panel.html
snippet "Overlay HTML" overlay.html
snippet CSS style.css
cp -- "$root/examples/static-panel/assets/htmshell-icon.png" "$tutorial/assets/"

# The installed process gets neither a workspace cwd nor desktop connections.
cd -- "$work/empty"
validate() {
  env -i HOME="$work/home" XDG_RUNTIME_DIR=/dev/null PIPEWIRE_RUNTIME_DIR=/dev/null \
    DBUS_SESSION_BUS_ADDRESS=unix:path=/dev/null DBUS_SYSTEM_BUS_ADDRESS=unix:path=/dev/null \
    "$1/bin/htmshell-live" manifest "$2/shell.json" --validate-live
}

check() {
  local report expected
  report="$(validate "$1" "$2")"
  for expected in manifest_result=valid manifest_validation=live surface_templates=2 \
      "package_id=$3" "package_count=$4"; do
    if ! grep -Fxq -- "$expected" <<< "$report"; then
      echo "missing $expected in report: $report" >&2
      exit 1
    fi
  done
  echo "validated $3 (package_count=$4)"
}

graph=dev.coastlinesec.htmshell.package-graph
check "$previous" "$tutorial" local.static-panel-demo 1
check "$previous" "$previous/shell" "$graph" 3

# Simulate an incomplete update without touching the known-good copy.
cp -R -- "$previous" "$candidate"
mv -- "$candidate/shell/packages/controls/shared/shell.json" "$work/omitted.json"
if error="$(validate "$candidate" "$candidate/shell" 2>&1)"; then
  echo "incomplete package unexpectedly accepted" >&2
  exit 1
fi
if [[ "$error" != *DependencyMissing* || "$error" != *shared/shell.json* ]]; then
  echo "unexpected rejection: $error" >&2
  exit 1
fi
echo "rejected update with missing shared library manifest"
check "$previous" "$previous/shell" "$graph" 3
echo "local install and rollback passed"
