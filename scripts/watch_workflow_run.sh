#!/usr/bin/env bash
# Waits for the workflow run RUN_ID to finish, and succeeds only when it succeeded.
#
#   watch_workflow_run.sh RUN_ID
#
# gh run watch also stops on a failed GitHub API call, such as a 502, so the run's own conclusion
# decides, and a run still going is watched again. A run whose conclusion can't be read after 20
# watches counts as failed. Needs GH_TOKEN and GITHUB_REPOSITORY, as gh does.
set -uo pipefail

run_id="$1"
for _ in {1..20}; do
  gh run watch "${run_id}" --repo "${GITHUB_REPOSITORY}" --interval 30 || true
  conclusion="$(gh run view "${run_id}" --repo "${GITHUB_REPOSITORY}" --json status,conclusion \
    --jq 'if .status == "completed" then .conclusion else "" end')" || conclusion=""
  if [[ -n "${conclusion}" ]]; then
    echo "Run ${run_id} finished: ${conclusion}"
    [[ "${conclusion}" == "success" ]]
    exit
  fi
  sleep 30
done
echo "::warning::Could not read whether run ${run_id} finished"
exit 1
