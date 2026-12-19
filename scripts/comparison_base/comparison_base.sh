#!/usr/bin/env bash
# Print the commit a pull request, merge group or dispatched run is compared against.
#
# usage: comparison_base.sh pull_request PR_HEAD_SHA
#        comparison_base.sh merge_group MERGE_GROUP_BASE_SHA
#        comparison_base.sh workflow_dispatch MAIN_REF
#
# A pull request run checks out GitHub's test merge of the pull request into main as it is now,
# whose first parent is that main. The event's pull_request.base.sha is where the branch last
# synced, so measuring against it would charge everything main gained since to the pull request.
# A merge group's base_sha is already the main its queued pull requests are tested on. A
# dispatched run checks out the branch head without merging main, so it is compared with where the
# branch left main; main as it is now would charge the branch with undoing everything main gained.

set -euo pipefail

usage() {
  echo "usage: $0 pull_request PR_HEAD_SHA | merge_group MERGE_GROUP_BASE_SHA" \
    "| workflow_dispatch MAIN_REF" >&2
  exit 2
}

[[ $# -eq 2 && -n "$2" ]] || usage

case "$1" in
  pull_request)
    merged="$(git rev-parse --verify --quiet 'HEAD^2^{commit}' || true)"
    head="$(git rev-parse --verify --quiet "$2^{commit}" || true)"
    if [[ -z "${merged}" || "${merged}" != "${head}" ]]; then
      echo "error: HEAD is not the test merge of pull request head $2" >&2
      exit 1
    fi
    git rev-parse --verify 'HEAD^1^{commit}'
    ;;
  merge_group)
    git rev-parse --verify "$2^{commit}"
    ;;
  workflow_dispatch)
    git merge-base HEAD "$2"
    ;;
  *)
    usage
    ;;
esac
