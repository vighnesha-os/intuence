#!/bin/sh
# For a double-click on macOS. It does what start.sh beside it does.
CDPATH='' cd -- "$(dirname -- "$0")" && exec sh ./start.sh "$@"
