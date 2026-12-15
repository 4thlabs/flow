#!/bin/sh
# An `orca` for the tests. A terminal is the folder of its worktree: each call adds its arguments to `calls` there, and
# prints the file `<command>.json` of that folder, if there is one.

for arg in "$@"; do
  case $arg in
    --worktree=path:*) folder=${arg#--worktree=path:} ;;
    --terminal=*) folder=${arg#--terminal=} ;;
  esac
done

printf '%s\n' "$@" >> "$folder/calls"

if [ -f "$folder/$2.json" ]; then
  cat "$folder/$2.json"
else
  printf '{"ok": true, "result": {"terminal": {"handle": "%s", "connected": true}}}' "$folder"
fi
