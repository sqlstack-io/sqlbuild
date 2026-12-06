#!/usr/bin/env bash
# Dense-project compile benchmark: SQLBuild vs dbt v2 and dbt Core.
#
# Usage: bench.sh PROJECT_ROOT OUTDIR ROUNDS [VARIANT...]
#
# PROJECT_ROOT is a directory written by write_dbt_dense.py. Each round runs every variant once, in
# alternating order (odd rounds forward, even rounds reversed). For each variant and round:
#   1. copy the pristine project into PROJECT_ROOT/work/VARIANT (no target/, no caches)
#   2. cold:    first compile or parse
#   3. warm:    the same command again, nothing changed
#   4. edit1:   edit one model's SQL body, run again
#   5. edit100: edit 100 models' SQL bodies (1% of 10,000), run again
#
# Environment:
#   SQB       sqb executable (default: sqb)
#   DBT_V2    dbt v2 executable (default: dbt2)
#   DBT_CORE  dbt Core executable, for the core_* variants (default: dbt)
#   PYTHON    Python used for the edit helper (default: python3)
#   SCENARIOS which of warm, edit1 and edit100 to run after cold (default: all three)
#   SQLMESH   sqlmesh executable, for sqlmesh_plan (default: sqlmesh)
#   BRUIN     bruin executable, for the bruin_* variants (default: bruin)
#   MEMORY_MAX, TIME_LIMIT  when MEMORY_MAX is set (such as 10G), each run gets its own cgroup with
#             that memory limit and no swap, and a TIME_LIMIT-second timeout (default 1200). The
#             cgroup's peak memory is written to .peak and its out-of-memory kills to .oom. Needs
#             passwordless sudo and systemd.
#
# A run that exits non-zero ends that variant's round: the later scenarios are skipped.
#
# Default variants: sqb_norules sqb_norules_full sqb_rules sqb_rules_full v2_compile_cached
# v2_compile_strict_cached v2_compile_dirty v2_compile_strict_dirty v2_compile v2_compile_strict
# v2_compile_strict_remote. Also available: v2_parse core_parse core_compile, and sqlmesh_plan
# bruin_validate bruin_validate_fast (projects from write_sqlmesh_bruin.py).
set -u
ROOT=$(realpath "$1")
OUT=$(realpath -m "$2")
ROUNDS=$3
shift 3
HERE=$(cd "$(dirname "$0")" && pwd)
WORK=$ROOT/work
SQB=${SQB:-sqb}
DBT_CORE=${DBT_CORE:-dbt}
DBT_V2=${DBT_V2:-dbt2}
PYTHON=${PYTHON:-python3}
SQLMESH=${SQLMESH:-sqlmesh}
BRUIN=${BRUIN:-bruin}
MEMORY_MAX=${MEMORY_MAX:-}
TIME_LIMIT=${TIME_LIMIT:-1200}
SCENARIOS=" ${SCENARIOS:-warm edit1 edit100} "
MODELS=$(find "$ROOT/sqlbuild/sql/models" -name '*.sql' | wc -l)
export DBT_SEND_ANONYMOUS_USAGE_STATS=false
DBTFLAGS="--profiles-dir $ROOT/profiles --no-version-check"
# CMD_COLD overrides CMD for the cold scenario.
declare -A SRC CMD CMD_COLD
SRC[sqb_rules]=sqlbuild
CMD[sqb_rules]="$SQB --no-color compile"
SRC[sqb_norules]=sqlbuild-norules
CMD[sqb_norules]="$SQB --no-color compile"
SRC[sqb_rules_full]=sqlbuild
CMD[sqb_rules_full]="env SQLBUILD_DISABLE_COMPILE_REUSE=1 SQLBUILD_DISABLE_DELTA_COMPILE=1 $SQB --no-color compile"
SRC[sqb_norules_full]=sqlbuild-norules
CMD[sqb_norules_full]="env SQLBUILD_DISABLE_COMPILE_REUSE=1 SQLBUILD_DISABLE_DELTA_COMPILE=1 $SQB --no-color compile"
SRC[core_parse]=dbt
CMD[core_parse]="$DBT_CORE parse $DBTFLAGS"
SRC[core_compile]=dbt
CMD[core_compile]="$DBT_CORE compile $DBTFLAGS"
SRC[v2_parse]=dbt
CMD[v2_parse]="$DBT_V2 parse $DBTFLAGS"
SRC[v2_compile]=dbt
CMD[v2_compile]="$DBT_V2 compile $DBTFLAGS"
SRC[v2_compile_strict]=dbt
CMD[v2_compile_strict]="$DBT_V2 compile $DBTFLAGS --static-analysis strict"
# dbt/ declares source columns locally (schema_origin: local). dbt-remote/ reads them from the
# warehouse, dbt's default; v2_compile_strict_remote shows that introspection cost in default mode,
# which re-reads source schemas on every run.
SRC[v2_compile_strict_remote]=dbt-remote
CMD[v2_compile_strict_remote]="$DBT_V2 compile $DBTFLAGS --static-analysis strict"
# dbt v2's parse cache is off by default. --partial-parse keeps it under target/private/metadata/;
# --partial-load loads it faster. --dirty selects only nodes whose files changed since the last
# --partial-parse run, plus their descendants, so its cold run builds the cache without it.
SRC[v2_compile_cached]=dbt
CMD[v2_compile_cached]="$DBT_V2 compile $DBTFLAGS --partial-parse --partial-load"
SRC[v2_compile_strict_cached]=dbt
CMD[v2_compile_strict_cached]="$DBT_V2 compile $DBTFLAGS --static-analysis strict --partial-parse --partial-load"
SRC[v2_compile_dirty]=dbt
CMD_COLD[v2_compile_dirty]="$DBT_V2 compile $DBTFLAGS --partial-parse --partial-load"
CMD[v2_compile_dirty]="$DBT_V2 compile $DBTFLAGS --partial-load --dirty"
SRC[v2_compile_strict_dirty]=dbt
CMD_COLD[v2_compile_strict_dirty]="$DBT_V2 compile $DBTFLAGS --static-analysis strict --partial-parse --partial-load"
CMD[v2_compile_strict_dirty]="$DBT_V2 compile $DBTFLAGS --static-analysis strict --partial-load --dirty"
# SQLMesh: plan against an empty environment and print it without applying anything or prompting.
SRC[sqlmesh_plan]=sqlmesh
CMD[sqlmesh_plan]="$SQLMESH plan --skip-tests --no-prompts --explain"
# Bruin: validate every pipeline. The default runs each SQL query through DuckDB's EXPLAIN;
# --fast skips the query and column checks.
SRC[bruin_validate]=bruin-split
CMD[bruin_validate]="env TELEMETRY_OPTOUT=1 $BRUIN validate ."
SRC[bruin_validate_fast]=bruin-split
CMD[bruin_validate_fast]="env TELEMETRY_OPTOUT=1 $BRUIN validate --fast ."

VARIANTS=("$@")
if [ ${#VARIANTS[@]} -eq 0 ]; then
  VARIANTS=(sqb_norules sqb_norules_full sqb_rules sqb_rules_full v2_compile_cached
    v2_compile_strict_cached v2_compile_dirty v2_compile_strict_dirty v2_compile v2_compile_strict
    v2_compile_strict_remote)
fi
for v in "${VARIANTS[@]}"; do
  if [ -z "${CMD[$v]+set}" ]; then
    echo "unknown variant: $v" >&2
    exit 2
  fi
done
mkdir -p "$OUT" "$WORK"

load1() { cut -d' ' -f1 /proc/loadavg; }

measure() {
  local v=$1 scenario=$2 round=$3 base cmd
  base="$OUT/$v.$scenario.r$round"
  cmd=${CMD[$v]}
  if [ "$scenario" = cold ] && [ -n "${CMD_COLD[$v]+set}" ]; then cmd=${CMD_COLD[$v]}; fi
  echo "$cmd" >"$base.cmd"
  local before after rc
  before=$(load1)
  if [ -n "$MEMORY_MAX" ]; then
    # shellcheck disable=SC2086,SC2024 # $cmd is a word list; the output files belong to this user
    sudo -nE systemd-run --scope --quiet -p MemoryMax="$MEMORY_MAX" -p MemorySwapMax=0 \
      -p OOMPolicy=continue --uid="$(id -un)" --gid="$(id -gn)" --same-dir \
      --setenv=HOME="$HOME" --setenv=PATH="$PATH" \
      /usr/bin/time -f '%e %U %S %M' -o "$base.time" \
      bash -c "$CAPPED" capped "$WORK/$v" "$TIME_LIMIT" "$base" $cmd >"$base.out" 2>"$base.err"
  else
    /usr/bin/time -f '%e %U %S %M' -o "$base.time" \
      bash -c "cd '$WORK/$v' && exec $cmd" >"$base.out" 2>"$base.err"
  fi
  rc=$?
  echo $rc >"$base.rc"
  after=$(load1)
  echo "$v $scenario r$round load $before $after" >>"$OUT/uptime.log"
  echo "$v $scenario r$round rc=$rc time=$(tail -1 "$base.time") load=$before/$after" |
    tee -a "$OUT/summary.log"
  return $rc
}

# Runs inside the cgroup: the command under a timeout, then the cgroup's peak memory and
# out-of-memory kills, then stops any process the command left behind (such as worker pools whose
# parent was killed) so it can't hold memory through the next run.
# shellcheck disable=SC2016 # expands inside the cgroup
CAPPED='cd "$1" && shift; limit=$1 base=$2; shift 2
timeout "$limit" "$@"; rc=$?
cg=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
echo $(( $(cat "$cg/memory.peak") / 1048576 )) >"$base.peak"
awk "/^oom_kill /{print \$2}" "$cg/memory.events" >"$base.oom"
for p in $(cat "$cg/cgroup.procs"); do
  [ "$p" = $$ ] || [ "$p" = "$PPID" ] || kill -9 "$p" 2>/dev/null
done
exit $rc'

edit() {
  "$PYTHON" "$HERE/edit_models.py" "$WORK/$1" --models "$MODELS" --count "$2" --value "$3"
}

for round in $(seq 1 "$ROUNDS"); do
  n=${#VARIANTS[@]}
  for i in $(seq 0 $((n - 1))); do
    if [ $((round % 2)) -eq 0 ]; then v=${VARIANTS[$((n - 1 - i))]}; else v=${VARIANTS[$i]}; fi
    rm -rf "${WORK:?}/$v"
    cp -a "$ROOT/${SRC[$v]}" "$WORK/$v"
    sync
    # Let the copy age past file-change heuristics that treat just-written files specially.
    sleep 5
    measure "$v" cold "$round" || continue
    if [[ $SCENARIOS == *" warm "* ]]; then measure "$v" warm "$round" || continue; fi
    if [[ $SCENARIOS == *" edit1 "* ]]; then
      edit "$v" 1 $((round * 10 + 1))
      measure "$v" edit1 "$round" || continue
    fi
    if [[ $SCENARIOS == *" edit100 "* ]]; then
      edit "$v" 100 $((round * 10 + 2))
      measure "$v" edit100 "$round" || continue
    fi
  done
done
rm -rf "${WORK:?}"
