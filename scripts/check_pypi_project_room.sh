#!/usr/bin/env bash
# Fails before anything uploads when the given distributions would take their PyPI project past
# its total size limit. PyPI rejects the first file over the limit after the files before it are
# already public, which leaves a release with only some of its distributions. Files PyPI already
# has, from an earlier attempt at the same release, take no more room. Warns while fewer than five
# more releases of this size fit. Each project's limit is PYPI_SIZE_LIMIT_GIB_<PROJECT>, such as
# PYPI_SIZE_LIMIT_GIB_SQLBUILD_CLI, in GiB as PyPI counts it; PyPI's default is 10.
set -euo pipefail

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
  limit_variable="PYPI_SIZE_LIMIT_GIB_${project^^}"
  limit_variable="${limit_variable//-/_}"
  limit=$(( ${!limit_variable:-10} * 1024 * 1024 * 1024 ))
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
