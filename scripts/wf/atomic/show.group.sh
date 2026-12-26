#!/usr/bin/env bash
# show group.sh — standalone shell form of ../../../specs/run/wf/atomic/show.group.yaml.
# One group: its rule, key, root and times, and the occurrences in it
# 1 step(s).
# Required (export as environment variables): PROBLEM_GROUP
# Optional (--flag, or environment variable): --workflow, --workload,
# --problem-source, --json, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${PROBLEM_GROUP:?required — set the PROBLEM_GROUP environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
PROBLEM_SOURCE="${PROBLEM_SOURCE:-}"
JSON="${JSON:-false}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --problem-source) PROBLEM_SOURCE="$2"; shift 2 ;;
    --json) JSON="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: group"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex prbl show group --group "${PROBLEM_GROUP}" --source "${PROBLEM_SOURCE}" --json "${JSON}"

log "show group complete."
