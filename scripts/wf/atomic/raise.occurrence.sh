#!/usr/bin/env bash
# raise occurrence.sh — standalone shell form of ../../../specs/run/wf/atomic/raise.occurrence.yaml.
# Open or resolve one occurrence in the store: `problem` opens it
# once, `ok` resolves it
# 1 step(s).
# Required (export as environment variables): PROBLEM_SOURCE,
# OCCURRENCE_KEY, ASSET, RAISED_STATE
# Optional (--flag, or environment variable): --workflow, --workload,
# --severity, --problem-scope, --dry-run, --json, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${PROBLEM_SOURCE:?required — set the PROBLEM_SOURCE environment variable}"
: "${OCCURRENCE_KEY:?required — set the OCCURRENCE_KEY environment variable}"
: "${ASSET:?required — set the ASSET environment variable}"
: "${RAISED_STATE:?required — set the RAISED_STATE environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
SEVERITY="${SEVERITY:-warning}"
PROBLEM_SCOPE="${PROBLEM_SCOPE:-raised}"
DRY_RUN="${DRY_RUN:-false}"
JSON="${JSON:-false}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --severity) SEVERITY="$2"; shift 2 ;;
    --problem-scope) PROBLEM_SCOPE="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --json) JSON="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: occurrence"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex prbl raise occurrence --source "${PROBLEM_SOURCE}" --key "${OCCURRENCE_KEY}" --asset "${ASSET}" --severity "${SEVERITY}" --state "${RAISED_STATE}" --scope "${PROBLEM_SCOPE}" --dry-run "${DRY_RUN}" --json "${JSON}"

log "raise occurrence complete."
