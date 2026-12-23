#!/usr/bin/env bash
# list occurrences.sh — standalone shell form of ../../../specs/run/wf/atomic/list.occurrences.yaml.
# The occurrences of every source: what is open, what was resolved,
# how bad, since when
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --problem-source, --problem-scope, --state, --severity, --problem-
# group, --json, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
PROBLEM_SOURCE="${PROBLEM_SOURCE:-}"
PROBLEM_SCOPE="${PROBLEM_SCOPE:-}"
STATE="${STATE:-open}"
SEVERITY="${SEVERITY:-all}"
PROBLEM_GROUP="${PROBLEM_GROUP:-}"
JSON="${JSON:-false}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --problem-source) PROBLEM_SOURCE="$2"; shift 2 ;;
    --problem-scope) PROBLEM_SCOPE="$2"; shift 2 ;;
    --state) STATE="$2"; shift 2 ;;
    --severity) SEVERITY="$2"; shift 2 ;;
    --problem-group) PROBLEM_GROUP="$2"; shift 2 ;;
    --json) JSON="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: occurrences"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex prbl list occurrences --source "${PROBLEM_SOURCE}" --scope "${PROBLEM_SCOPE}" --state "${STATE}" --severity "${SEVERITY}" --group "${PROBLEM_GROUP}" --json "${JSON}"

log "list occurrences complete."
