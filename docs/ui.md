# The UI

The UI of flow is written in Rust with [nsh](https://github.com/longbridge/nsh), which draws one source as a window and
as a web page. It is the crate `flow-ui`, in `src/ui/`. It shows the runs as the types of `flow-api` give them, and it
draws every colour from the theme of flow. The server does not give it the theme nor the runs yet: its root shows the
frame with no run, and says that it connects.

## The look

The maintainer validated this mock-up. It shows the whole UI, with sample runs. The frame of `flow-ui` draws its top,
its left side and the heading of the open run.

![The mock-up, with a run that asks a question open](ui/quiet.png)

![The mock-up, with a run at work open](ui/work.png)

The type is Overpass, and Overpass Mono for what is monospaced. Both are variable fonts, in the binary, under the SIL
Open Font License, whose text is in `src/ui/fonts/OFL.txt`. The UI registers them as it starts, and nsh's tokens
`font-sans` and `font-mono` take their family names.

## The frame

- **At the top**: the mark `flow`, the search, then the places taken. The search, `Find a run`, keeps the runs whose
  name, subject, repository or workflow holds its text, case ignored. The places are a box for each place, filled in
  `working` for each run that takes one, then `N of M places taken`. A run at work or paused takes a place, and a run
  that asks takes none: `Status::takes_place` says it, the same rule that the engine follows. Nothing shows there until
  the UI knows the places.
- **On the left**: the runs, in three groups, in this order. A group with no run is left out, and within a group the
  runs keep the order they come in.

  | Group | Status |
  | --- | --- |
  | Waits for you | `asking`, `paused` |
  | Under way | `queued`, `working` |
  | Arrived | `ended`, `stopped` |

  Each run is a card: its name, its subject, and what it does, such as `Asks you a question` or `Paused: <why>`, in
  `attention` for a run that waits. Its ground is `panel`. A run that waits has an edge in `attention`. A press opens the
  run: its card takes the ground `selected` and an edge in `text`.
- **Beside them**: the place of the open run. It shows the subject of the run as its title, then its repository, its
  workflow, its state and what it does there. With no run open, it says `Open a run to see it here.` A run that leaves
  the list closes.
- **On a narrow screen**, the runs come first, then the open run, and both scroll.
- **While the stream is lost**, a line under the top says `Not live, trying again: <why>`. The runs stay, and a run can
  still be opened, which only reads. Before the stream answers, the line says `Connecting to flow…`. Once it is live and
  flow has no run, the left side says `No run yet.`

## The theme

Every colour of the UI has a name. A component reads a colour by its name, and never writes one. flow's theme is
`Theme::default()`, in `flow-api`:

| Name | Value | What it is for |
| --- | --- | --- |
| `ground` | `#17181b` | behind everything |
| `well` | `#101113` | the terminal and the changes |
| `panel` | `#1f2024` | a card, a question |
| `selected` | `#33353b` | the run that is open |
| `line` | `#33353b` | what separates two parts |
| `edge` | `#5b5e68` | the edge of a field or of a button |
| `text` | `#f4f2ee` | the text, and a station |
| `quiet` | `#b9bac0` | the second text |
| `track` | `#4c4f59` | the lines of the map |
| `working` | `#86c8ff` | what works |
| `attention` | `#ff7a5c` | what waits for the maintainer |
| `added` | `#17324a` | a line that a change adds |
| `removed` | `#46211a` | a line that a change removes |

A `theme.toml` gives the colours to change, each under its name. Each name may be left out, and takes flow's value:

```toml
attention = "#ffd24a"
```

A colour is written `#rrggbb`. `flow_core::theme::read` reads the file. It refuses a wrong colour, a value that is no
text and an unknown name, each with its name and its line, and gives every problem of the file at once.

- **`attention` is an outline, a button, a station or a text, never the ground of a panel.**
- **What can be worked out is not a name**: the halo of a station, the text on a button, the shade of a press.
- **Every text reaches a contrast of 4.5:1 on flow's theme**: `text`, `quiet`, `working` and `attention`, on `ground`,
  `well`, `panel`, `selected`, `added` and `removed`. A test of `flow-api` checks it, by WCAG's relative luminance.

## Work on it

```
src/ui/
  nsh.json        the app for nsh: its name, its id, its root `App`, dark, and no version
  fonts/          Overpass and Overpass Mono, and their licence
  src/app.rs      the root: the theme, the fonts, and the window `main` that shows the frame
  src/theme.rs    `colour`, which reads a colour of the theme by its name
  src/fonts.rs    the fonts, registered as the UI starts
  src/feed.rs     where the stream of the runs is
  src/frame.rs    the frame; its tests are in frame/tests.rs
  src/open.rs     the place of the open run
```

One source makes the window and the page. A component reads a colour with `theme::colour`, such as
`.bg(colour(|theme| theme.panel))`, and writes no colour, nor reads nsh's own theme.

The tests run the UI on nsh's headless engine, with no window and no browser:

```bash
cargo test -p flow-ui
```

A scene of `frame/tests.rs` is a component that provides flow's theme and gives the frame made-up runs, the places and
where the stream is. It is mounted at the size of the mock-up, 1440 by 1080, and the test presses, types and reads what
is on the screen. Every made-up run comes from the one function `run`. `tests/app.rs` mounts the root itself.

The code for the web is linked with this lint, without `--all-targets`, as nsh's headless engine is not built for the
web:

```bash
cargo clippy -p flow-ui --target wasm32-unknown-unknown --locked -- -D warnings
```

Building the page takes, beside Rust:

- the target `wasm32-unknown-unknown`, from `rustup target add wasm32-unknown-unknown`;
- the `wasm-bindgen` CLI 0.2.130, the version that `src/ui/Cargo.toml` pins with `=`, which nsh runs on the page;
- a clang with its `llvm-ar`, as a dependency of nsh compiles C for wasm32. When they are not on the `PATH` under these
  names, `CC_wasm32_unknown_unknown` and `AR_wasm32_unknown_unknown` name them;
- nsh's CLI 0.12.0, from its [release](https://github.com/longbridge/nsh/releases/tag/v0.12.0);
- `jq`, which reads the version below.

nsh.json writes no version: the page takes the one of the root `Cargo.toml`, which `flow-ui` inherits.

```bash
cd src/ui
version="$(cargo metadata --no-deps --format-version 1 --locked | jq -r '.packages[] | select(.name == "flow-ui") | .version')"
nsh package --target web --out dist --app-version "$version"
```

The page is written to `src/ui/dist/flow`, a static site that any web server serves, such as
`python3 -m http.server` run in that folder. nsh's build also writes `src/ui/.nsh` and `src/ui/target`, which git
ignores. The CI runs the lint and builds the page, in its job `ui`, and keeps the page as the artifact `ui-page`.
