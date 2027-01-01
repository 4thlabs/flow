#!/bin/sh
# A `claude -p` for the tests of the process runner, with no Claude and no network. It reads a message on each line of
# its input, adds the line to the file `received` of its folder, and answers it with an `assistant` and a `result`. It
# writes its `system/init` once it has answered its first prompt, so that a test that has the start knows that its
# answer was read.
#
# What it does else is in the modes of its model, such as `--model loud,child`:
# - `gone`: a `--resume` ends at once, as Claude does for a conversation that it does not have;
# - `lost`: as `gone`, but it says it on its errors alone, as Claude did before it wrote it in its `result`;
# - `broken`: a `--resume` ends at once, with another error;
# - `loud`: it writes much more than a pipe holds, on its output in a line too long to be read, and on its errors;
# - `child`: it starts a `sleep` in the background, whose pid is in the file `child.pid`;
# - `mcp`: its MCP server of flow failed;
# - `deaf`: it begins at once, and never reads its input;
# - `failing`: its results are errors;
# - `secret`: at its second message, it writes a secret on its errors, and exits with 3;
# - `hush`: it does not answer a message that has the word `hush`, in any mode;
# - `last`: it ends once it has answered a message that has the word `last`, so that a test can await what it read;
# - `escape`: it starts a `sleep` that leaves its group and keeps its output, whose pid is in the file `escaped.pid`.

modes=
resume=

while [ $# -gt 0 ]; do
  case $1 in
    --model) modes=$2; shift ;;
    --resume) resume=$2; shift ;;
  esac
  shift
done

has() {
  case ",$modes," in
    *",$1,"*) return 0 ;;
  esac
  return 1
}

init() {
  status=connected
  has mcp && status=failed
  printf '{"type":"system","subtype":"init","apiKeySource":"none","mcp_servers":[{"name":"flow","status":"%s"}]}\n' "$status"
}

if [ -n "$resume" ] && has gone; then
  printf '{"type":"result","subtype":"error_during_execution","is_error":true,"num_turns":0,"errors":["No conversation found with session ID: %s"],"startup_failure_reason":"resume_target_not_found"}\n' "$resume"
  echo "No conversation found with session ID: $resume" >&2
  exit 1
fi

if [ -n "$resume" ] && has lost; then
  echo "No conversation found with session ID: $resume" >&2
  exit 1
fi

if [ -n "$resume" ] && has broken; then
  echo "Error: the configuration cannot be read" >&2
  exit 2
fi

if has loud; then
  head -c 9000000 /dev/zero | tr '\0' x
  echo
  head -c 1000000 /dev/zero | tr '\0' y >&2
fi

if has child; then
  sleep 1000 &
  echo $! > child.pid
fi

if has escape; then
  setsid sleep 1000 &
  echo $! > escaped.pid
fi

if has deaf; then
  init
  exec sleep 1000
fi

n=0

while IFS= read -r line; do
  n=$((n + 1))
  printf '%s\n' "$line" >> received

  if has secret && [ $n -eq 2 ]; then
    echo "the API said: Bearer abc.def token=s3cret" >&2
    exit 3
  fi

  case $line in
    *hush*) continue ;;
  esac

  echo '{"type":"assistant","message":{"content":[{"type":"text","text":"It is so."}]}}'

  if has failing; then
    echo '{"type":"result","subtype":"success","is_error":true,"result":"Limit reached"}'
  else
    echo '{"type":"result","subtype":"success","is_error":false,"result":"It is so."}'
  fi

  [ $n -eq 1 ] && init

  if has last; then
    case $line in
      *last*) exit 0 ;;
    esac
  fi
done
