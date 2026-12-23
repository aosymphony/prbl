#!/usr/bin/env bash
# show ledger.sh — standalone shell form of ../../../specs/run/wf/atomic/show.ledger.yaml.
# The ledger: every change of every occurrence, who and when, the
# oldest first
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --problem-source, --problem-scope, --occurrence-key, --asset,
# --since, --json, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
PROBLEM_SOURCE="${PROBLEM_SOURCE:-}"
PROBLEM_SCOPE="${PROBLEM_SCOPE:-}"
OCCURRENCE_KEY="${OCCURRENCE_KEY:-}"
ASSET="${ASSET:-}"
SINCE="${SINCE:-}"
JSON="${JSON:-false}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --problem-source) PROBLEM_SOURCE="$2"; shift 2 ;;
    --problem-scope) PROBLEM_SCOPE="$2"; shift 2 ;;
    --occurrence-key) OCCURRENCE_KEY="$2"; shift 2 ;;
    --asset) ASSET="$2"; shift 2 ;;
    --since) SINCE="$2"; shift 2 ;;
    --json) JSON="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: ledger"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex prbl show ledger --source "${PROBLEM_SOURCE}" --scope "${PROBLEM_SCOPE}" --key "${OCCURRENCE_KEY}" --asset "${ASSET}" --since "${SINCE}" --json "${JSON}"

log "show ledger complete."
