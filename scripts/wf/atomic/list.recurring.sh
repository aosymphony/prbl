#!/usr/bin/env bash
# list recurring.sh — standalone shell form of ../../../specs/run/wf/atomic/list.recurring.yaml.
# What went wrong more than once: the openings per source and key,
# with reopenings, assets, first and last seen
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --recurrence-days, --min-openings, --problem-source, --json, --time-
# limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
RECURRENCE_DAYS="${RECURRENCE_DAYS:-30}"
MIN_OPENINGS="${MIN_OPENINGS:-2}"
PROBLEM_SOURCE="${PROBLEM_SOURCE:-}"
JSON="${JSON:-false}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --recurrence-days) RECURRENCE_DAYS="$2"; shift 2 ;;
    --min-openings) MIN_OPENINGS="$2"; shift 2 ;;
    --problem-source) PROBLEM_SOURCE="$2"; shift 2 ;;
    --json) JSON="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: recurring"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex prbl list recurring --days "${RECURRENCE_DAYS}" --min "${MIN_OPENINGS}" --source "${PROBLEM_SOURCE}" --json "${JSON}"

log "list recurring complete."
