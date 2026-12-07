#!/bin/sh
# Starts every sandbox: once ready, it waits for the judge's line, then becomes the program. No clock
# counts the start of a sandbox, and none is ready if its program is missing: the pack is broken.
# Usage: gate build|run PROGRAM [ARGUMENT...]
stage=$1
shift
[ -x "$(command -v "$1")" ] || exit 1
echo ready
read -r _ || exit 1

# The judge reads one stream: a build's diagnostics, or a run's output
if [ "$stage" = build ]; then
  exec 2>&1
  exec "$@" >/dev/null
fi
exec "$@" 2>/dev/null
