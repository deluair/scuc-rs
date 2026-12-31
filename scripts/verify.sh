#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target"
export UV_CACHE_DIR="${UV_CACHE_DIR:-$PWD/target/uv}"
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
shopt -s nullglob dotglob
files=(.github/workflows/*.{yml,yaml})
(( ${#files[@]} == 0 )) || { echo "hosted workflow found" >&2; exit 1; }
cargo fmt --all --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release --bins
clang -std=c11 -Wall -Wextra -Werror -O3 -ffp-contract=off benchmarks/reference.c -o target/reference
uv run --no-project --with scipy python benchmarks/check.py
