#!/usr/bin/env bash
# Keeps main's Rust caches inside the repository's 10 GB cache budget; rust-cache.yml says why.
#
#   rust_cache_budget.sh PREFIX MAX_BYTES
#     Deletes main's caches whose key starts with PREFIX when the newest of them holds more than
#     MAX_BYTES, so the job builds from scratch instead of carrying its stale builds forward.
set -euo pipefail

prefix="$1"
ceiling="$2"

size="$(gh cache list --repo "${GITHUB_REPOSITORY}" --ref refs/heads/main --key "${prefix}" \
  --sort created_at --order desc --limit 1 --json sizeInBytes --jq '.[0].sizeInBytes // 0')"
if (( size <= ceiling )); then
  exit 0
fi
echo "::notice::The ${prefix} cache holds ${size} bytes, over its ${ceiling}; building it from scratch"
gh cache list --repo "${GITHUB_REPOSITORY}" --ref refs/heads/main --key "${prefix}" --limit 100 \
  --json id,key --jq '.[] | "\(.id) \(.key)"' | while read -r id key; do
  echo "Deleting ${key}"
  gh cache delete "${id}" --repo "${GITHUB_REPOSITORY}" || echo "::warning::Could not delete ${key}"
done
