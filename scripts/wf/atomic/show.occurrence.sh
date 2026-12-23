#!/usr/bin/env bash
# show occurrence.sh — standalone shell form of ../../../specs/run/wf/atomic/show.occurrence.yaml.
# One occurrence: its state, severity and times, the earlier ones of
# the same key and asset, and its ledger entries
# 1 step(s).
# Required (export as environment variables): PROBLEM_SOURCE,
# OCCURRENCE_KEY
# Optional (--flag, or environment variable): --workflow, --workload,
# --asset, --problem-scope, --json, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${PROBLEM_SOURCE:?required — set the PROBLEM_SOURCE environment variable}"
: "${OCCURRENCE_KEY:?required — set the OCCURRENCE_KEY environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
ASSET="${ASSET:-}"
PROBLEM_SCOPE="${PROBLEM_SCOPE:-}"
JSON="${JSON:-false}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --asset) ASSET="$2"; shift 2 ;;
    --problem-scope) PROBLEM_SCOPE="$2"; shift 2 ;;
    --json) JSON="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: occurrence"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex prbl show occurrence --source "${PROBLEM_SOURCE}" --key "${OCCURRENCE_KEY}" --asset "${ASSET}" --scope "${PROBLEM_SCOPE}" --json "${JSON}"

log "show occurrence complete."
