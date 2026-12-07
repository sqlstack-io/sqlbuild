#!/usr/bin/env bash
# Whether wheels built from one commit may be published for another commit: true when their trees
# are the same, or differ only in paths that no wheel is built from. Prints each path that differs.
# Exits 0 when the wheels may be reused, 1 when they must be built again, 2 on a usage error.
#
# Usage: scripts/prebuilt_wheels/check_prebuilt_wheels.sh <built-commit> <release-commit>
#
# Both commits must be in the repository. Source distributions hold every path, so they are always
# built from the release commit when the trees differ.
set -euo pipefail

# Paths no wheel is built from, each listed on its own so anything new rebuilds. Before adding
# one, show that no wheel build reads it: no compiled source (check the dep-info files of a native
# build), no build script, include_str!, include_bytes! or #[path] outside #[cfg(test)], no
# maturin include, and nothing the UI build imports or scans. ui/e2e is not here because Tailwind
# scans it for class names, nor website/src/assets or website/public/favicon.png, which the UI
# imports, nor tests/integration, whose wheel smoke-test helpers the wheel build job runs before
# it uploads the wheels. Never add release-distributions.yml, build-distributions.yml, publish.yml,
# release-please.yml, .github/actions, .github/scripts/publish_release.sh, a dependency cache
# workflow, or a script any of them runs.
NOT_IN_WHEELS=(
  '^crates/[^/]+/tests/'
  '^tests/unit/'
  '^benchmarks/'
  '^website/src/content/'
  '^website/public/[^/]+\.(html|css)$'
  '^\.github/demos/'
  '^\.github/workflows/(benchmark-dbt|compiler-differential|pin-bump|pull-request-metadata|release-freeze|release-gate-recheck|release-performance|scope-performance|verify|version-guard|website)\.yml$'
  '^\.github/scripts/pin_bump\.py$'
)

if (( $# != 2 )); then
  echo "Usage: $0 <built-commit> <release-commit>" >&2
  exit 2
fi

# Without renames, a file moved into an allowed path lists its old path too.
changed="$(git diff --no-renames --name-only "$1" "$2")"
if [[ -z "${changed}" ]]; then
  echo "The trees are the same."
  exit 0
fi

pattern="$(IFS='|'; echo "${NOT_IN_WHEELS[*]}")"
# grep exits 1 when every path is allowed; a bad pattern (exit 2) stops the script.
rebuild="$(grep -Ev "${pattern}" <<< "${changed}")" || (( $? == 1 ))
echo "Paths that differ:"
sed 's/^/  /' <<< "${changed}"
if [[ -n "${rebuild}" ]]; then
  echo "These can change the wheels, so they must be built again:"
  sed 's/^/  /' <<< "${rebuild}"
  exit 1
fi
echo "No wheel is built from any of them."
