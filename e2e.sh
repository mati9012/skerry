#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --workspace --features skerry/e2e --target-dir target/e2e
target/e2e/release/skerry
