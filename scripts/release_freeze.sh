#!/usr/bin/env bash
# Keep main still under a release attempt, so the release pull request that was checked and built
# is the one that merges. A release attempt runs from its trusted checks starting on the release
# pull request's head until that pull request merges, its checks fail, or RELEASE_FREEZE_MINUTES
# (default 180) pass. During one, a merge group holding a commit that would change the release
# pull request (one Release Please lists in the changelog, or a breaking change) leaves the queue,
# and returns to it once the attempt ends: Release Please returns it when the release merges or
# its checks fail, and the scheduled Release Freeze workflow after a timeout. Commits Release
# Please leaves out of the changelog keep merging.
#
#   release_freeze.sh relevant BASE HEAD  print the commits in BASE..HEAD that change the release
#   release_freeze.sh attempt             succeed while a release attempt is under way; exit 1
#                                         when none is, and 2 when GitHub cannot tell
#   release_freeze.sh hold BASE HEAD      for a merge group: fail, and label its pull requests,
#                                         when it would change the release under an attempt
#   release_freeze.sh requeue             once no attempt is under way, put held pull requests
#                                         back in the merge queue
#
# A gate that cannot tell must not stop merges or releases: hold lets a merge group through and
# requeue keeps what it holds for its next run, each with a warning.
#
# Run from a checkout holding BASE and HEAD, with GH_TOKEN and GITHUB_REPOSITORY set. The
# delivery app is not granted commit statuses, so a caller running it with the app's token passes
# the workflow's own token as STATUSES_GH_TOKEN for that read. The repository variable
# RELEASE_FREEZE_MINUTES, when set, overrides the window. Which commits change the release is
# scripts/release_pr_current's rule, shared with the freshness check.
set -euo pipefail

readonly LABEL="release-freeze"
readonly RELEASE_LABEL="autorelease: pending"
readonly FREEZE_MINUTES="${RELEASE_FREEZE_MINUTES:-180}"

relevant() {
  python3 -m scripts.list_release_pr_changes --base "$1" --head "$2"
}

# Reads commit statuses with STATUSES_GH_TOKEN when it is set, else with gh's own credentials.
statuses_api() {
  if [[ -n "${STATUSES_GH_TOKEN:-}" ]]; then
    GH_TOKEN="${STATUSES_GH_TOKEN}" gh api "$@"
  else
    gh api "$@"
  fi
}

# Prints "<pull request> <minutes since its checks started>" while an attempt is under way.
attempt() {
  local release number head statuses state started elapsed
  release="$(gh pr list --repo "${GITHUB_REPOSITORY}" --state open --label "${RELEASE_LABEL}" \
    --json number,headRefOid --jq '.[0] // empty | "\(.number) \(.headRefOid)"')" || return 2
  [[ -n "${release}" ]] || return 1
  read -r number head <<< "${release}"
  # Newest first: the latest Verify is the attempt's state, the latest pending Verify its start.
  statuses="$(statuses_api "repos/${GITHUB_REPOSITORY}/commits/${head}/statuses?per_page=100")" \
    || return 2
  state="$(jq -r '[.[] | select(.context == "Verify")][0].state // ""' <<< "${statuses}")"
  started="$(jq -r '[.[] | select(.context == "Verify" and .state == "pending")][0].created_at // ""' \
    <<< "${statuses}")"
  [[ "${state}" == "pending" || "${state}" == "success" ]] && [[ -n "${started}" ]] || return 1
  elapsed=$(( ($(date -u +%s) - $(date -u -d "${started}" +%s)) / 60 ))
  (( elapsed < FREEZE_MINUTES )) || return 1
  echo "${number} ${elapsed}"
}

hold() {
  local base="$1" head="$2" current changes number status=0
  current="$(attempt)" || status=$?
  if (( status == 2 )); then
    echo "::warning::Could not tell whether a release attempt is under way; not holding"
  fi
  (( status == 0 )) || return 0
  # Empty for the release pull request's own group: anything queued with it lands after it.
  if ! changes="$(relevant "${base}" "${head}")"; then
    echo "::warning::Could not list the commits that change the release; not holding"
    return 0
  fi
  [[ -n "${changes}" ]] || return 0
  read -r number _ <<< "${current}"
  {
    echo "### Held for release pull request #${number}"
    echo
    echo "Its distributions are built and checked from main as it is now, so this merge group"
    echo "would make it rebuild. These commits change the release:"
    echo
    while read -r change; do echo "- ${change}"; done <<< "${changes}"
    echo
    echo "Its pull requests go back in the queue by themselves once the release merges or its"
    echo "checks fail. The hold lifts ${FREEZE_MINUTES} minutes after the release checks started."
  } >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
  git log --format=%s "${base}..${head}" | grep -Eo '\(#[0-9]+\)$' | tr -d '(#)' | sort -u \
    | while read -r pr; do
      gh api --method POST "repos/${GITHUB_REPOSITORY}/issues/${pr}/labels" \
        -f "labels[]=${LABEL}" > /dev/null \
        || echo "::warning::Could not label #${pr} ${LABEL}; it goes back in the queue by hand"
    done
  echo "::error::Held for release pull request #${number}; requeued once the release merges," \
    "its checks fail, or the hold times out"
  return 1
}

requeue() {
  local held number head draft status=0
  attempt > /dev/null || status=$?
  if (( status == 2 )); then
    echo "::warning::Could not tell whether a release attempt is under way; held pull requests wait"
  fi
  (( status == 1 )) || return 0
  if ! held="$(gh pr list --repo "${GITHUB_REPOSITORY}" --state open --label "${LABEL}" \
    --json number,headRefOid,isDraft --jq '.[] | "\(.number) \(.headRefOid) \(.isDraft)"')"; then
    echo "::warning::Could not list the pull requests held for the release"
    return 0
  fi
  # The label comes off only once a pull request is back in the queue, so a failure here leaves
  # it for the next run. A draft has no queue to go back to.
  while read -r number head draft; do
    [[ -n "${number}" ]] || continue
    if [[ "${draft}" == "false" ]] && ! gh pr merge "${number}" --repo "${GITHUB_REPOSITORY}" \
      --auto --squash --match-head-commit "${head}"; then
      echo "::warning::Could not put #${number} back in the merge queue; it stays held"
      continue
    fi
    gh pr edit "${number}" --repo "${GITHUB_REPOSITORY}" --remove-label "${LABEL}" > /dev/null \
      || echo "::warning::Could not remove ${LABEL} from #${number}"
    [[ "${draft}" == "true" ]] \
      || echo "Put #${number} back in the merge queue" >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
  done <<< "${held}"
}

case "${1:-}" in
  relevant) relevant "$2" "$3" ;;
  attempt) attempt ;;
  hold) hold "$2" "$3" ;;
  requeue) requeue ;;
  *)
    echo "usage: $0 relevant BASE HEAD | attempt | hold BASE HEAD | requeue" >&2
    exit 2
    ;;
esac
