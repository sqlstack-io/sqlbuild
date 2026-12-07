#!/usr/bin/env bash
# Keep main still under a release attempt, so the release pull request that was checked and built
# is the one that merges. A release attempt runs from its trusted checks starting on the release
# pull request's head until that pull request merges, its checks fail, or RELEASE_FREEZE_MINUTES
# (default 180) pass. During one, a merge group holding a commit that would change the release
# pull request (one Release Please lists in the changelog, or a breaking change) leaves the queue
# unless every pull request in it was queued before the release pull request opened; those were in
# line ahead of the release, which refreshes behind them. Once the release pull request is in the
# queue itself, its own merge group takes out the releasable pull requests still queued ahead of
# it, which would make it stale, and holds them the same way. A held group returns to the queue once
# the attempt ends: Release Please returns it when the release merges or
# its checks fail, and the scheduled Release Freeze workflow after a timeout. Commits Release
# Please leaves out of the changelog keep merging. A draft release pull request starts no attempt,
# so main keeps merging while a release is held back on purpose.
#
#   release_freeze.sh relevant BASE HEAD  print the commits in BASE..HEAD that change the release
#   release_freeze.sh attempt             succeed while a release attempt is under way; exit 1
#                                         when none is, and 2 when GitHub cannot tell
#   release_freeze.sh hold BASE HEAD      for a merge group: fail, label its pull requests, take
#                                         them out of the queue and cancel its other runs, when it
#                                         would change the release under an attempt and holds a
#                                         pull request queued after the release pull request opened;
#                                         for the release pull request's own group, hold the
#                                         releasable pull requests queued ahead of it
#   release_freeze.sh requeue             once no attempt is under way, put held pull requests
#                                         back in the merge queue
#   release_freeze.sh dequeue HEAD        for Release Please on main at HEAD: take the release pull
#                                         request out of the merge queue when HEAD changes it
#
# A gate that cannot tell whether an attempt is under way must not stop merges or releases: hold
# lets a merge group through and requeue keeps what it holds for its next run, each with a
# warning. Under an attempt, a group whose queue times can't be read is held, with a warning.
#
# An attempt whose checks are still pending is live only while a Release Please run created before
# they started (other than the caller's own, GITHUB_RUN_ID) is queued or running: a cancelled run
# leaves Verify pending, and a later run for another push is not running those checks.
# A head with no Verify yet is one Release Please just refreshed, whose checks job posts Verify
# next; it is live while any Release Please run is queued or running, the caller's own included.
# A run that fails before posting Verify leaves its held pull requests to the scheduled requeue.
#
# Run from a checkout holding BASE and HEAD, with GH_TOKEN and GITHUB_REPOSITORY set. The
# delivery app is not granted commit statuses or workflow runs, so a caller running it with the
# app's token passes the workflow's own token as WORKFLOW_GH_TOKEN for those calls. The repository
# variable RELEASE_FREEZE_MINUTES, when set, overrides the window. Which commits change the release
# is scripts/release_pr_current's rule, shared with the freshness check.
set -euo pipefail

readonly LABEL="release-freeze"
readonly RELEASE_LABEL="autorelease: pending"
readonly FREEZE_MINUTES="${RELEASE_FREEZE_MINUTES:-180}"

relevant() {
  python3 -m scripts.list_release_pr_changes --base "$1" --head "$2"
}

# Calls the commit statuses and workflow runs APIs with WORKFLOW_GH_TOKEN when it is set, else with
# gh's own credentials.
workflow_api() {
  if [[ -n "${WORKFLOW_GH_TOKEN:-}" ]]; then
    GH_TOKEN="${WORKFLOW_GH_TOKEN}" gh api "$@"
  else
    gh api "$@"
  fi
}

# Prints "<pull request> <minutes since its checks started> <when it opened>" while an attempt is
# under way. Release Please opens a pull request for each release, so when it opened stays put
# however often it refreshes.
attempt() {
  local release number head opened statuses state started working elapsed
  # A draft release pull request is on hold and won't merge, so it starts no attempt.
  release="$(gh pr list --repo "${GITHUB_REPOSITORY}" --state open --label "${RELEASE_LABEL}" \
    --json number,headRefOid,isDraft,createdAt \
    --jq 'map(select(.isDraft | not)) | .[0] // empty | "\(.number) \(.headRefOid) \(.createdAt)"')" \
    || return 2
  [[ -n "${release}" ]] || return 1
  read -r number head opened <<< "${release}"
  # Newest first: the latest Verify is the attempt's state, the latest pending Verify its start.
  statuses="$(workflow_api "repos/${GITHUB_REPOSITORY}/commits/${head}/statuses?per_page=100")" \
    || return 2
  state="$(jq -r '[.[] | select(.context == "Verify")][0].state // ""' <<< "${statuses}")"
  if [[ -z "${state}" ]]; then
    working="$(workflow_api "repos/${GITHUB_REPOSITORY}/actions/workflows/release-please.yml/runs?per_page=20" \
      --jq '[.workflow_runs[] | select(.status != "completed")] | length')" || return 2
    (( working > 0 )) || return 1
    echo "${number} 0 ${opened}"
    return 0
  fi
  started="$(jq -r '[.[] | select(.context == "Verify" and .state == "pending")][0].created_at // ""' \
    <<< "${statuses}")"
  [[ "${state}" == "pending" || "${state}" == "success" ]] && [[ -n "${started}" ]] || return 1
  if [[ "${state}" == "pending" ]]; then
    # Only a run created before the checks started can be the one running them. The created
    # filter keeps later runs, which every push to main starts, from paging it out.
    working="$(workflow_api "repos/${GITHUB_REPOSITORY}/actions/workflows/release-please.yml/runs?per_page=20&created=%3C%3D${started}" \
      --jq "[.workflow_runs[] | select(.status != \"completed\" and .id != ${GITHUB_RUN_ID:-0}
        and .created_at <= \"${started}\")] | length")" \
      || return 2
    (( working > 0 )) || return 1
  fi
  elapsed=$(( ($(date -u +%s) - $(date -u -d "${started}" +%s)) / 60 ))
  (( elapsed < FREEZE_MINUTES )) || return 1
  echo "${number} ${elapsed} ${opened}"
}

# The pull requests a merge group's commits in BASE..HEAD name, as "(#N)" subjects.
group_pull_requests() {
  git log --format=%s "$1..$2" | { grep -Eo '\(#[0-9]+\)$' || true; } | tr -d '(#)' | sort -u
}

# Prints the group's pull requests queued after OPENED; fails when one's queue time can't be read,
# or the group names no pull request to read it from.
queued_after() {
  local base="$1" head="$2" opened="$3" pr enqueued counted=0
  while read -r pr; do
    [[ -n "${pr}" ]] || continue
    # shellcheck disable=SC2016 # GraphQL variables, not shell ones
    enqueued="$(gh api graphql -F number="${pr}" -f owner="${GITHUB_REPOSITORY%/*}" \
      -f name="${GITHUB_REPOSITORY#*/}" -f query='query($owner: String!, $name: String!, $number: Int!) {
        repository(owner: $owner, name: $name) {
          pullRequest(number: $number) { mergeQueueEntry { enqueuedAt } } } }' \
      --jq '.data.repository.pullRequest.mergeQueueEntry.enqueuedAt // empty')" || return 1
    [[ -n "${enqueued}" ]] || return 1
    counted=$(( counted + 1 ))
    # Both are UTC timestamps in GitHub's one format, so they order as strings.
    [[ "${enqueued}" > "${opened}" ]] && echo "${pr}"
  done < <(group_pull_requests "${base}" "${head}")
  (( counted > 0 ))
}

hold() {
  local base="$1" head="$2" current changes number opened late own status=0
  current="$(attempt)" || status=$?
  if (( status == 2 )); then
    echo "::warning::Could not tell whether a release attempt is under way; not holding"
  fi
  (( status == 0 )) || return 0
  read -r number _ opened <<< "${current}"
  if group_pull_requests "${base}" "${head}" | grep -x "${number}" > /dev/null; then
    hold_ahead "${number}" "${base}" "${head}"
    return 0
  fi
  if ! changes="$(relevant "${base}" "${head}")"; then
    echo "::warning::Could not list the commits that change the release; not holding"
    return 0
  fi
  [[ -n "${changes}" ]] || return 0
  if ! late="$(queued_after "${base}" "${head}" "${opened}")"; then
    echo "::warning::Could not read when this group's pull requests were queued; holding it"
  elif [[ -z "${late}" ]]; then
    echo "Let the group through: its pull requests were queued before release pull request" \
      "#${number} opened, which refreshes behind them" >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
    return 0
  fi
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
  # The group also holds the pull requests queued ahead of its own, which their own groups let
  # through; only its own pull request, named by its head commit, leaves the queue.
  own="$(git log -1 --format=%s "${head}" | { grep -Eo '\(#[0-9]+\)$' || true; } | tr -d '(#)')"
  group_pull_requests "${base}" "${head}" \
    | while read -r pr; do
      if gh api --method POST "repos/${GITHUB_REPOSITORY}/issues/${pr}/labels" \
        -f "labels[]=${LABEL}" > /dev/null; then
        [[ "${pr}" != "${own}" ]] || leave_queue "${pr}"
      else
        echo "::warning::Could not label #${pr} ${LABEL}; it goes back in the queue by hand"
      fi
    done
  cancel_group_runs "${head}"
  echo "::error::Held for release pull request #${number}; requeued once the release merges," \
    "its checks fail, or the hold times out"
  return 1
}

# For the release pull request's own merge group: each releasable pull request still queued ahead of
# it would land first and make it stale, so the release could not merge until all of them had. Holds
# them as hold does a group, labelled for requeue and out of the queue, so the release merges first.
hold_ahead() {
  local number="$1" base="$2" head="$3" release changes pr
  release="$(git log --format='%H %s' "${base}..${head}" \
    | grep -E " .*\(#${number}\)$" | head -n 1 | cut -d' ' -f1)" || true
  if [[ -z "${release}" ]] || ! changes="$(relevant "${base}" "${release}^")"; then
    echo "::warning::Could not list the releasable commits queued ahead of release pull request" \
      "#${number}; they stay queued"
    return 0
  fi
  while read -r pr; do
    [[ -n "${pr}" ]] || continue
    if ! gh api --method POST "repos/${GITHUB_REPOSITORY}/issues/${pr}/labels" \
      -f "labels[]=${LABEL}" > /dev/null; then
      echo "::warning::Could not label #${pr} ${LABEL}; it stays queued ahead of the release"
      continue
    fi
    leave_queue "${pr}"
    echo "Held #${pr}, queued ahead of release pull request #${number}, until the release merges" \
      >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
  done < <({ grep -Eo '\(#[0-9]+\)$' <<< "${changes}" || true; } | tr -d '(#)' | sort -u)
}

# Takes pull request $1 out of the merge queue, rather than waiting for its failed check to: GitHub
# drops a failed entry only once every entry ahead of it has resolved, so until then it sits in
# front of the release. One no longer queued is left alone.
leave_queue() {
  local pr="$1" found id in_queue
  # shellcheck disable=SC2016 # GraphQL variables, not shell ones
  if ! found="$(gh api graphql -F number="${pr}" -f owner="${GITHUB_REPOSITORY%/*}" \
    -f name="${GITHUB_REPOSITORY#*/}" -f query='query($owner: String!, $name: String!, $number: Int!) {
      repository(owner: $owner, name: $name) { pullRequest(number: $number) { id isInMergeQueue } } }' \
    --jq '.data.repository.pullRequest | "\(.id) \(.isInMergeQueue)"')"; then
    echo "::warning::Could not read #${pr}; it leaves the queue when its check fails"
    return 0
  fi
  read -r id in_queue <<< "${found}"
  [[ "${in_queue}" == "true" ]] || return 0
  # shellcheck disable=SC2016 # GraphQL variables, not shell ones
  gh api graphql -f id="${id}" \
    -f query='mutation($id: ID!) { dequeuePullRequest(input: {id: $id}) { clientMutationId } }' \
    > /dev/null \
    || echo "::warning::Could not take #${pr} out of the merge queue; it leaves when its check fails"
}

# GitHub refuses to update the head of a pull request in the merge queue, so Release Please can't
# add new commits to a queued release pull request and the release never catches up. Takes it out
# first when main at HEAD holds a commit that changes it; the org Request Auto-Merge workflow and
# Release Please's merge job hand it back once its refreshed head passes the trusted checks.
# Compares HEAD with the main commit the release pull request was built from, not with the push's
# own range: Release Please cancels a superseded pending run, so a later run's range may miss the
# commits that change the release. When that commit can't be read, the release pull request
# leaves the queue, which costs only a requeue.
dequeue() {
  local head="$1" release id number queued release_head base changes still_queued
  # shellcheck disable=SC2016 # GraphQL variables, not shell ones
  release="$(gh api graphql -f owner="${GITHUB_REPOSITORY%%/*}" \
    -f name="${GITHUB_REPOSITORY#*/}" -f query='
      query($owner: String!, $name: String!) {
        repository(owner: $owner, name: $name) {
          pullRequests(states: OPEN, labels: ["autorelease: pending"], first: 1) {
            nodes { id number isInMergeQueue headRefOid }
          }
        }
      }' --jq '.data.repository.pullRequests.nodes[0] // empty
        | "\(.id) \(.number) \(.isInMergeQueue) \(.headRefOid)"')"
  read -r id number queued release_head <<< "${release:-- - false -}"
  [[ "${queued}" == "true" ]] || return 0
  if base="$(built_from "${release_head}" "${head}")" \
    && changes="$(relevant "${base}" "${head}")" && [[ -z "${changes}" ]]; then
    echo "Left release pull request #${number} in the merge queue: it holds every commit that" \
      "changes the release" >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
    return 0
  fi
  # The queue may drop or merge it between the query and the mutation; that is fine.
  # shellcheck disable=SC2016 # GraphQL variables, not shell ones
  if ! gh api graphql -f id="${id}" -f query='
    mutation($id: ID!) { dequeuePullRequest(input: {id: $id}) { clientMutationId } }' \
    > /dev/null; then
    # shellcheck disable=SC2016 # GraphQL variables, not shell ones
    still_queued="$(gh api graphql -f id="${id}" -f query='
      query($id: ID!) { node(id: $id) { ... on PullRequest { isInMergeQueue } } }' \
      --jq '.data.node.isInMergeQueue')"
    if [[ "${still_queued}" != "false" ]]; then
      echo "::error::Could not take release pull request #${number} out of the merge queue"
      return 1
    fi
    return 0
  fi
  echo "Took release pull request #${number} out of the merge queue before refreshing it" \
    >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
}

# Prints the main commit the release pull request's branch, RELEASE_HEAD, was built on.
built_from() {
  local release_head="$1" head="$2"
  git cat-file -e "${release_head}^{commit}" 2> /dev/null \
    || git fetch -q --filter=blob:none origin "${release_head}" || return 1
  git merge-base "${release_head}" "${head}"
}

# Cancels the held merge group's other runs, which verify a group about to leave the queue, to
# free their runners. Only runs for the group's own commit started by the merge queue, never
# main's or a pull request's; a failure leaves them running.
cancel_group_runs() {
  local head="$1" runs run
  if ! runs="$(workflow_api "repos/${GITHUB_REPOSITORY}/actions/runs?event=merge_group&head_sha=${head}&per_page=100" \
    --jq ".workflow_runs[] | select(.event == \"merge_group\" and .head_sha == \"${head}\"
      and .status != \"completed\" and .id != ${GITHUB_RUN_ID:-0}) | .id")"; then
    echo "::warning::Could not list the held merge group's runs; they run to the end"
    return 0
  fi
  while read -r run; do
    [[ -n "${run}" ]] || continue
    workflow_api --method POST "repos/${GITHUB_REPOSITORY}/actions/runs/${run}/cancel" > /dev/null \
      || echo "::warning::Could not cancel run ${run} of the held merge group"
  done <<< "${runs}"
}

# Whether pull request $1 is in the merge queue: true, false, or nothing when GitHub cannot tell.
queued() {
  # shellcheck disable=SC2016 # GraphQL variables, not shell ones
  gh api graphql -F number="$1" -f owner="${GITHUB_REPOSITORY%/*}" -f name="${GITHUB_REPOSITORY#*/}" \
    -f query='query($owner: String!, $name: String!, $number: Int!) {
      repository(owner: $owner, name: $name) { pullRequest(number: $number) { isInMergeQueue } } }' \
    --jq '.data.repository.pullRequest.isInMergeQueue' || true
}

requeue() {
  local held number head draft in_queue polls status=0
  attempt > /dev/null || status=$?
  if (( status == 2 )); then
    echo "::warning::Could not tell whether a release attempt is under way; held pull requests wait"
  fi
  (( status == 1 )) || return 0
  # The issues list, not search: a label added seconds ago is not in the search index yet.
  if ! held="$(gh api "repos/${GITHUB_REPOSITORY}/issues?labels=${LABEL}&state=open&per_page=100" \
    --jq '.[] | select(.pull_request) | .number')"; then
    echo "::warning::Could not list the pull requests held for the release"
    return 0
  fi
  # The label comes off only once a pull request is back in the queue, so a failure here leaves
  # it for the next run. A draft has no queue to go back to.
  while read -r number; do
    [[ -n "${number}" ]] || continue
    if ! read -r head draft < <(gh api "repos/${GITHUB_REPOSITORY}/pulls/${number}" \
      --jq '"\(.head.sha) \(.draft)"'); then
      echo "::warning::Could not read #${number}; it stays held"
      continue
    fi
    if [[ "${draft}" == "false" ]]; then
      # A group held moments ago is still in the queue until its failed check removes it, which
      # also turns its auto-merge off; re-queue it only once it is out.
      in_queue="$(queued "${number}")"
      polls=0
      while [[ "${in_queue}" == "true" ]] && (( polls < 18 )); do
        sleep 10
        in_queue="$(queued "${number}")"
        polls=$(( polls + 1 ))
      done
      if [[ "${in_queue}" != "false" ]]; then
        echo "::warning::#${number} is still in the merge queue, or GitHub cannot tell; it stays held"
        continue
      fi
      if ! gh pr merge "${number}" --repo "${GITHUB_REPOSITORY}" \
        --auto --squash --match-head-commit "${head}"; then
        echo "::warning::Could not put #${number} back in the merge queue; it stays held"
        continue
      fi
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
  dequeue) dequeue "$2" ;;
  *)
    echo "usage: $0 relevant BASE HEAD | attempt | hold BASE HEAD | requeue | dequeue HEAD" >&2
    exit 2
    ;;
esac
