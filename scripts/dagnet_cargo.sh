#!/usr/bin/env bash
# Run the pinned DagNet workspace's tests and fixture host in SQLBuild's target directory.
set -euo pipefail
command=$1
shift
metadata=$(cargo metadata --locked --format-version 1 | jq -ber \
  '.target_directory, (.packages[] | select(.name == "dagnet-core") | .manifest_path)')
export CARGO_TARGET_DIR="${metadata%%$'\n'*}"
cargo "$command" --locked --manifest-path "${metadata#*$'\n'}" "$@"
