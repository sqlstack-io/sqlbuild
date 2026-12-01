#!/usr/bin/env bash
# Fails unless PyPI lists every given distribution under the given version, naming each missing
# file, so a release left part uploaded fails loudly. PyPI's JSON API can lag an upload by a few
# seconds, so it is read again for up to about two minutes before a file counts as missing.
set -euo pipefail

version="$1"
shift
pypi="${PYPI_URL:-https://pypi.org}"
attempts="${PYPI_LIST_ATTEMPTS:-12}"

declare -A files_of
for file in "$@"; do
  name="$(basename "${file}")"
  project="${name%%-*}"
  files_of["${project//_/-}"]+="${name}"$'\n'
done

missing=""
for project in "${!files_of[@]}"; do
  for (( attempt = 1; attempt <= attempts; attempt++ )); do
    listed="$(curl -sS --retry 3 "${pypi}/pypi/${project}/${version}/json" \
      | jq -r '.urls[]?.filename' 2>/dev/null)" || listed=""
    absent=""
    while IFS= read -r name; do
      [[ -n "${name}" ]] || continue
      grep -qxF "${name}" <<< "${listed}" || absent+="${name}"$'\n'
    done <<< "${files_of[${project}]}"
    [[ -n "${absent}" ]] || break
    (( attempt == attempts )) || sleep 10
  done
  missing+="${absent}"
done

if [[ -n "${missing}" ]]; then
  while IFS= read -r name; do
    [[ -n "${name}" ]] && echo "::error::PyPI does not list ${name} for ${version}"
  done <<< "${missing}"
  exit 1
fi
echo "PyPI lists all $# distributions for ${version}"
