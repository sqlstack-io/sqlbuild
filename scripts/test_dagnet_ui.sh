#!/usr/bin/env bash
# Run from ui/ with the pinned fixture host already built.
set -euo pipefail
export DAGNET_FIXTURE_HOST="$(cargo metadata --locked --no-deps --format-version 1 | jq -r .target_directory)/debug/fixture-host"
# The shared UI test reads the project beside the fixture host's source.
manifest=$(bash ../scripts/dagnet_cargo.sh metadata --no-deps --format-version 1 | jq -er '.packages[] | select(.name == "dagnet-smoke") | .manifest_path')
ln -s "$(dirname "$manifest")" ../crates/dagnet-smoke
trap 'unlink ../crates/dagnet-smoke' EXIT
test -f node_modules/@sqlstack/dagnet-ui/smoke.test.ts
npx vitest run --config vitest.dagnet.config.ts
npm --prefix ../clients/typescript ci --ignore-scripts
npm --prefix ../clients/typescript run generate -- --dagnet --check
