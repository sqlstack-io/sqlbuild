#!/usr/bin/env bash
# The release pull request's place in the merge queue. Its required checks on its branch are the
# quick metadata and version checks; its distributions are built in its own merge group, which
# runs at the front of the queue (Verify's release_distributions job). That group is main plus the
# release and nothing else, and main moves to exactly its commit when it merges, so the release
# that merges is the one that was built. Groups queued behind it hold the release commit, so
# nothing releasable merges ahead of it, and they keep building while it is checked.
#
#   release_queue.sh relevant BASE HEAD  print the commits in BASE..HEAD that change the release
#   release_queue.sh front PR            put release pull request PR at the front of the merge
#                                        queue, moving it there when it is queued further back
#   release_queue.sh dequeue HEAD        for Release Please on main at HEAD: take the release pull
#                                        request out of the merge queue when HEAD changes it
#
# Run from a checkout holding BASE and HEAD, with GH_TOKEN and GITHUB_REPOSITORY set. Which commits
# change the release is scripts/release_pr_current's rule, shared with the freshness check.
set -euo pipefail

relevant() {
  python3 -m scripts.list_release_pr_changes --base "$1" --head "$2"
}

# Jumping restarts the groups already building behind the front, once per release, so they hold
# the release commit. A release pull request already at the front is left there; one queued
# further back, as the org Request Auto-Merge workflow queues it, leaves and re-enters at the front.
front() {
  local pr="$1" entry id head queued position enqueuer
  # shellcheck disable=SC2016 # GraphQL variables, not shell ones
  entry="$(gh api graphql -F number="${pr}" -f owner="${GITHUB_REPOSITORY%%/*}" \
    -f name="${GITHUB_REPOSITORY#*/}" -f query='query($owner: String!, $name: String!, $number: Int!) {
      repository(owner: $owner, name: $name) { pullRequest(number: $number) {
        id headRefOid isInMergeQueue mergeQueueEntry { position enqueuer { login } } } } }' \
    --jq '.data.repository.pullRequest // empty | "\(.id) \(.headRefOid) \(.isInMergeQueue)
      \(.mergeQueueEntry.position // 0) \(.mergeQueueEntry.enqueuer.login // "-")"')"
  if [[ -z "${entry}" ]]; then
    echo "::error::Could not read release pull request #${pr}"
    return 1
  fi
  read -r id head queued position enqueuer <<< "$(tr '\n' ' ' <<< "${entry}")"
  # GitHub numbers queue entries from 1, the front.
  if [[ "${queued}" == "true" && "${position}" == "1" ]]; then
    echo "Release pull request #${pr} is already at the front of the merge queue" \
      >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
    return 0
  fi
  # An entry the delivery app queued behind the front is its own fallback after a refused jump;
  # moving it again would send the release to the back on every push to main.
  if [[ "${queued}" == "true" && "${enqueuer%\[bot\]}" == "${DELIVERY_LOGIN:-}" ]]; then
    echo "Release pull request #${pr} stays at position ${position}, where the delivery app queued it" \
      >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
    return 0
  fi
  if [[ "${queued}" == "true" ]]; then
    # shellcheck disable=SC2016 # GraphQL variables, not shell ones
    gh api graphql -f id="${id}" \
      -f query='mutation($id: ID!) { dequeuePullRequest(input: {id: $id}) { clientMutationId } }' \
      > /dev/null
    # An enqueue before the dequeue settles lands back at the old place, with no error.
    for _ in {1..12}; do
      # shellcheck disable=SC2016 # GraphQL variables, not shell ones
      [[ "$(gh api graphql -f id="${id}" -f query='query($id: ID!) {
        node(id: $id) { ... on PullRequest { isInMergeQueue } } }' \
        --jq '.data.node.isInMergeQueue')" == "false" ]] && break
      sleep 5
    done
  fi
  # The head that passed the checks is the one queued: a newer head fails the jump.
  # shellcheck disable=SC2016 # GraphQL variables, not shell ones
  if ! gh api graphql -f id="${id}" -f head="${head}" -f query='mutation($id: ID!, $head: GitObjectID!) {
    enqueuePullRequest(input: {pullRequestId: $id, expectedHeadOid: $head, jump: true}) {
      clientMutationId } }' > /dev/null; then
    # Without the jump it still queues, at the back behind the groups already building.
    # shellcheck disable=SC2016 # GraphQL variables, not shell ones
    gh api graphql -f id="${id}" -f head="${head}" -f query='mutation($id: ID!, $head: GitObjectID!) {
      enqueuePullRequest(input: {pullRequestId: $id, expectedHeadOid: $head}) {
        clientMutationId } }' > /dev/null \
      || echo "::error::Release pull request #${pr} could not enter the merge queue"
    echo "::error::Could not put release pull request #${pr} at the front of the merge queue"
    return 1
  fi
  echo "Put release pull request #${pr} at the front of the merge queue" \
    >> "${GITHUB_STEP_SUMMARY:-/dev/stderr}"
}

# GitHub refuses to update the head of a pull request in the merge queue, so Release Please can't
# add new commits to a queued release pull request and the release never catches up. Takes it out
# first when main at HEAD holds a commit that changes it; the org Request Auto-Merge workflow and
# Release Please's merge job hand it back once its refreshed head passes the trusted checks, and
# the merge job moves it to the front.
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

case "${1:-}" in
  relevant) relevant "$2" "$3" ;;
  front) front "$2" ;;
  dequeue) dequeue "$2" ;;
  *)
    echo "usage: $0 relevant BASE HEAD | front PR | dequeue HEAD" >&2
    exit 2
    ;;
esac
