#!/usr/bin/env bash
#
# Runs the seeded plain-GraphQL random differential oracle comparing morandi against graphql-js
# v17.2.0. Installs the pinned package-lock.json when needed, builds the oracle binary, and runs
# the requested number of seeded programs (default: 10,000).
#
# Usage:
#   oracles/random-graphql/run.sh [--count 10000] [--start-seed 0] [--seed <N>] [--shrink]

set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)

cd "$here"
if [ ! -f node_modules/.package-lock.json ] || [ package-lock.json -nt node_modules/.package-lock.json ]; then
  npm ci --ignore-scripts
fi

"${CARGO:-cargo}" build --release --manifest-path "$here/Cargo.toml"
target=$(cargo metadata --manifest-path "$here/Cargo.toml" --no-deps --format-version 1 |
  node -p 'JSON.parse(require("node:fs").readFileSync(0)).target_directory')
bin=$target/release/morandi-random-oracle
if [ ! -x "$bin" ]; then
  echo "error: build left no binary at $bin" >&2
  exit 1
fi

exec "$bin" --oracle-dir "$here" "$@"
