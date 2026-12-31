#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target"
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1
export RUSTFLAGS="-C target-cpu=native"
shopt -s nullglob dotglob
files=(.github/workflows/*.{yml,yaml})
(( ${#files[@]} == 0 )) || { echo "hosted workflow found" >&2; exit 1; }
if git ls-files | grep -E '(^|/)(\.status|\.prompt\.txt|\.runner\.sh|\.events\.jsonl|\.last\.md|.*\.(log|DONE|dta)|target/.*|__pycache__/.*|\.github/workflows/.*\.ya?ml)$'; then
    echo "tracked runner files or hosted workflow" >&2
    exit 1
fi
if ! command -v cmake >/dev/null; then
    if [[ ! -x target/tools/bin/cmake ]]; then
        uv venv target/tools
        uv pip install --python target/tools/bin/python cmake
    fi
    export PATH="$PWD/target/tools/bin:$PATH"
fi
python="${PYTHON:-/tmp/sota-venv/bin/python}"
[[ -x "$python" ]] || python=python3
cargo fmt --all --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release --bins
clang -std=c11 -Wall -Wextra -Werror -O3 -mcpu=native -ffp-contract=off -pthread benchmarks/reference.c -o target/reference
"$python" benchmarks/check.py
"$python" benchmarks/report.py "$@"
