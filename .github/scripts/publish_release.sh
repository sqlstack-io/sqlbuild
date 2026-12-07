#!/usr/bin/env bash
# Starts publish.yml for the newest release when nothing has published it yet.
#
# Release Please makes the GitHub release and its tag before it reports `release_created`, so a
# GitHub API error in between would skip publishing, and a re-run, finding the release already
# made, would skip it again. This checks the outcome instead. When the release for the version in
# .release-please-manifest.json exists, PyPI does not have that version, and no Publish run for its
# tag has started, it starts one. The release workflow runs it on every run on main, even after a
# failed step, so the next push or a re-run publishes a release an error left behind.
#
#   PYPI_PACKAGE=sqlbuild .github/scripts/publish_release.sh [--dry-run]
#
# Needs GH_TOKEN (contents: read, actions: write) and GITHUB_REPOSITORY; reads the manifest at
# GITHUB_SHA, or main when it is unset. --dry-run says what it would do and starts nothing.
set -euo pipefail

dry_run=false
if [[ "${1:-}" == "--dry-run" ]]; then
  dry_run=true
fi
: "${PYPI_PACKAGE:?Set PYPI_PACKAGE to the package publish.yml uploads.}"
: "${GITHUB_REPOSITORY:?Set GITHUB_REPOSITORY, such as sqlstack-io/sqlbuild.}"
ref="${GITHUB_SHA:-main}"

version="$(gh api "repos/${GITHUB_REPOSITORY}/contents/.release-please-manifest.json?ref=${ref}" \
  --jq .content | base64 -d | jq -r '.["."]')"
if [[ ! "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "The manifest at ${ref} names no release version ('${version}')." >&2
  exit 1
fi
tag="v${version}"

release_error="$(mktemp)"
if ! published_at="$(gh release view "${tag}" --repo "${GITHUB_REPOSITORY}" \
  --json publishedAt --jq .publishedAt 2> "${release_error}")"; then
  if grep --quiet "release not found" "${release_error}"; then
    echo "No release ${tag} yet; nothing to publish."
    exit 0
  fi
  cat "${release_error}" >&2
  echo "Could not look up release ${tag}." >&2
  exit 1
fi

pypi="$(curl --silent --output /dev/null --write-out '%{http_code}' --retry 3 \
  "https://pypi.org/pypi/${PYPI_PACKAGE}/${version}/json")"
case "${pypi}" in
  200)
    echo "${PYPI_PACKAGE} ${version} is on PyPI; nothing to publish."
    exit 0
    ;;
  404) ;;
  *)
    echo "PyPI answered ${pypi} for ${PYPI_PACKAGE} ${version}; cannot tell whether ${tag} is published." >&2
    exit 1
    ;;
esac

# A dispatched "Publish <tag>" run (publish.yml's run-name) that started once the release was out
# is this release's. A run that failed stays visible there and is re-run by hand, rather than
# started again on every push.
publish_runs() {
  gh run list --repo "${GITHUB_REPOSITORY}" --workflow publish.yml \
    --event workflow_dispatch --limit 100 --json createdAt,displayTitle \
    --jq "[.[] | select(.displayTitle == \"Publish ${tag}\" and .createdAt >= \"${published_at}\")] | length"
}
runs="$(publish_runs)"
if (( runs > 0 )); then
  echo "A Publish run for ${tag} has already started; ${PYPI_PACKAGE} ${version} is not on PyPI yet."
  exit 0
fi

if [[ "${dry_run}" == true ]]; then
  echo "Would start publish.yml for ${tag}: the release exists, PyPI has no ${PYPI_PACKAGE} ${version}, and no Publish run has started."
  exit 0
fi
gh workflow run publish.yml --repo "${GITHUB_REPOSITORY}" --ref main -f "tag=${tag}"
# Release Please runs one at a time (its workflow's concurrency group), but a dispatched run takes
# a few seconds to be listed. Waiting for it here means the next run sees it and starts no second.
for _ in $(seq 1 24); do
  runs="$(publish_runs)"
  if (( runs > 0 )); then
    echo "Started publish.yml for ${tag}."
    exit 0
  fi
  sleep 5
done
echo "Started publish.yml for ${tag}, but its run is not listed after 2 minutes." >&2
exit 1
