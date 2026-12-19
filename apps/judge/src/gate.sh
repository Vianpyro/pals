#!/bin/sh
# Prints `ready`, waits for the judge's line, then execs the program, so the time limit does not
# count container start-up. A missing program means a broken pack, so it never reports ready.
# Usage: gate build|run PROGRAM [ARGUMENT...]
stage=$1
shift
[ -x "$(command -v "$1")" ] || exit 1
echo ready
read -r _ || exit 1

# The judge reads one stream, so a build keeps only its diagnostics and a run only its output
if [ "$stage" = build ]; then
  exec 2>&1
  exec "$@" >/dev/null
fi
exec "$@" 2>/dev/null
