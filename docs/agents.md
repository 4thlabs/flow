# The agents

flow reaches an agent only through a `Runner`, in `src/core/src/runner.rs`, which joins two traits:

- **`Harness` is the program of an agent**: the command that starts it, in a new conversation or in one that it keeps,
  what it tells at the end of a turn with what flow answers, and the reading of its conversations. It does not know
  where the program runs. `Claude` is the only one, in `src/core/src/runner/harness/claude.rs`: what is particular
  to Claude Code is there.
- **`Host` is where that program runs**: start it, send it a message, tell whether it runs, whether it is at rest and
  when it ends, and stop it. It does not know which program it is. `Orca` is the only one, in
  `src/core/src/runner/host/orca.rs`: it runs each agent in a terminal, in the worktree of its run, through the program
  `orca`.

Neither makes a worktree: the trait `SourceControl` does. Each choice here was tried in Orca 1.4.310:

- **The terminal ends with its agent**, as flow runs `exec claude`. `orca agent launch` starts an agent with less work,
  but leaves a shell when the agent ends, and still says that it runs: the next message would be run as a command.
- **The title of a terminal ends with the name of its conversation**, such as `4thlabs/flow #12 write (3-write)`: by it,
  with `orca terminal list`, flow finds the agent that a cut start left, among the terminals whose process runs. The
  title given when the terminal is made stays when the agent sets its own. A tab that the user renamed is not found.
- **An agent is known by its process**, the `incarnationId` of Orca. When an agent crashed, Orca may open a shell at its
  place, with the same tab and the same `ptyId`: flow sees that its agent has ended, and types nothing there. A handle
  that Orca no longer knows is looked for again by this process. When the machine of Orca restarts, the agents
  end: flow then pauses their runs.
- **The first prompt is a file**, given to the agent as it starts, so no shell changes the text. It has 120 KiB at most:
  a longer one pauses the run.
- **An agent has started once it has taken its first prompt.** Orca takes a message sent before, and the agent never
  gets it. Orca lists a Claude as `done` from its SessionStart, with no last message, before it takes its prompt: flow
  waits until it is `working`, or `done` with a last message. `--wait-submit` of `orca terminal send` saw no turn
  start, neither of an agent at work nor of one at rest: flow does not use it. Tried in Orca 1.4.328.
- **A message is typed** with `orca terminal send`. An agent at work reads it without stopping. The mail of Orca needs a
  terminal that sends it, and flow has none.
- **Orca tells when an agent ends**, with `orca terminal wait --for exit`, a crash too: flow does not ask again and
  again. Only at the start of an agent does it look, 4 times a second, until it has taken its prompt: Orca has nothing
  sure that tells it.
- **Claude tells when an agent ends a turn**, with its hooks `Stop` and `StopFailure`, which flow adds with `--settings`
  to those of the user. When flow is not there, the agent goes on as if nothing were, and that end of turn is lost: flow
  makes up for it at its next start, see [An agent that stops](runs.md#an-agent-that-stops).
- **Orca tells an agent at rest from one at work**, in `orca agent list`: its state is `done` once its turn is over, and
  `working` before, or while a command that it started in the background still runs. Tried in Orca 1.4.311. The file
  that Claude keeps cannot tell it: with such a command, it says that the turn is over.
- **A conversation that Claude does not have ends `claude --resume` at once**: the agent did not start, and flow begins
  a new conversation. Tried in Orca 1.4.326.
- **An agent has no other MCP server than flow**, with `--strict-mcp-config`: one that the user added could hold the
  tools that answer an agent.
- **An agent asks for no permission**: flow starts it with `--permission-mode bypassPermissions`, as nobody is at its
  terminal to allow a command. So it can run anything that the user of flow can. It has no dialog and no plan mode
  either, which would wait for somebody: it asks by its report.
- **The harness reads the conversation of an agent**, with `Harness::read(worktree, id, reading)`: the one that the
  program of the agent keeps under the id that flow gave, in parts: the one that begins at a place, the one that ends at
  a place, or the last one. It reads it once the agent has ended too, and a conversation that is not written yet is an
  empty part. The types are flow's own, in `src/api/src/conversation.rs`: a text of the model, a tool with its name and
  what it was given, as its JSON text in the order that the program keeps, any tool, known or not, what it gave back,
  the change of a file that it made, the path of the other files that it changed, the words that the agent got, and the
  end of a turn. Each entry has the time of the program, and a place, unique and growing, for its order only. A part has
  `first`, the place where it begins, 0 when nothing is before it, and `next`, where it ends. These and 0 are the only
  places to read from or before: another one is refused, and the client reads from 0, or the last part again. The
  harness says `by: flow` of every word: the engine says which are the user's.
- **Claude keeps each conversation in a file**, `<config>/projects/<folder>/<id>.jsonl`, where `<config>` is
  `CLAUDE_CONFIG_DIR`, else `~/.claude`, and `<folder>` is the real path of the worktree, its links resolved, with each
  character that is not an ASCII letter or digit written `-`. flow keeps that real path when the agent starts, so that a
  link that is gone since still finds the file. A name past 200 characters is cut by Claude, which adds a hash: flow
  then looks for the file in the folders whose name begins the same. The reading of that file is in
  `src/core/src/runner/harness/claude/transcript.rs`. It holds a JSON object on each line, appended as the
  conversation goes, after a resume and through a compaction too, with no line written twice.
  flow takes the messages of the user and of the model, and leaves out the rest: the lines of the program's own, the
  thinking of the model, the summary of a compaction, the messages of the program such as the notice that a command
  ended, and the work of a subagent, which is in a file of its own: its tool call and its result are in the
  conversation. Claude takes a long text that reaches its terminal as a paste, and keeps it between two tags of its own,
  with a blank line around them: flow takes these off, and gives the words as they were sent. Its format changes with
  the versions of Claude: a line or a field that flow does not know is skipped, and nothing in a line fails a run. A
  place is the offset of a line in the file and the index of the entry in it. A part reads at most 256 KiB, past its
  first line, which it reads whole, and never splits a line: one that is half written is read again once it is whole. A
  line over 16 MiB is skipped. A part read from its end ends at the place given, or after the last whole line of the
  file, and begins at the earliest line from which it holds 256 KiB at most, one whole line at least: flow looks for it
  in those bytes, and further back only for a longer line, so that it costs what the part holds, however long the file
  is.
- **The change of a file comes as a patch**, in the form of `git diff`: from a line `diff --git a/<path> b/<path>`,
  `--- /dev/null` for a new file, `+++ /dev/null` for one removed, then its hunks, with the counts of its lines added
  and removed. Claude gives it for a tool that edits or writes a file, and for a command that changed files, of which it
  gives the change of 5 at most, counts the others, and names them all: these come as paths, after the changes. Its path
  is relative to the worktree when it is in it.
- **The user opens each repository once in Claude Code**, to trust it: its worktrees are then trusted too. Else the
  agent does not start, and flow says what its terminal asks.
