# The terminals

flow gives a UI terminals, each with the shell of the user in it. The UI can close, reload or lose its connection, and
find them again. They are the group `Terminals` of `Api`, which takes flow's token.

| Route | What it does |
| --- | --- |
| `GET /api/terminals` | gives the terminals, in the order in which they were opened |
| `POST /api/terminals` | opens one |
| `GET /api/terminals/{id}/output?from` | what a terminal prints, followed live, as server-sent events of `TerminalEvent` |
| `POST /api/terminals/{id}/input` | types in it |
| `PUT /api/terminals/{id}/size` | changes its size |
| `DELETE /api/terminals/{id}` | closes it |

- **A terminal holds the shell of the user**, for a UI: the program of `SHELL`, or `/bin/sh`, with no argument, in the
  worktree of a run, `{"run": "flow-12"}`, or in a folder, `{"folder": "/home/you/flow"}`, by its absolute path. It is a
  pseudo-terminal, in `src/core/src/terminal.rs`, which knows neither the UI, the runs nor its program. It is no tool, of
  the user's session or of an agent, as it runs any command of the user's.
- **Its output is followed from a place**, the count of the bytes printed before it since its start. An event `output`
  has the place of its first byte, and its bytes in base64, 64 KiB at most: the next one is at that place plus their
  number. A client whose stream was cut, or a page that is loaded again, follows it again from there, and neither misses
  a byte nor gets one twice. The last event is `end`, with the code or the signal of the program. A terminal whose
  program ended stays in the list, with its output, until the user closes it. A stream that ends with no `end` is the
  one of a flow that stops.
- **flow keeps at least the last MiB of the output**, and the state of the modes that the rest left. From a place that
  is no longer kept, as for a client that is too slow, which never holds back the program, an event `skipped` comes
  first: the client resets its screen, writes the bytes of its `restore`, which count in no place, then goes on from its
  `place`, the first byte kept. `restore` puts back each private mode, `ESC [ ? <n> h` or `l`, in its last state, as
  programs set the other screen, the mouse or the paste between brackets at their start only, then gives the start of
  the sequence that the limit cuts. It holds neither colours nor text: flow is no emulator. What a program in full
  screen showed comes back when it draws it again, as at a change of its size: the same size sent again does nothing.
- **A client does not answer what was asked before it came.** An emulator answers the questions of programs, such as
  where the cursor is, and an answer to one that has ended is typed in the shell. `printed`, in the list and at the
  opening, says how many bytes the program has printed: a client reads it, then follows the output, and lets go the
  answers of its emulator to what is before that place.
- **A client types one request at a time**, and puts all that was typed meanwhile in the next one: two requests at once
  come whole, but in any order. One carries 1 MiB at most, as any request to flow. It is answered once the terminal has
  all of it, so a program that does not read makes the client wait, and nobody else.
- **A terminal ends as any terminal is closed**: its program gets `SIGHUP`, and is killed when it has not ended after
  5 s. So does each one when flow stops, all at once: none outlives flow, nothing of them is written on the disk, and
  none is found again. flow looks for no other process: a command that ignores `SIGHUP` by its own choice stays. When
  flow was started with `SIGHUP` ignored, as by `nohup`, its shells ignore it too: each is then killed after 5 s, and a
  command that it had started may stay.
- **Its shell gets the environment of flow, without its tokens**: neither `FLOW_TOKEN` nor the variable of `token_env` of
  each forge, and without what describes the terminal where flow was started, such as `COLUMNS`. Nor does it get what
  ties a program to the terminal of Orca or to the git repository where flow was started, such as
  `ORCA_TERMINAL_HANDLE` and `GIT_DIR`, which flow takes out of its own calls too. This is against a mistake only, as
  for the agents: who has a shell in the name of the user can read the environment of flow itself.
- **What is typed in a terminal and what it prints are never logged**, at any level, and a `Debug` of them shows how many
  bytes there are, not which.
- **Who has the token has a shell**, on both addresses: with `[ui]`, a machine that reaches the second one with the token
  runs any command of the user's, as it could already have an agent do.
