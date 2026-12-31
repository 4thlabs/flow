#!/bin/sh
# An `orca` for the tests. A terminal is the folder of its worktree: each call adds its arguments to `calls` there, and
# prints the file `<command>.json` of that folder, if there is one. With no terminal, the folder is the one of the program.

folder=$(dirname "$0")

for arg in "$@"; do
  case $arg in
    --worktree=path:*) folder=${arg#--worktree=path:} ;;
    --terminal=*) folder=${arg#--terminal=} ;;
    --to=*) folder=${arg#--to=} ;;
  esac
done

# As Orca, which does not know a worktree that is gone.
if [ ! -d "$folder" ]; then
  printf '{"ok": false, "error": {"code": "selector_not_found", "message": "selector_not_found"}}'
  exit
fi

printf '%s\n' "$@" >> "$folder/calls"

if [ -f "$folder/$1-$2.json" ]; then
  cat "$folder/$1-$2.json"
  exit
fi

case "$1 $2" in
  "terminal create")
    result='{"terminal": {"handle": "'$folder'", "paneKey": "pane", "incarnationId": "agent"}}' ;;
  "terminal show") result='{"terminal": {"connected": true, "preview": "what it shows"}}' ;;
  "terminal list") result='{"terminals": [{"handle": "a shell", "incarnationId": "shell"}]}' ;;
  "terminal send") result='{"send": {"accepted": true}}' ;;
  "terminal close") result='{"close": {}}' ;;
  "terminal wait") result='{"wait": {"satisfied": true}}' ;;
  "orchestration send") result='{"message": {}}' ;;
  "agent list") result='{"agents": [{"paneKey": "pane", "state": "working"}]}' ;;
esac

printf '{"ok": true, "result": %s}' "$result"
