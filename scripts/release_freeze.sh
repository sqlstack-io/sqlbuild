#!/usr/bin/env bash
# Keep main still under a release attempt, so the release pull request that was checked and built
# is the one that merges. A release attempt runs from its trusted checks starting on the release
# pull request's head until that pull request merges, its checks fail, or RELEASE_FREEZE_MINUTES
# (default 180) pass. During one, a merge group holding a commit that would change the release
# pull request (one Release Please lists in the changelog, or a breaking change) leaves the queue,
# however early its pull requests were queued: each one that merged would make the release refresh
# and rebuild every distribution. Once the release pull request is in the queue itself, its own
# merge group takes out the releasable pull requests still queued ahead of it, which would make it
# stale, and holds them the same way. A held group returns to the queue once
# the attempt ends: Release Please returns it when the release merges or
# its checks fail, and the scheduled Release Freeze workflow after a timeout. Commits Release
# Please leaves out of the changelog keep merging, unless one changes a path a wheel is built from:
# merged under the release, it would leave the tag unlike the commit the distributions were built
# from, so Publish would build them again. A draft release pull request starts no attempt,
# so main keeps merging while a release is held back on purpose.
#
# The release checks wait for merges already in flight: while the merge queue holds pull requests
# queued before the release pull request opened, the checks post a pending Verify that says they
# are waiting and build nothing. That Verify is no attempt, so those groups merge, and each merge
# refreshes the release and checks again. They also wait while another Release Please run is
# queued, since it checks main as it will be then. The checks build once neither is left, or once
# the release pull request has been open RELEASE_WAIT_MINUTES (default 90). Only groups queued
# before the release opened merge while Verify still waits, past the cap too until a run builds:
# hold holds groups queued after the release opened, so new arrivals can't hold a release back,
# and starts Release Freeze to restart checks left waiting with nothing to wait for, so a capped
# release builds as soon as any group reaches hold. A waiting Verify is only ever pending, so it
# never lets the release merge, and requeue returns nothing during it.
#
#   release_freeze.sh relevant BASE HEAD  print the commits in BASE..HEAD that change the release
#   release_freeze.sh attempt             succeed while a release attempt is under way; exit 1
#                                         when none is, 2 when GitHub cannot tell, and 3 while
#                                         the release checks wait for queued merges
#   release_freeze.sh hold BASE HEAD TARGET
#                                         for a merge group: fail, label its pull requests, take
#                                         them out of the queue and cancel its other runs, when it
#                                         would change the release under an attempt; for the release
#                                         pull request's own group, hold the releasable pull
#                                         requests queued ahead of it and not yet on TARGET, the
#                                         target branch's tip
#   release_freeze.sh requeue             once no attempt is under way, put held pull requests
#                                         back in the merge queue
#   release_freeze.sh dequeue HEAD        for Release Please on main at HEAD: take the release pull
#                                         request out of the merge queue when HEAD changes it
#   release_freeze.sh wait                for the release checks: print the queued pull requests
#                                         they wait for and succeed; exit 1 when they build now
#   release_freeze.sh restart             once a waiting release has nothing left to wait for and
#                                         no push to main follows, as when the last group it waited
#                                         for fails, start Release Please to check it again
#
# A gate that cannot tell whether an attempt is under way must not stop merges or releases: hold
# lets a merge group through and requeue keeps what it holds for its next run, each with a
# warning.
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
readonly WAIT_MINUTES="${RELEASE_WAIT_MINUTES:-90}"
# How a waiting Verify's description starts; release-please.yml posts it.
readonly WAITING="Waiting for queued merges"
PREBUILT_WHEELS="$(dirname "${BASH_SOURCE[0]}")/prebuilt_wheels/check_prebuilt_wheels.sh"
readonly PREBUILT_WHEELS

relevant() {
  python3 -m scripts.list_release_pr_changes --base "$1" --head "$2"
}

# Prints each commit in $1..$2 that changes the release, then each other one whose own diff changes
# a path a wheel is built from. Release Please leaves those out of the changelog, so they don't
# refresh the release, but one that merges under it leaves the tag's tree unlike the commit its
# distributions were built from, and Publish builds every wheel again.
holding() {
  local changes commit
  changes="$(relevant "$1" "$2")" || return 1
  [[ -z "${changes}" ]] || echo "${changes}"
  while read -r commit; do
    [[ -n "${commit}" ]] || continue
    grep -q "^${commit:0:10} " <<< "${changes}" && continue
    if ! bash "${PREBUILT_WHEELS}" "${commit}^" "${commit}" > /dev/null; then
      git log -1 --format="${commit:0:10} %s" "${commit}"
    fi
  done < <(git rev-list --reverse --no-merges "$1..$2")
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

# Prints "<number> <head> <opened at>" for the open release pull request, or nothing without one.
# A draft release pull request is on hold and won't merge, so it is none here.
open_release() {
  gh pr list --repo "${GITHUB_REPOSITORY}" --state open --label "${RELEASE_LABEL}" \
    --json number,headRefOid,isDraft,createdAt \
    --jq 'map(select(.isDraft | not)) | .[0] // empty | "\(.number) \(.headRefOid) \(.createdAt)"'
}

# For release pull request $1, opened at $2: prints the pull requests in the merge queue that were
# queued before it opened, whose merges its checks wait for, and succeeds. Exits 1, saying why on
# stderr, when the checks build now: nothing is left to wait for, or the release has been open
# WAIT_MINUTES. Exits 2 when the queue can't be read.
queue_wait() {
  local number="$1" opened="$2" entries
  if capped "${opened}"; then
    echo "Release pull request #${number} has been open RELEASE_WAIT_MINUTES (${WAIT_MINUTES})" \
      "or longer; building without waiting for queued merges" >&2
    return 1
  fi
  entries="$(queued_before "${number}" "${opened}")" || return 2
  if [[ -z "${entries}" ]]; then
    echo "No pull request queued before release pull request #${number} opened is still queued" >&2
    return 1
  fi
  echo "${entries}"
}

# Prints the pull requests in the merge queue queued before release pull request $1 opened at $2,
# as "#N" words, however long it has been open. A merge group rebuilt behind a dropped entry keeps
# its pull request's enqueuedAt.
queued_before() {
  # shellcheck disable=SC2016 # GraphQL variables, not shell ones
  gh api graphql -f owner="${GITHUB_REPOSITORY%/*}" -f name="${GITHUB_REPOSITORY#*/}" \
    -f query='query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) {
      mergeQueue(branch: "main") { entries(first: 100) {
        nodes { enqueuedAt pullRequest { number } } } } } }' \
    --jq "[.data.repository.mergeQueue.entries.nodes[]
      | select(.pullRequest.number != $1 and .enqueuedAt < \"$2\")
      | \"#\(.pullRequest.number)\"] | join(\" \")"
}

wait_for_queue() {
  local release number opened later run main_head changes status=0
  if ! release="$(open_release)"; then
    echo "::warning::Could not read the release pull request; building without waiting"
    return 1
  fi
  if [[ -z "${release}" ]]; then
    echo "No ready release pull request is open; building without waiting" >&2
    return 1
  fi
  read -r number _ opened <<< "${release}"
  queue_wait "${number}" "${opened}" || status=$?
  if (( status == 2 )); then
    echo "::warning::Could not read the merge queue; building without waiting for queued merges"
    return 1
  fi
  if (( status == 1 )) && ! capped "${opened}"; then
    # A group that merged after this run's Release Please step left the queue, but this run's
    # release pull request, built from GITHUB_SHA, lacks it; the queued run for its push
    # refreshes and checks it. A later run for commits that change nothing in the release, such
    # as docs, is no reason to wait. When that can't be read, wait: the cap bounds it.
    later="$(workflow_api "repos/${GITHUB_REPOSITORY}/actions/workflows/release-please.yml/runs?per_page=20" \
      --jq "[.workflow_runs[] | select(.status != \"completed\" and .id != ${GITHUB_RUN_ID:-0})]
        | max_by(.created_at) // empty | \"\\(.id) \\(.head_sha)\"")" || later=""
    if [[ -n "${later}" ]]; then
      read -r run main_head <<< "${later}"
      if ! changes="$(landed "${main_head}")" || [[ -n "${changes}" ]]; then
        echo "Release Please run ${run}"
        return 0
      fi
    fi
  fi
  return $(( status == 0 ? 0 : 1 ))
}

# Prints the commits that change the release between this run's main, GITHUB_SHA, and main at $1.
landed() {
  [[ -n "${GITHUB_SHA:-}" ]] || return 1
  git cat-file -e "$1^{commit}" 2> /dev/null || git fetch -q --filter=blob:none origin "$1" \
    || return 1
  relevant "${GITHUB_SHA}" "$1"
}

# Whether the release pull request, opened at $1, has been open WAIT_MINUTES.
capped() {
  (( ($(date -u +%s) - $(date -u -d "$1" +%s)) / 60 >= WAIT_MINUTES ))
}

restart() {
  local release number head opened state working status=0
  if ! release="$(open_release)"; then
    echo "::warning::Could not read the release pull request; not restarting its checks"
    return 0
  fi
  [[ -n "${release}" ]] || return 0
  read -r number head opened <<< "${release}"
  state="$(workflow_api "repos/${GITHUB_REPOSITORY}/commits/${head}/statuses?per_page=100" \
    --jq "[.[] | select(.context == \"Verify\")][0] // {}
      | .state == \"pending\" and ((.description // \"\") | startswith(\"${WAITING}\"))")" \
    || { echo "::warning::Could not read release pull request #${number}'s Verify"; return 0; }
  [[ "${state}" == "true" ]] || return 0
  queue_wait "${number}" "${opened}" > /dev/null || status=$?
  (( status == 1 )) || return 0
  # A run already queued or running checks the release again by itself.
  working="$(workflow_api "repos/${GITHUB_REPOSITORY}/actions/workflows/release-please.yml/runs?per_page=20" \
    --jq '[.workflow_runs[] | select(.status != "completed")] | length')" || return 0
  (( working == 0 )) || return 0
  if workflow_api --method POST \
    "repos/${GITHUB_REPOSITORY}/actions/workflows/release-please.yml/dispatches" -f ref=main \
    > /dev/null; then
    echo "Started Release Please to check release pull request #${number}, which was waiting" \
      "for queued merges with none left to wait for" >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
  else
    echo "::warning::Could not start Release Please for release pull request #${number}"
  fi
}

# For release pull request $1, opened at $2, whose checks wait: prints "<number> <pull requests
# queued before it opened>" and exits 3, or exits 2 when the queue can't be read. Past the cap
# they still go through: nothing is built until a run sees the cap, and the first of them to merge
# starts that run, so holding them would only stall the queue until the scheduled restart.
waiting_for() {
  local entries
  entries="$(queued_before "$1" "$2")" || return 2
  echo "$1 ${entries}"
  return 3
}

# Prints "<pull request> <minutes since its checks started>" while an attempt is under way, and
# "<pull request> <queued pull requests>" while its checks wait for those to merge.
attempt() {
  local release number head opened statuses state started working elapsed status
  release="$(open_release)" || return 2
  [[ -n "${release}" ]] || return 1
  read -r number head opened <<< "${release}"
  statuses="$(workflow_api "repos/${GITHUB_REPOSITORY}/commits/${head}/statuses?per_page=100")" \
    || return 2
  # Newest first: the latest Verify is the attempt's state, the latest pending Verify its start.
  # Checks waiting for queued merges build nothing yet, so they are no attempt.
  state="$(jq -r --arg waiting "${WAITING}" '[.[] | select(.context == "Verify")][0]
    | if . == null then "" elif .state == "pending" and ((.description // "") | startswith($waiting))
      then "waiting" else .state end' <<< "${statuses}")"
  if [[ "${state}" == "waiting" ]]; then
    waiting_for "${number}" "${opened}"
    return
  fi
  if [[ -z "${state}" ]]; then
    working="$(workflow_api "repos/${GITHUB_REPOSITORY}/actions/workflows/release-please.yml/runs?per_page=20" \
      --jq '[.workflow_runs[] | select(.status != "completed")] | length')" || return 2
    (( working > 0 )) || return 1
    # The refreshed release's checks will wait, not build, while groups queued before it opened
    # are still in the queue; the group asking is likely one of them.
    status=0
    waiting_for "${number}" "${opened}" || status=$?
    (( status != 3 )) || return 3
    echo "${number} 0"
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
  echo "${number} ${elapsed}"
}

# The pull requests a merge group's commits in BASE..HEAD name, as "(#N)" subjects.
group_pull_requests() {
  git log --format=%s "$1..$2" | { grep -Eo '\(#[0-9]+\)$' || true; } | tr -d '(#)' | sort -u
}

hold() {
  local base="$1" head="$2" target="$3" current changes number waited own status=0
  current="$(attempt)" || status=$?
  if (( status == 2 )); then
    echo "::warning::Could not tell whether a release attempt is under way; not holding"
  fi
  (( status == 0 || status == 3 )) || return 0
  read -r number waited <<< "${current}"
  own="$(git log -1 --format=%s "${head}" | { grep -Eo '\(#[0-9]+\)$' || true; } | tr -d '(#)')"
  # While the checks wait, the groups queued before the release opened merge into it; later ones
  # are held as under an attempt.
  if (( status == 3 )) && [[ -n "${own}" && " ${waited} " == *" #${own} "* ]]; then
    return 0
  fi
  if group_pull_requests "${base}" "${head}" | grep -x "${number}" > /dev/null; then
    hold_ahead "${number}" "${base}" "${head}" "${target}"
    return 0
  fi
  if ! changes="$(holding "${base}" "${head}")"; then
    echo "::warning::Could not list the commits that change the release; not holding"
    return 0
  fi
  [[ -n "${changes}" ]] || return 0
  {
    echo "### Held for release pull request #${number}"
    echo
    echo "Its distributions are built and checked from main as it is now, so this merge group"
    echo "would make it rebuild. These commits change the release or a path a wheel is built from:"
    echo
    while read -r change; do echo "- ${change}"; done <<< "${changes}"
    echo
    echo "Its pull requests go back in the queue by themselves once the release merges or its"
    if (( status == 3 )); then
      echo "checks fail. The release checks are waiting for groups queued before it opened."
    else
      echo "checks fail. The hold lifts ${FREEZE_MINUTES} minutes after the release checks started."
    fi
  } >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
  # The group also holds the pull requests queued ahead of its own, which their own groups let
  # through; only its own pull request, named by its head commit, leaves the queue.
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
  # Checks left waiting past the cap, or for groups that have all left, build only once Release
  # Please runs again. Start the Release Freeze workflow, whose restart step runs one at a time, now
  # rather than at its next scheduled run: many groups reach hold at once, and calling restart from
  # each could start Release Please twice.
  if (( status == 3 )); then
    workflow_api --method POST "repos/${GITHUB_REPOSITORY}/actions/workflows/release-freeze.yml/dispatches" \
      -f ref=main > /dev/null \
      || echo "::warning::Could not start Release Freeze; the schedule restarts the waiting checks"
  fi
  echo "::error::Held for release pull request #${number}; requeued once the release merges," \
    "its checks fail, or the hold times out"
  return 1
}

# For the release pull request's own merge group: each releasable pull request still queued ahead of
# it would land first and make it stale, so the release could not merge until all of them had. Holds
# them as hold does a group, labelled for requeue and out of the queue, so the release merges first.
# The group's own range only finds the release: GitHub can give the commit queued just ahead of it,
# the release's parent, as the group's base, so the pull requests ahead are those from the target
# branch's tip, which holds only what has merged, to the release's parent.
hold_ahead() {
  local number="$1" base="$2" head="$3" target="$4" release changes pr
  release="$(git log --format='%H %s' "${base}..${head}" \
    | grep -E " .*\(#${number}\)$" | head -n 1 | cut -d' ' -f1)" || true
  if [[ -z "${release}" || -z "${target}" ]] || ! changes="$(holding "${target}" "${release}^")"; then
    echo "::warning::Could not list the releasable commits queued ahead of release pull request" \
      "#${number}; they stay queued"
    return 0
  fi
  while read -r pr; do
    [[ -n "${pr}" ]] || continue
    # A run that outlived its group can list one that has since left the queue; labelled, requeue
    # would put it back.
    [[ "$(queued "${pr}")" == "true" ]] || continue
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
  # The issues list, not search: a label added seconds ago is not in the search index yet. Oldest
  # first, so the longest-held pull requests go back in the queue ahead of newer ones.
  if ! held="$(gh api "repos/${GITHUB_REPOSITORY}/issues?labels=${LABEL}&state=open&sort=created&direction=asc&per_page=100" \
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
  hold) hold "$2" "$3" "${4:-}" ;;
  requeue) requeue ;;
  dequeue) dequeue "$2" ;;
  wait) wait_for_queue ;;
  restart) restart ;;
  *)
    echo "usage: $0 relevant BASE HEAD | attempt | hold BASE HEAD TARGET | requeue | dequeue HEAD" \
      "| wait | restart" >&2
    exit 2
    ;;
esac
