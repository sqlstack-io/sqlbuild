#!/usr/bin/env bash
# Fails before anything uploads when the given distributions would take their PyPI project past
# its total size limit. PyPI rejects the first file over the limit after the files before it are
# already public, which leaves a release with only some of its distributions. Files PyPI already
# has, from an earlier attempt at the same release, take no more room. Warns while fewer than five
# more releases of this size fit. The limit is PYPI_PROJECT_SIZE_LIMIT_GB, in 10^9 bytes.
set -euo pipefail

limit=$(( ${PYPI_PROJECT_SIZE_LIMIT_GB:?} * 1000 * 1000 * 1000 ))
pypi="${PYPI_URL:-https://pypi.org}"

if (( $# == 0 )); then
  echo "No distributions to check" >&2
  exit 1
fi

declare -A files_of
for file in "$@"; do
  name="$(basename "${file}")"
  project="${name%%-*}"
  files_of["${project//_/-}"]+="${file}"$'\n'
done

status=0
for project in "${!files_of[@]}"; do
  metadata="$(mktemp)"
  code="$(curl -sS --retry 3 -o "${metadata}" -w '%{http_code}' "${pypi}/pypi/${project}/json")"
  case "${code}" in
    200) ;;
    404) echo '{"releases": {}}' > "${metadata}" ;;
    *)
      echo "::error::Could not read ${project}'s size from PyPI (HTTP ${code})"
      exit 1
      ;;
  esac
  used="$(jq '[.releases[][].size] | add // 0' "${metadata}")"
  published="$(jq -r '.releases[][].filename' "${metadata}")"
  adding=0
  while IFS= read -r file; do
    [[ -n "${file}" ]] || continue
    grep -qxF "$(basename "${file}")" <<< "${published}" && continue
    adding=$(( adding + $(wc -c < "${file}" | tr -d ' ') ))
  done <<< "${files_of[${project}]}"
  after=$(( used + adding ))
  echo "${project}: ${used} bytes on PyPI, ${adding} to upload, limit ${limit}"
  if (( after > limit )); then
    echo "::error::${project} would reach ${after} bytes, over its ${limit}-byte PyPI limit; nothing was uploaded. Delete old releases on PyPI or have the limit raised, then re-run Publish"
    status=1
  elif (( adding > 0 && limit - after < 5 * adding )); then
    echo "::warning::Only $(( (limit - after) / adding )) more ${project} releases of this size fit in its PyPI limit; delete old releases or have the limit raised"
  fi
  rm -f "${metadata}"
done
exit "${status}"
