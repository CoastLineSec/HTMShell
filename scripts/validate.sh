#!/usr/bin/env bash
set -euo pipefail

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd -- "$root"
mode="${1:-all}"
case "$mode" in
  cpu|gpu|all) ;;
  *) echo "usage: scripts/validate.sh [cpu|gpu|all]" >&2; exit 2 ;;
esac
if (( $# > 1 )); then
  echo "usage: scripts/validate.sh [cpu|gpu|all]" >&2
  exit 2
fi

pinned="$(awk -F '"' '/^channel = / { print $2; exit }' rust-toolchain.toml)"
actual="$(rustc --version | awk '{ print $2 }')"
if [[ -z "$pinned" || "$actual" != "$pinned" ]]; then
  echo "validation requires Rust ${pinned:-unknown}; found $actual" >&2
  echo "select the pinned compiler before running this gate" >&2
  exit 1
fi
rustc --version
cargo --version
cargo fmt --all -- --check

validate() {
  local profile="$1"
  local -a features=()
  if [[ "$profile" == gpu ]]; then
    features=(--features gpu-renderer)
  fi
  echo "validating $profile (locked, offline)"
  cargo check --workspace --all-targets --locked --offline "${features[@]}"
  cargo test --workspace --all-targets --locked --offline "${features[@]}"
  cargo clippy --workspace --all-targets --locked --offline "${features[@]}" -- -D warnings
  cargo build --workspace --release --locked --offline "${features[@]}"
}

if [[ "$mode" == cpu || "$mode" == all ]]; then validate cpu; fi
if [[ "$mode" == gpu || "$mode" == all ]]; then validate gpu; fi
git diff --check
