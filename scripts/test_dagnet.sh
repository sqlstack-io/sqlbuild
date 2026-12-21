#!/usr/bin/env bash
# Cargo can only run a dependency's tests from its own workspace, with its dev dependencies.
set -euo pipefail
manifest=$(cargo metadata --locked --format-version 1 | jq -ber \
  '.packages[] | select(.name == "dagnet-core") | .manifest_path')
cargo test --locked --manifest-path "$manifest" "$@"
