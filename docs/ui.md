# The UI

The UI of flow is written in Rust with [nsh](https://github.com/longbridge/nsh), which draws one source as a window and
as a web page. It is the crate `flow-ui`, in `src/ui/`. It shows the runs as the types of `flow-api` give them, live,
and it draws every colour from the theme of flow, which flow gives.

## The look

The side bar is on the left, then the runs, then the open run: its heading, its questions, and its panels, which the
user lays out: `Map`, `Story`, `Changes`, `Findings` and `Details`.

The type is Inter, and Overpass Mono for what is monospaced. Both are variable fonts, in the binary, under the SIL Open
Font License, whose text is in `src/ui/fonts/Inter-LICENSE.txt` for the first, and in `src/ui/fonts/OFL.txt` for the
second. The UI registers them as it starts, and `look::dress` gives their family names to nsh's tokens `font-sans` and
`font-mono`.

A font may class its spacing accents as marks, `` ` `` among them, in GDEF and in the marks of its lookups `mark` and
`mkmk`, as Overpass does as it is released: a shaper such as a browser's gives them no width and draws them on the
letter beside them, so that `` `flow token` `` would read as "f̀low tokeǹ". A test of `fonts.rs` checks that no
character but a combining mark of Unicode, or one of the font's own, is a mark in either font.

## The components

The UI takes its components from nsh, `nsh-base`, and writes none that nsh has: nsh gives their behaviour, their
keyboard and their accessibility, and no look. The look of each one, a button, a field, a tab, is written once, in
`look.rs` and its modules, from the theme. A component of nsh comes before one of ours: when none fits, this note says
which one was tried, and why it does not fit.

The styles are those of nsh's own gallery, its examples `nsh-gallery-ui` and `gallery` of the tag `v0.12.0`, modified:
each module of `look/` says from which files. They are under the Apache License 2.0, whose text is in
`src/ui/nsh-LICENSE-APACHE`.

- **Two sizes**, which `look/sizes.rs` alone chooses between: the ones for a pointer on a desktop, a browser with a
  mouse included, and the ones for a finger elsewhere. On a touch screen, a press reaches the 44 points around a button
  or a tab that is drawn lower.

  | | With a pointer | On a touch screen |
  | --- | --- | --- |
  | a button: its height, its text, the space at its sides | 28, 13, 12 | 40, 15, 16 |
  | a field, the trigger of a choice | 32, 14, 10 | 46, 15, 14 |
  | an option of a set | 40, 14, 12 | 44, 15, 12 |
  | an entry of the side bar | 28, 13, 9 | 44, 15, 12 |
  | a tab | 30, 13, 8 | 40, 13, 8 |

- **The texts have roles**, each written once in `look/text.rs`, in the two sizes. None is bolder than 600, but what a
  text in Markdown has in bold. A part says only the colour that a text takes by its state, such as `attention`.

  | Role | With a pointer | On a touch screen | Weight |
  | --- | --- | --- | --- |
  | `look::title`, of a page and of the open run | 20 | 24 | 600 |
  | `look::heading`, of a panel and of a kind of point | 17 | 20 | 600 |
  | `look::section`, in `quiet`, such as `Repositories` | 12 | 13 | 600 |
  | `look::name`, of a run, a workflow, a setting, a field | 13 | 15 | 500 |
  | `look::plain`, in `text`, and `look::aside`, in `quiet` | 13 | 15 | 400 |
  | `look::note`, in `quiet`, such as a time, and `look::code` | 12 | 13 | 400 |
  | `look::mark`, the name `flow` | 15 | 15 | 600 |
  | `look::markdown` and `look::words`, what agents and the user write | 15 | 15 | 400 |

- **A text reads as it is written**: Inter draws `->` as an arrow, by its feature `calt`, which `look::root`, what the
  whole window is in, turns off for every text.
- **The surfaces**, in `look/surface.rs`: `look::panel`, in an edge of `line`, and `look::waits`, in one of
  `attention`, for what waits for the user. `look::floating` puts a shadow under one that is over the page, a refusal
  or the state of a station.
- **The spaces** that several pages share have a name, in `look/space.rs`, such as `look::MARGIN`, the margin of a
  page. In the side bar, the mark, the entries, the repositories and what is at the bottom start on one vertical.
- **The glass of a button**, in `look/finish.rs`: a shade from its top to its bottom, with a light along its top, in a
  faint edge. The one of the main action is made of the colour of the action, `working` or `attention`, and the one of
  the others of `text` mixed into `ground`. Its corners are round.
- **The states** are the same everywhere: a veil of `text` under the pointer, or a lighter glass; a deeper one, or a
  dimmed row, while it is pressed; an edge in `working` and a halo of it around what the keyboard is on, and on a button
  filled with a colour, an edge in `text`; and half the opacity for what takes no press, where the main action takes the
  glass of the others. Each one comes in 150 ms. The tab of the panel that shows takes no veil, and the name of another
  one goes to `text` under the pointer. The item of a list that the arrow keys are on is on `selected`, whatever opened
  the list. The stations of the map alone differ: they take no veil, and the one that the keyboard is on has a ring in
  `working` around it, 2 points apart, which leaves its size as it is.
- **Light and dark**: what lights a control is the lightest colour of the theme, and what shades it the darkest, so that
  a button is lit from its top in a light theme too.
- **Larger texts**, as the user asks the system: the height of a button, of a count and of a badge is the least it has,
  and it grows with its label. The names of the map alone keep their size, as the map is laid out from it.
- **A long name** stays in its place: the trigger of a choice cuts it with `…`, and its list and the side bar put it on
  several lines, where the number of runs of a repository keeps its place.
- **What nsh draws by itself** takes the theme too. nsh's components, such as the quotations, the tables and the lists
  of a text, take their colours from nsh's tokens: `look::dress` gives each token a colour of the theme, at the root,
  with the families of the fonts, as nsh takes its tokens whole. It gives the scroll bars, thin and in `quiet`: one
  shows while what it is on scrolls, and while the mouse is where it is, which can drag it. The one of a column whose
  line the user pulls is 4 points from that line, as nsh's handle takes the mouse there. It has the code of a text all
  in `text`, as the changes of a run are. nsh lets no style reach two colours: the sign in the ring of an alert of a
  text, such as `[!NOTE]`, and the ground of the web page until the UI draws.

| For | nsh's component | In flow now |
| --- | --- | --- |
| the three columns | `resizable` | `h_resizable`, a `resizable_panel` each, at every width of the window, its handles dressed by `look::hairline`, `look::THUMB` and `look::thumb` |
| the menu | `tabs` | `tabs` and `tab`, dressed by `look::entry` |
| the repositories | `radio_group` | `radio_group` and `radio`, dressed by `look::filter` |
| a run, a way to a column, an action, `New run` | `button` | `button`, dressed by `look::row`, `look::way`, `look::action` and `look::quiet` |
| a file in the list of the changes | `button` | `button`, dressed by `look::file`, on `look::row` |
| the search, the token, the words of an answer, those of a new run | `input` | `input`, dressed by `look::field`, `look::lines` and `look::area` |
| the runs at once | `button` | two `button`, dressed by `look::step`, around flow's count, in the one field of `look::stepper`: `number_input` is a field that takes keys |
| a refusal of flow | `toast_stack` | `toast_stack` and `toast`, in `components/refusals.rs` |
| a station of the map, the state it shows | `button`, `popover` | `button` and `popover`, in `components/map.rs` |
| the place of the map | `scroll`, which zooms | `scroll`, in `components/map/place.rs` |
| the buttons of the map | `toolbar`, `button` | `toolbar`, dressed by `look::tools`, and three `button`, by `look::tool` |
| the first line of a column | `title_bar` | `title_bar`, dressed by `look::bar` |
| the panels of the open run | `dock_area` | `dock_area`, dressed by `look::dock`, `look::tab`, `look::close` and `look::dragged`, in `pages/run/dock.rs` |
| the button `Panels` | `menu` | `menu`, dressed by `look::opens`, `look::item` and `look::apart` |
| the options of a question, the workflow of a new run | `radio_group` | `radio_group` and `radio`, dressed by `look::option` |
| the repository of a new run | `select` | `select`, dressed by `look::choice`, its trigger framed as `look::field` |
| to stop or clean a run | `alert_dialog` | `dialog`, as an alert, in `components/confirm.rs`, on `look::scrim` and `look::card`: the platform draws `alert_dialog`, which takes no style |
| a text in Markdown | `text_view` | `text_view`, dressed by `look::markdown`, in `pages/run/story.rs` |
| the changes of a file | `diff_view` | `diff_view`, dressed by `look::diff`, `look::diff_inset` and `look::diff_head`, in `pages/run/changes/patch.rs` |
| a long patch, a long text of a point | `collapsible` | `collapsible`, in `components/folded.rs`, its button dressed by `look::fold` |
| the questions of a run, why it is paused | `collapsible` | `collapsible`, in `pages/run/waiting.rs`, on `look::waits`, its button dressed by `look::folds` |
| find a run or a command | `command` | not used: the search is an `input` above the list |

Where nsh has no component that fits, the UI draws its own views, and says why:

- **The list of the runs and its search** are an `input` above the rows, not nsh's `command`, which was read for them.
  A `command` is a palette, a field over a list of its own that scrolls apart and whose Return chooses and Escape
  cancels, and it gives one look to the heading of every section: `Waits for you` could not be in `attention` and the
  others in `quiet`. It is for a palette that finds a run or a command, which is not here yet.
- **The places** are a box for each place, `look::place`, filled for those taken: nsh's `progress` is one track that
  fills to a share, with no box for each place, and the text `N of M` beside the boxes says the count to a screen
  reader.
- **The dot** of a status and of the stream, `look::dot`, and **the badge** of the menu, `look::badge`, only mark:
  nsh has no badge and no status dot, and the text beside them says what they mark.
- **The map** is drawn on nsh's `canvas`, from what `flow_map::lay_out` gives: nsh has no component for a metro map.
  Its stations are nsh's buttons, and the state that a station shows is nsh's `popover`.
- **The titles and the texts** are nsh's `text`, in the roles of `look/text.rs`, and the rows of the workflows and of
  the settings are views over a line: none takes a press.

## The frame

The frame is one group of nsh's resizable panels, `h_resizable`, with three columns: the side bar, the runs, and the
last one, which is the open run, or the page of another section than `Runs`, with no column of the runs then. The three
panels are always there, and `columns::shows` says which ones show, for the room of the window, the section and the
column that the user is at: a panel that does not show is hidden, and not taken away. So the side bar keeps the keys as
the section changes, and the open run stays where it was scrolled as the window changes. nsh's `split_view`, which shows
one column at a time on a narrow window, is not used: its columns are given once, so a section with no column of the
runs would make them all again.

Each column fills the height, its first line on top, and scrolls on its own below it; the one of the open run does only
in a window too low for it, as its panels scroll. The user pulls the line between two of them:

| Column | To begin with | At least | At most |
| --- | --- | --- | --- |
| the side bar | 224 | 180 | 360 |
| the runs | 300 | 240 | 520 |
| the last one | what the others leave | 300 | |

- **The widths give way to the window.** `columns::fitted` works out the ones that show, and nsh gets those: the last
  column always has its 300 points. Where the widths chosen do not hold beside it, the runs give way first, down to 240,
  then the side bar, down to 180, and both have their own again as the window grows.
- **A line pulled stops where a column has no more to give.** What the side bar takes, it takes from the column beside
  it first: the runs, down to their least, then the last one. `columns::given` says what is kept of it: the width of the
  column whose line it is, and the one of the other column too if what shows would change without it. So runs that only
  gave way to a narrow window keep the width that the user chose for them.
- **The line** is a point in `line`, `look::hairline`, in the room that nsh leaves between two columns. Its thumb,
  `look::THUMB`, a pill in `quiet`, comes under the pointer, and is long and solid while the user pulls it or has the
  keys on it, where the left and the right arrow move it by 10 points. nsh gives one name to every line of a group:
  `Resize the columns`, and the value of each is the width of the column before it.
- **The widths are kept**, `layout::Widths`, in nsh's storage, under `widths`, beside the token: the one of the side
  bar, then the one of the runs, such as `224 300`, written as the user lets a line go. A window that changes writes
  nothing. Two widths that cannot be read, or that the user could not give, are as if there were none. A storage that
  refuses them is a warning in the log, and the widths hold until the UI closes.

**The first line of each column is the title bar of the window**, nsh's `title_bar`, dressed by `look::bar`:

- It holds the mark `flow` in the side bar, the search in the runs, and where the run is with its buttons in the open
  run, or the title of the page of another section. Where a window has no room for every column, the way to another one,
  `Menu` or `Runs`, comes first: above the mark and the search, above the title of a page, and in the place of where the
  run is on a compact window.
- It does not scroll with its column: the window moves by it, and nothing passes under the buttons of the window.
- Its lines are as high as a field, `look::bar_line`, with 10 points above and below, so the first ones of the columns
  are on one axis, in a page as in a window.
- The window hides the bar of the system, `app.rs`, and keeps its buttons, in the middle of that line, as it gives the
  system the height of a bar. Each bar steps aside of them by itself, where it meets them, at the left on macOS and at
  the right on Windows, and as the desktop says on Linux.
- A press between its controls moves the window, and the buttons and the field take theirs. So does the line between two
  columns, which is over their edges.
- In a browser and on a touch screen, it is a row like any other, at the same height.
- A page with no column, the one of the token, has an empty bar above it in a window, and nothing elsewhere.
- The title that the system shows of the window is the one of the app, `flow`.

- **The side bar**, on `well`, a pane of its own, `pages/side.rs`. From the top:
  - the mark `flow`, in its bar;
  - `New run`, a button filled with `working`, its `+` drawn as the icon of an entry, in `ground`: it opens the page
    that starts a run. That page is a section of the page too, but no entry of the menu: none is open then;
  - the menu, nsh's `tabs`, upright: an entry for each section of the page, which opens it, `Runs`, `Workflows`, then
    `Settings`. The section open is the user's own, `shell::At`, and the column of the runs shows while it is `Runs`.
    `Runs` has a badge in `attention`: how many runs wait for the user, whatever the repository chosen, while there are.
    An entry says its name in `quiet`, and once open, in `text`, on `selected`, after its icon, in the same ink: nsh's
    `svg`, a line along a path, in a box of 18 points, whose `currentColor` is the ink of the entry;
  - `Repositories`, nsh's `radio_group`, upright: `All`, then each repository of the runs with its number of runs, in
    the order of what shows of them. A repository shows by the last part of its name, such as `flow` for `4thlabs/flow`,
    unless another one of the runs ends with the same, and then both by their whole names. The one checked is the
    shell's own, and keeps its runs only, with the search: `All` gives them all back. Checking one opens the runs,
    whatever the section open. A repository that no run has any more is checked no more, and `All` is:
    a run of it that comes back does not bring it back. An option says its name in `quiet`, and once checked, in `text`,
    on `selected`;
  - at its bottom, over a line, in `quiet`: `Places`, then a box for each place, filled in `working` for each run that
    takes one, and `N of M`. Past 4 places, the boxes would not hold beside `Places`: `N of M` alone shows. A run at
    work or paused takes a place, and a run that asks or waits for its pull request takes none: `Status::takes_place`
    says it, the same rule that the engine follows. Nothing shows there until the UI knows the places. Then
    `Connection`, and a dot with `Live`, in `working`, `Connecting…` before the stream answers, or `Not live`, in
    `attention`, with why below it, in full.
- **The runs**: the search, then the runs of the repository checked. The search, `Find a run`, keeps the runs whose
  name, subject, title, repository or workflow holds its text, case ignored. The runs are in three groups, in this
  order. A group with no run is left out, and within a group the runs keep the order they come in. Once the stream is
  live and flow has no run, it says `No run yet.` A group has a small heading, `Waits for you` in `attention`, and the
  others in `quiet`.

  | Group | Status |
  | --- | --- |
  | Waits for you | `asking`, `paused`, `ready` |
  | Under way | `queued`, `working`, `waiting` |
  | Arrived | `ended`, `stopped` |

  Each run is a light row, nsh's `button`, in `pages/list/row.rs`, on no ground of its own, with no edge. First the
  mark of its status, with the dot of `look.rs` that marks the connection too, in the tone of the status, `runs::tone`,
  the one rule of its colour, which the heading of the open run and the map take too:

  | Status | Mark |
  | --- | --- |
  | `asking`, `paused`, `ready` | a ring in `attention` |
  | `working` | a dot in `working` |
  | `queued`, `waiting`, `ended`, `stopped` | a ring in `quiet` |

  Then what it is called, its title, else its subject, as a name. Below, in `quiet`, its name, and at the right for how
  long it is in its status, or, while it works, since it began the task of its state, from `since`: `now` under a
  minute, then `N min`, `N h` or `N d`, in whole units, counted again each minute. Then what it does, such as
  `Asks you a question`, `Paused: <why>` or `Ready to be merged: <link>`, in `attention` for a run that waits for the
  user, else in `quiet`. A screen reader hears its name and what it does. A press opens the run: its row takes the
  ground `selected`, rounded, where the others take a veil under the pointer.
- **The open run**: its heading, in `pages/run.rs`. First a small line in `quiet`, its repository and its subject, then
  its workflow, such as `4thlabs/flow #12, workflow review`, with the button `Panels` and what ends the run at its
  right: it goes to a second line beside them, and they stay where they are. On a compact window, the button `Runs` is
  beside them, and the small line is below. Then, as wide as the column, what the run is called, its title, else its
  subject, as the title of a page, and what it does and for how long, as its row counts it, such as `Asks you a
  question, for 6 min`, in the tone of its status, as its mark: `attention` while it waits, `working` while it works,
  and `quiet` otherwise. With no run open, it says `Open a run to see it here.` A run that leaves the list closes, and
  its story goes with it.
- **The map of the open run**: the map of the run's workflow, with the run on it, once the UI knows the workflow, in
  `pages/run/map.rs`. The map is made again only when the workflow of the open run changes or another run opens, and it
  never widens its panel. The map of a workflow alone, with no run, is the same component, with no train.
- **The panels of the open run**, in nsh's dock, `pages/run/dock.rs`, while a run is open: they take the whole width of
  the column, and all the height that the heading and the questions leave. [The panels of a run](#the-panels-of-a-run)
  says how the user lays them out, and what each one shows.
- **The workflows**, `pages/workflows.rs`: the title `Workflows`, then each workflow that flow lists, in rows over a
  line: its name, then what it is for, in `quiet`, then why flow refuses it, in full, in `attention`, when it does.
  `components/listed.rs` reads `GET /api/workflows` through the client as the page opens, once the stream is live, and
  again only when the stream comes back live: a change of a run reads nothing. Before flow answers, it says so in
  `quiet`, and when the read fails, why, in `attention`, above the list of the last read that worked, which nsh's
  `resource` keeps.
- **The start of a run**, `pages/start.rs`, which `New run` opens, in two columns as the workflows and the settings:
  below, in a section of its own. The run open stays the one open meanwhile: the entry `Runs` shows it again.
- **The settings**, `pages/settings.rs`: the title `Settings`, then each setting in a row over a line, its name and what
  it is in `quiet`, then what changes it. `Runs at once` is the count of flow between two buttons, `−` and `+`, as
  `− 4 +`, in the frame of one field, with a line in `line` beside each button, and nothing to type. The count is
  `store::parallel().count` alone, as the stream brings it, or the answer of flow to a press. A read of the count that a
  press crosses may be from before it: it is left out, and flow is read again once the press has ended, be it taken,
  refused or left with no answer. A press gives flow the next count, from the one that flow has, with `set_parallel`: 0
  at least, and 16 at most, unless flow has more already, which `−` alone leaves. While flow's count is not the one of
  the settings, a button `Back to <default>` gives none, which `set_parallel` takes as the count of the settings. The
  three take nothing while a call is on its way, the page closed and open again too, nor while the stream is not live;
  before flow answers, the count says it is known once the stream is live. `The token` says that the page keeps it, and
  a button `Forget the token` forgets it from nsh's storage, so that the page asks for it again. A window launched with
  its client has no token of its own, and shows no `The token`.
- **A refusal of flow**, when a call of the user fails, shows in nsh's `toast_stack`, at the bottom right, as flow says
  it, in a panel in an edge of `attention`, 360 points wide, or less on a narrower window, which keeps the same space on
  its two sides, until its button `Dismiss`, a swipe or Escape takes it away. A refused token asks for another one
  instead. `components/refusals.rs` shows them, and `act.rs` calls flow, under the owner of the shell, so that a call
  outlives the part that made it.
- **On a compact window**, narrower than 600 points, as nsh's `horizontal_size_class` says, one column shows at a time,
  as wide as the window, with no line to pull. The shell keeps which one, `columns::Column`: the runs first. A press on
  a run shows the open run alone, and a button `Runs`, at its top, goes back to the runs. A button `Menu`, at the top of
  the runs, and at the top of the page of another section, which shows alone, shows the side bar, where a press on `New
  run` or on an entry of the menu opens its section and shows it. nsh's tab sends its press for the entry already open
  too, which is the way back to the runs, and for the entry that an arrow key moves the focus to: an arrow key in the
  menu opens the next section, as a tab opens its panel, and the button `Menu` is the way back. A radio has no press of
  its own, and checks as an arrow key moves the focus: checking a repository opens the runs, and keeps the side bar.
- **Between 600 and 900 points**, three columns do not hold: `Runs` shows the runs and the open run. A button `Menu`, at
  the top of the runs, shows the side bar in their place, as wide as them, so that the open run stays as it is: the line
  then gives the width of the runs. An entry of the menu, `New run` or a press that checks another repository closes it.
  With nothing chosen, the button `Runs` at its top, the entry `Runs` and Escape go back to the runs; nsh gives Escape
  to what is above first, such as a dialog. From `Menu` and from `Runs`, a key goes on from one button to the other. An
  arrow key in the repositories keeps the side bar, from the page of another section too, and so does a press on the
  repository already checked, which a radio does not report. It closes as the window gets room for three columns, and a
  side bar shown alone on a compact window does not come there as the window widens. The other sections keep the side
  bar beside their page, where a press on a repository shows its runs.
- **From 900 points**, `columns::room` has room for the three.
- **On a compact window while the stream is not live**, the column that shows says it at its top, the runs, the run open
  and the page of each other section, as the side bar does at its bottom, with the same view, `components/stream.rs`:
  `Connecting…`, or `Not live`, with why below it, in full. Once the stream is live, nothing shows there. Between 600
  and 900 points, the runs alone say it, while the side bar does not show. Elsewhere the side bar alone says it.
- **While the stream is lost**, the runs stay, and a run can still be opened, which only reads.

## The open run

Below its heading, the parts of the open run come in this order, each in a file of its own in `pages/run/`: its
questions or why it is paused, then its panels, which have [a section of their own](#the-panels-of-a-run). On the first
line of the heading are the button `Panels`, and what ends the run.

What waits for the user, the questions or the pause, folds into one line, `waiting.rs`, which still says it in
`attention`: what the question asks, or how many there are, and why the run is paused. It shows whole at first, and is
kept folded or not, as what the user replies is, while another section or another run is open. It takes half of the
height of the window at most, past which it scrolls on its own.

- **What ends it**, `end.rs`: `Stop` for a run that goes on, `Clean` for one that is over, an arrival, as the list
  groups it. Each is a quiet button that asks once more, in a dialog, then calls flow. `Stop` says that the run and its
  agents stop for good, and that its branch, its worktree and its pull request stay, then calls the route `stop`.
  `Clean` says first what it removes, as the route `clean` does it: the worktree of the run, by its path, if flow made
  it, without force, so that one with changes in no commit stays, and the run with it; the run leaves every list, and
  its journal is kept. Then it calls the route `clean`. Nothing shows while flow has not shown the run. It shows afresh
  only for another run, or when the run goes from `Stop` to `Clean`, so that an action on its way stays so while the run
  changes.

  The dialog, `components/confirm.rs`, is nsh's, above everything: a card on the ground `panel`, 420 points wide and 90 %
  of the window at most, over a ground made of `well`, which dims the page. It says what it asks, what the action does,
  then has two quiet buttons: the one that does nothing, and the one of the action. None has the focus as it opens, so
  that a Return too many chooses nothing. Escape chooses nothing either, and a press beside the card does not close it.
  The button that asked keeps its name meanwhile, and gets the focus back if the keyboard was on it. It says `Stopping…`
  or `Cleaning…` once the action is chosen.
- **Its questions**, `question.rs`, above everything else, while the run asks: the points `question` of its last report,
  in their order, each in full, never cut. One question is the title of its panel, and several have a title each, under
  how many they are. A question shows what it asks, its `detail` in `quiet`, then its `options`, nsh's `radio_group`:
  each after a ring, where an option chosen is checked, its ring and its edge in `attention`, and fills nothing in. Then
  a field, `Or in your own words`. One button, `Send the answer`, beside the last field, sends the answers of all the
  questions together. It takes a press only once each question has its answer.

  The answer to a question is the words typed, unless they are only blanks, else the option chosen. One question sends
  its answer as it is. Several send, in order, each question, a line break and its answer, with a blank line between
  two. The button sends them by the route `say`, then says `The answer is sent`; after a refusal, the answer stays to
  send again. The panel is `look::waits`, and the button is filled with `attention`. Each time the run asks, even the
  same questions again, they show afresh, with nothing given yet. What the user replies stays while another section or
  another run is open, and so does what the button says. An answer that flow did not take goes to the words for the
  agent too, as flow may pause the run for it.
- **Why it is paused**, `paused.rs`, at the same rank, while the run is paused: `why`, in full, never cut, in the same
  panel as a question. A button filled with `working`, `Restart its task`, calls the route `restart` with no state and
  no words: the task starts again, or the run goes on from its report when the task was done. When it does not start,
  the run is still paused, and the button takes a press again. A field, `Words for its agent`, and its quiet button
  `Send to its agent`, send the words typed to the agent by the route `say`, while it is there: when it is not, flow
  refuses, and the refusal is the toast. The words are those of the run: they stay while another section or another run
  is open, and a new pause shows those that were not sent. When an answer fails, it is put there, unless the user typed
  other words: a run that flow pauses for an answer that it cannot deliver shows it, though flow takes it only once its
  task has restarted. They go once flow takes them, as the user empties the field, or, for an answer that failed, once
  flow takes another one. What the user typed and never sent stays, whatever else flow takes. The field is
  `look::lines`, which grows, as an answer to several questions has several lines; Return sends it. What the buttons say
  is of the pause: another one shows them afresh.

Each button of an action takes a press only while the UI has its caller and the stream is live. Then it says that it is
sent, until the stream moves the run: its answer changes nothing that is shown. A refusal is a toast, as flow says it,
and the button takes a press again; a refused token asks for another one. When the stream is lost while the user chooses
in the dialog, nothing is sent, and a toast says so.

The UI reads the run open by the route `show` as it opens, again at each change of it, and again each time it reads
everything. Only a change that the stream tells counts for the panels that read flow on their own: the reads of the run
open make them read nothing again. The task of the stream makes every read, one at a time, so that no answer overtakes a
newer one, and it alone says where the stream is. The store keeps what flow shows of the run open alone: a late answer
for another run shows nothing, and what was shown of a run goes as another one opens, so that a run opened again shows
no old question while it is read.

## The panels of a run

The panels are in nsh's `dock_area`, each behind a tab, in groups that the user arranges: `Map`, `Story`, `Changes`,
`Findings` and `Details`. `panels.rs` says what they are, with no view, and `pages/run/dock.rs` places them.

- **The first layout** has the map on top, alone in its group, 300 points high, and below it a group of the others,
  which shows the story.
- **The user lays them out.** They pull a tab to another place of its row, to another group, or to an edge of a group,
  which it splits; a place in `working` says where it would go. They pull the line between two groups, which looks as
  the one of two columns. On a touch screen, a long press takes a tab.
- **They close a panel and open it again.** A group has one cross, `Close Story`, at the end of its row of tabs, which
  closes the panel that shows. It stays there as the tabs scroll, and no tab holds it: a tab is its name alone, and none
  moves as another one shows. The button `Panels` opens a menu: each panel, with a mark while it is open, which a press
  closes or opens. The map comes back on top, in a group of its own, and another panel in the group that has one of the
  four others, else in the first group; it shows at once. The last panel open stays: its group has no cross, and its row
  in the menu takes no press. `Reset the layout` gives back the first layout, and the first widths of the columns.
- **With the keyboard**, Tab goes from a tab to the next one, then to the cross: the arrow keys do nothing in the tabs
  of nsh's dock. Once a key has closed a panel, the keys go on from the cross of the same group, or from the button
  `Panels` when the group has none left.
- **The heights that show** are those that the user gave, as long as the dock has the room, and `panels/room.rs` cuts
  them where it has not, as in a lower window or under a question: a group with a height leaves 160 points to the last
  one of its column, or half of the dock where it has less than 320. The same goes for groups side by side. The sizes
  that the user chose stay the ones kept, and come back with the room. Where the user pulls a line then, its column
  keeps what they see, and the other columns keep the sizes chosen. The last group of a column, or of a row, has no
  size, in what shows and in what is kept: it takes what the others leave. nsh gives it one as a line is pulled, and
  would share that one, not its room, when a panel is dropped beside it.
- **The layout is the one of every run.** Another run keeps the dock and the tabs that show, and each panel begins at
  its top.
- **The layout is kept**, in nsh's storage, under `panels`, as the JSON that nsh makes of it, written as the user lets a
  tab or a line go. `layout.rs` reads it again. What is no such JSON, names a panel that flow does not know, has no
  panel that shows, or has a size that is no number, is negative or is over 10,000 points, is as if there were none: the
  UI begins with the first layout. nsh writes 0 for a group that takes what the others leave.
- **In less than 600 points**, the dock takes its compact form, by itself: every panel in one row of tabs, which
  scrolls, and one panel shows. The layout is not lost: its groups come back with the room. nsh shows the first panel
  then, the map, until the user presses another tab.
- **The chat** has its place, in the dock at the right, 320 points wide, and no screen: its panel is not visible for
  nsh, so that it takes no room, and shows neither as a tab nor in the menu. No tab goes there. A layout kept without it
  gets it again.

The dock has 240 points of height at least: in a window too low for it, the column scrolls.

nsh draws a panel again as it goes to another group, and as the dock takes its other form: its regions, such as a
`dynamic` or an `each`, are made anew, and its views scroll from their top. So what must stay is in none of them:
`dock::Shown` holds, for each panel and each run, what it reads of flow, what the user saw open, `components::Opened`,
and where it is scrolled, where it goes back, or what they did with the map, `components::Viewed`. A patch or a text
that showed whole is among what they saw open: one that grew long since does not fold as it is drawn again.

The stream feeds the story, as it reads the run open: [The story](#the-story) says how. `Changes` and `Findings` read
flow on their own, beside what the stream feeds, by `pages/run/read.rs`, while someone can see them: as the panel shows,
then again at each change of its run that the stream tells, a report, a state or a status, which `store::told` counts.
Such a panel follows the reads that come after the first: what the user opened in it stays open, at its place. A read
that fails keeps what the last one gave, with why above it in `attention`, such as the 409 of a run with no worktree,
until one works. A 401 forgets the token, as every other read does.

When no one can see it, such a panel reads nothing of flow, and flow calls no git for it. nsh places every panel, those
behind the one that shows too, and its event `on_panel_active_change` says which one is in front in each group, not
which group shows on a compact window. So the panel goes by its own size: one that is hidden has none. Neither does it
read while a compact window shows another column, as the one of the run is hidden, nor while nsh's `lifecycle()` is
`Background`: the page is in a hidden tab of the browser, or the window is minimized. A window that only lost the focus
still shows, and reads. The shell says both in one value, `is_seen`, that goes down to the read, whose source is then
none: that holds for a change that the stream tells as for a wait, and drops the read on its way. The view stays, with
what the user opened in it, and reads at once when it is seen again.

### The story

The panel `Story` shows the entries of the journal of the run, the newest first, each on a line of the story, a dot in
`working` on a line in `line`.

- **An entry**: who it is from, `You` for the user's words, `flow` for the report of a task that no agent does, else
  the agent as flow names it, and when, in `quiet`: its hour, with its day when it is not today, and its year when it
  is not this year, in UTC, which it says, as nsh gives the UI no local time. Under them, what it is: the task of a
  report and how it ended, or the agent that the user's words went to, the state that a restart sent the run to, or a
  conversation lost.
- **Its text**: the summary of a report is Markdown, nsh-base's `text_view` in the look of `look.rs`, which loads
  nothing: an image is its alt text, and HTML shows as text. A press on a link of the web or of a mail, `http`, `https`
  or `mailto`, opens it outside the UI, and on any other does nothing. A `$` is a `$`, as an agent writes `$HOME` for a
  shell, and no formula. Its code is on `well`, in Overpass Mono, with no letters joined, as in a patch, and its links
  are in `working`. The user's words and why a conversation was lost show as they were written, each line on its
  own, as an answer puts each question on a line of its own, by `look::words` at the size and the line of a paragraph of
  Markdown: `runs::in_markdown` says which is which.
- **A long text**: over 600 characters or 8 lines it is folded, cut at the end of a line that keeps half of what fits at
  least, else of a word, with `…` in the place of a final `.`, `,`, `;` or `:`, and its button `Show all` shows it
  whole, then `Show less`. It is the story's own fold, which shows a beginning, where the one of the findings hides a
  text whole.
- **Its points**: the points of a report, each its kind, then each of its keys that holds something, and what it holds,
  a list on one line, for any kind.
- **Older entries**, a button under the story while the journal has older entries than those read, reads the twenty
  before them, while the UI has its reader and the stream is live. A failure is a toast, as a refusal of flow.
- **What it reads**: not by `pages/run/read.rs`, which loads the whole again at each change, where the story adds the
  entries after the last one that it has. The task of the stream reads them, in `live.rs`, and the store keeps them.
  Each time it reads the run open, the task reads its story too, by the route `journal`, part by part, as flow gives 32
  KiB at a time. For a run of which nothing is read yet, it reads the index, to find the last entry, then the twenty
  last entries whole; then, those after the last one read. `Older entries` asks the task through `live::Reader`, the
  channel by which it learns which run is open, so that every read stays in that task. The store keeps the entries read
  for the run open alone, in order, each once, while it is in the list. A story that does not read is a toast, as a
  refusal of flow, said once for a run until it reads again, and the stream stays live.

### The changes

The panel `Changes` shows what the branch of the run changes against main, as `GET /api/runs/{run}/changes` gives it, on
`well`. flow reads it from git, in the worktree of the run, from the commit where the branch left `origin/HEAD`, or
`origin/main` when the repository has no `origin/HEAD`, or one that names a branch that is gone.

- **The files**, on the left, each a `look::file`, on the row of the list of the runs, `look::row`: its path, then its
  counts in `quiet`, `+N −M`, each left out when it is 0. A press opens a file, whose row takes the ground `selected`.
  The first one is open at first. The file open stays open while the branch changes it, whether the user pressed it or
  not: a new file that comes before it does not take its place. Once the branch changes it no more, the first one opens.
  A file that the worktree also changes in no commit says `Not committed` under its path. The paths that only the
  worktree changes come below the files, under `Not committed`. When flow left files out of its answer, the list ends
  with `And at least N more files.`, even when the answer holds none of them. A branch that changes nothing, with none
  left out, says `No change against main yet.`
- **The file open**, on the right: its patch in nsh's `diff_view`, one column, in Overpass Mono, its lines added on
  `added` and its lines removed on `removed`, `+` and `−` before them, its line numbers in `quiet`. nsh's syntax colours
  and its own tints are off: every colour is flow's. It is as tall as its lines, and at most as the window, in which a
  longer one scrolls. No letters are joined in it, as Overpass Mono would join `fi` or `->` into one sign of one
  column: each character takes its own.
  - A binary file says `A binary file: no lines to show.`
  - A file that flow folded, with no patch, says `Too large to show: +N −M.`
  - A file with no line changed, a rename with no edit, a change of mode alone or a file added empty, says
    `No line changes.`, with a patch or with none, as past the bound of the patches.
  - A patch of more than 400 lines added and removed opens folded, under a button that says `+N −M: press to show it.`
- **What stays when it is read again**: the pane of the file open is made again only when another file opens, or when
  it shows something else, such as a file now too large. The same `diff_view` follows its patch, and nsh keeps where it
  is scrolled: an answer that leaves the file alone moves nothing, and one that changes it gives the new patch at the
  same offset, as far as it goes. A patch that the user unfolded stays so, and one that grows past 400 lines while it
  shows does not fold.
- **In a panel narrower than 600 points** the files come above the file.

The route bounds its answer, as it travels whole and the UI parses all of it: 500 entries at most in each list, a
binary file named only, a file over 64 KiB of patch or 2,000 lines folded with its counts, and 1 MiB of patches in all.
[The tools](server.md#the-tools-and-the-routes) says why.

The stream does not say when an agent commits, which it does during its turn, with no report: so while the run is at
work, the panel reads the changes again every 10 seconds too, as long as someone can see it, unless a read is still
under way: a new read would drop it, and one longer than the wait would never end.

### The findings

The panel `Findings` shows each kind of point that the workflow of the run declares, in the order of their names, with
what the reports of the run told of it. It names no kind and no key: a workflow with other kinds shows them the same.

- **A kind**: its name, then what it is in `quiet`, then its points, with a line in `line` under each one, or
  `None yet.` when no report told one.
- **A point**: at the left, when it has any, the values of its keys of the form `high | low`, the first value of its key
  in `attention`, the second in `text`, the others in `quiet`. Then, as one text, its id in `quiet`, the value of its
  key of the form `id`, such as `F6`, its first required text, and the ids that its keys `ref` and `refs` name, in
  `quiet`. Then its other texts in `quiet`, each after the name of its key, the required ones first, and what became of
  it, in `quiet` too. Each text wraps within its column, a path or a word longer than it too. A text of more than 280
  characters opens folded, under a small button in `quiet` that says `<key>: press to show it.` On a narrow screen the
  levels come above the text.
- **Its rule**, `points::fold`, with no view. Only a finished report counts, `done` or `nothing_to_do`, as only its
  points are in the memory of the run, by the same rule, `Outcome::is_finished`. A kind with a key of the form `id`
  shows each point once, by its id, at the place it was first told, as the last report that told it gives it: a point
  found again. A kind with none shows each of its points. What became of a point with an id is each point of a report
  after the last one that told it whose key `ref <kind>` or `refs <kind>` names it, as its kind, then its first
  required text: a point found again is open again, and what came before it no longer says what became of it.
- **What it reads**: the workflow, `GET /api/workflows/{workflow}`, then the journal of the run, part by part until its
  `next` is none, with the kinds of the workflow as `points`: only the reports that hold one of them, with those points
  only. It does not take the workflow of the store, which is read again only once it cannot show the run, and may lack
  a kind that its file now declares. The points change only by a report, which the stream tells: no poll.
- **What stays when it is read again**: a point is kept by its kind and its id, or its place when it has none, so a text
  that the user unfolded stays so.

### The details

The panel `Details`, `details.rs`, says what flow knows of the run, a name in `quiet` and a value on each line, which
the user can select: its name, its repository, its subject, its workflow, its state, its pull request once it is ready,
its worktree, and the folder of its journal. What the run has none of has no line.

## The start of a run

The page that starts a run, `pages/start.rs`, is titled `New run`, and its fields are those of `NewRun`:

- **`Repository`**: nsh's `select`, drawn by `look::choice`, on the repositories of the runs known, each once, in order,
  then `Another repository`, which shows a field to write it in. With no run known, there is only the field, which stays
  once the user writes in it, when a run comes meanwhile.
- **`Issue or short name`**: the subject, such as `#12`, which names the run.
- **`Title`**: what the lists call the run, such as the title of its issue. Left empty, there is none, and they show the
  subject. flow says how long it may be: its refusal shows as it is.
- **`Workflow`**: each workflow that flow lists, an option of a `radio_group`, and below, what the one chosen is for.
  `components/listed.rs` reads them, as for the page of the workflows, and says when they could not be read. A workflow
  that flow refuses takes no press, and says why.
- **`What to do`**: the brief, a field of several lines, `look::area`. Left empty, the brief is the subject, `Leave it
  empty to take the issue as it is`.

`runs::new_run` makes the run from what is typed: each word with no blank around it, the subject as the brief left
empty, no title when it is left empty, and no run while the workflow, the repository or the subject is missing. `Start
the run`, filled with `working`, calls the route `start` through the caller, as any action: it takes a press only once
the form gives a run. Once flow takes it, `runs::forget_started` empties the subject, the title and the brief that still
hold what was sent, so that what the user typed meanwhile stays, the choices stay for another run, and the button says
`The run is started` until something is typed again. When the user typed another run while the call was on its way, the
button takes a press for it at once. What is typed, `start::Draft`, and where the call is, `start::form`, which the
shell makes, stay while another section is open. The run comes in the list by the stream, as any other: the page stays
open.

## The token and the stream

A page that the program `flow` did not launch asks for the token first: a field, `The token`, and a button,
`Give the token`. The page keeps it in nsh's storage, under `token`: on the web, the browser's `localStorage`, under the
prefix of the app's id, `nsh:io.github.fourthlabs.flow:`; on a desktop, the app's `storage.json`, in its data folder.
A token that is not written as one, letters, digits, `-._~+/`, and `=` at its end, is refused at once, as the client
would not send it. When flow answers 401, the UI forgets the token and asks again, with why under the field, in
`attention`. The settings forget it, as the user asks. A window that `flow window` launches has its client, and its
token, and never asks.

Then the UI calls flow, at the address it was built with, `FLOW_URL`, else at the origin of its page. It reads the theme
first: until flow answers, the frame is drawn with `Theme::default()`, and its side bar says why, as it calls again each
second. Where the user is then, the section and the column open, and the run that they type stay as flow answers: the
root makes them, `shell::At`, with the widths of the columns, and gives them to the shell drawn before and to the one
drawn after. A call does not outlive its shell. Once it has, the UI follows the stream of the runs, `/api/events`. At
each connection it reads the places, the runs and the run open again, then it is live. A change of a run reads that run,
which leaves the list when flow no longer has it. A change of the places reads them. A read that fails reads everything
again.

The map of a run needs its workflow, `GET /api/workflows/{workflow}`, as its files may have changed. Each time the UI
reads all the runs, it reads again each workflow that they follow. A run read alone has its workflow read when the UI
lacks it, or has one that cannot show the run: the state of the run is none of its states, or the task that the run
asked is none that the task of that state may ask. A workflow that cannot be read is left as it was: a run whose
workflow the UI never read has no map, and neither the line of the stream nor the runs change.

## The window

`flow window` shows the same UI in a window, through nsh's runner of the system, in `src/server/src/window.rs`. It is
in a build with the feature `window` of `flow-server`, which links `flow-ui` and nsh's platform crates, GTK 4 on Linux:
`flow serve` links none of them. A build without it says how to build it, before it starts anything. Before the window
opens, `flow_ui::launched_with` gives the UI its client, so it never asks for a token:

- **On its own flow**, `flow window <settings>`: `Flow::open` takes the runs of the settings, and their lock, as
  `flow serve` does. `Flow::local` serves the routes of the UI in the process, with quoll's `in_process_on`, on the
  runtime of flow, behind a token that it makes at each start; the window calls them with no port. flow serves its
  addresses too, for the agents, until the window is closed: then it stops as on Ctrl-C, and closes its runs. Ctrl-C
  and `SIGTERM` stop it too, as they stop `flow serve`: it closes its runs, and the window goes with it.
- **On another flow**, `flow window --server <url>`: the client of that address, with the token from the file of
  `--token-file`, else from the variable `FLOW_TOKEN`. It holds no runs and opens no address. A refused token, or a
  flow that does not answer, is said at the bottom of the side bar, and the window calls again.

## The map

The map draws what `flow_map::lay_out` gives. The UI measures each text first, in the font of the UI, and lays the
map out again once the font is registered.

- **Its states are stations**: a pill in `text`, 32 px high, with its name in `ground`, 16 px at the weight 800.
- **Its ways out are lines** with round corners, the ways back too, in `track`, 7 px wide.
- **The tasks that a state may ask are stops** on the left of its station: a box in `panel`, 30 px high, with an inner
  edge in `edge` and its name in `quiet`, 14 px at the weight 700. A dotted line in `edge`, 2.5 px wide, ties it to its
  station.
- **It fits its place at first**: the whole map, in the middle, as large as the place takes, and its full size at most.
  The margin of 24 points that flow-map leaves around the stations is the one of the place too. When its smallest text
  would be under 9 points, which is a scale of 0.65, the map stops at that scale and has the station of the run in its
  middle, or the first one with no run, as far as it goes with no empty space at an edge. It follows the run to its next
  station.
- **The user zooms it and moves it**, from the whole map to twice its full size. Three buttons are over its corner at
  the bottom right: `Zoom out`, `Zoom in`, a quarter larger each time around the middle, and `Fit the map`. Each one is
  off while it would do nothing. With the fingers, a pinch and a drag. With the mouse, a pull of the map, whose cursor
  says that it takes one, the wheel, and the wheel with Ctrl or Cmd, as a pinch on a touchpad, which zooms around the
  pointer. A pull that begins on a station does not open it. A station that Tab reaches comes into view.
- **Once moved or zoomed, it stays there**: neither the run nor a panel of another size takes it elsewhere, and the same
  point stays in the middle of the panel. `Fit the map` shows the whole map, which stays whole as its panel changes,
  even where its texts are too small. Another run, and the next UI, begin again.
- **The train is the run on the map**: a halo around the station of its state, 8 px beyond it on each side, in the
  tone of what the run does at 0.32 opacity. The tone is `working` while the run works, `attention` while it waits for
  the user, asking, paused or ready, and `quiet` otherwise. The station of the run takes the tone as its ground, its
  name in `ground`. While the run works, the train rings: a ring in `working` at 0.5 opacity, whose sides grow 18 px
  beyond the halo as it fades, in 1.8 s, over and over. When the state changes, it slides to the next station in 800 ms.
- **The stop of the task asked is lit** while the run works: a run says in `asked` the task that the agent of its state
  asked, until the answer. The stop of that task at the station of the run takes `working` as its ground and its
  edge, its name in `ground`, and its tie is a wire over the dotted line, in `working`, 4 px wide, dashed, whose dashes
  flow toward the station.
- **With less motion**, as the user asks the system, the train is at its station at once, nothing rings, and the wire
  stays still.
- **A press on a station shows its state**, in a popover of nsh-base beside the station, which is a button named by its
  state: its task and its agent, with how the agent runs, or that the state ends the run; its ways out, in the order
  they are tried, each with its guard whole in Overpass Mono, or `otherwise`; and the tasks that its task may ask, with
  how many times and what each is for. It is a `look::panel`, over the page, its text in `text` and `quiet`. One state
  is shown at a time, and the map keeps which: a second press on its station, Escape, or a press outside it closes it,
  and so does a move of the map that takes the whole station out of view. A map that is hidden keeps it. On a desktop, a
  press on another station shows that one; on a touch screen, it only closes the one shown. At any scale of the map, the
  state has its own size, in the window, and a finger reaches 44 points of a station, or half of what parts it from the
  next one.
- **A screen reader reads it in words**, the words that `lay_out` gives, then where the run is: `<name> is at <state>,
  <what it does>`, and `, with <task>` while a stop is lit. The drawing is one image with them as its label. The
  stops and the train are hidden from it, as the words say them.
- **A workflow that cannot be laid out** shows why, in `quiet`, in place of its map.

The place of the map is nsh's `scroll`, which zooms its content: it takes the pinch, the drag of the fingers, the wheel
and its glide, draws the texts and the lines at the scale on the screen, and is told where to go by `zoom_to`.
`components/map/place.rs` adds what it lacks:

- nsh takes the limits of a zoom as the view is made, and the smallest one is the whole map, which follows the panel. A
  map that the user makes smaller than that is taken back: at once with the wheel, and as the fingers lift.
- No mouse moves the content of a scroll view: a pull claims the pointer once it is more than 10 points from where it
  went down, and scrolls the view. It is where nsh ends the press on what is under it, so that the mouse presses a
  station or pulls the map, and never both.
- nsh places what goes beside a view without the space that a scroll view leaves around a smaller content. So the state
  of a station goes beside a view over that station, out of the scroll view, which draws nothing.
- The view says where it is, and not who moved it. flow knows its own moves, from where it asks for one until the map is
  there: any other move is the user's, and stays. So a pinch, the arrow keys, a screen reader and the search of a
  browser all count, with no list of them. A gesture on the way may take the map elsewhere, and then the map is the
  user's from there. When the map still gets to where flow takes it, as after a tap, it goes on with its run. A panel of
  another size is a move of flow.

`components/map/sight.rs` computes the scale and the point in the middle, with no view. What the user holds and the
station whose state is open are in `components::Viewed`, made once for a run and its panel.

## The theme

Every colour of the UI has a name. A component reads a colour by its name, and never writes one. flow's theme is
`Theme::default()`, in `flow-api`:

| Name | Value | What it is for |
| --- | --- | --- |
| `ground` | `#17181b` | behind everything |
| `well` | `#101113` | the terminal and the changes |
| `panel` | `#1f2024` | a refusal, a question, the list of a choice |
| `selected` | `#33353b` | the run, the file and the entry open, the repository checked |
| `line` | `#33353b` | what separates two parts |
| `edge` | `#5b5e68` | the edge of a field, its ground as a veil, and the ring of an option |
| `text` | `#f4f2ee` | the text, and a station |
| `quiet` | `#b9bac0` | the second text |
| `track` | `#4c4f59` | the lines of the map |
| `working` | `#86c8ff` | what works |
| `attention` | `#ff7a5c` | what waits for the user |
| `added` | `#17324a` | a line that a change adds |
| `removed` | `#46211a` | a line that a change removes |

A `theme.toml` gives the colours to change, each under its name. Each name may be left out, and takes flow's value:

```toml
attention = "#ffd24a"
```

A colour is written `#rrggbb`. `flow_core::theme::read` reads the file. It refuses a wrong colour, a value that is no
text and an unknown name, each with its name and its line, and gives every problem of the file at once.

The key `theme` of the settings names the file. flow reads it at its start, and does not start when it is wrong. The
route `GET /api/theme` gives it, behind the token: the UI draws with flow's theme until it has read it.

- **`attention` is an outline, a button, a station or a text, never the ground of a panel.**
- **What can be worked out is not a name**: the halo of a station, the glass of a button and its edge, a veil under the
  pointer.
- **Every text reaches a contrast of 4.5:1 on flow's theme**: `text`, `quiet`, `working` and `attention`, on `ground`,
  `well`, `panel`, `selected`, `added` and `removed`. A test of `flow-api` checks it, by WCAG's relative luminance.

## Work on it

```
src/ui/
  nsh.json            the app for nsh: its name, its id, its root `App`, dark, and no version
  fonts/              Inter and Overpass Mono, and their licences
  nsh-LICENSE-APACHE  the licence of nsh, for the styles of `look/`
  src/lib.rs          the crate: its modules, and the components that nsh describes
  src/app.rs          the root: the theme, the fonts, the clock, and the window `main`, which shows the page of the
                      token, or the shell once flow has answered, with the caller of its parts
  src/act.rs          what the parts call flow with, beside the stream: the client, and the calls of the user
  src/address.rs      where the UI calls flow: the client a window was launched with, `FLOW_URL`, or its page
  src/token.rs        the token, in nsh's storage, why it was refused, and its forgetting
  src/live.rs         what feeds the store: the call that waits for flow, then the stream of the runs, the run open
                      and its story, and the workflows they follow
  src/clock.rs        the time that the age of a run and the time of an entry count to, moved on each minute
  src/kept.rs         what the user does about each thing of a run, kept while another section or another run is open
  src/layout.rs       how the user laid out the window, in nsh's storage: the widths of the columns, and the panels of
                      the open run
  src/panels.rs       the panels of the open run, with no view: their names, their first layout, and where a closed one
                      comes back; in `panels/`, `room.rs`, the sizes that the room of the dock leaves them
  src/columns.rs      the columns, with no view: which ones show in the room of the window, and the widths they take
  src/shell.rs        the shell, with no logic of a page: nsh's resizable panels, one for each column
  src/pages/          the panes, one file each: `side.rs`, the side bar, with its places in `side/`; `list.rs`, the runs
                      in their groups, with the row of a run in `list/`; `run.rs`, the open run; `workflows.rs`, the
                      workflows; `settings.rs`, the settings; `start.rs`, the page that starts a run; `token.rs`, the
                      page that asks for the token
  src/components/     what two places share: the search, the workflows that flow lists, the refusals of flow, what is
                      asked once more before an action, a region that folds, the map of a workflow, and the state of
                      the stream
  src/components/map/ the map: `look.rs`, the font and the padding of its texts, which measure their boxes,
                      and the colours and the corners of its parts;
                      `geometry.rs`, the one place that converts flow-map's points, sizes and boxes to nsh's;
                      `drawing.rs`, its lines, its ties and the wire on canvases; `panel.rs`, what a press on a
                      station shows; `place.rs`, where it is zoomed and moved, and its buttons; `sight.rs`, what a
                      place shows of it, with no view
  src/pages/run/      the parts of the open run under its heading: `end.rs`, what ends it; `question.rs`, its
                      questions; `paused.rs`, why it is paused; `waiting.rs`, the panel of both, which folds;
                      `dock.rs`, its panels and the button that opens them; `map.rs`, the map of its workflow;
                      `story.rs`, its story; `read.rs`, what the panels read of the run, and how they follow it;
                      `changes.rs`, its changes, with the patch of a file in `changes/`; `findings.rs`, its findings;
                      `details.rs`, its details
  src/look.rs         the look of nsh's components, each written once from the theme, in `look/`: `sizes.rs`, the two
                      sizes; `finish.rs`, the glass, the veil, the ring and the shadow; then `bar.rs`, `button.rs`,
                      `field.rs`, `choice.rs`, `row.rs`, `dock.rs`, `menu.rs`, `text.rs`, `surface.rs`, `overlay.rs`,
                      `handle.rs`, `space.rs`, `icon.rs` and `diff.rs`; `dress.rs`, what nsh draws by itself
  src/runs.rs         the rules on the runs, with no view: the groups, the search, the repositories and what shows of
                      them, the runs that wait, the places taken, what a run is called, what its row says, its age,
                      the tone of a run, the task asked that the map lights, whether a workflow can show a run, what
                      the changes of a file count, the questions of a run and their answer, what cleaning it removes,
                      what its story says of an entry: who, when, what it is, and its beginning, and the run that the
                      user starts
  src/points.rs       the rules on the points of a run, with no view: what the panel of the findings shows of each kind,
                      and what a value of a point says as one text
  src/store.rs        what the stream feeds, the runs, how many changes of each one it told, their workflows, the run
                      open, what flow shows of it, and the entries of its journal read, read and changed through its
                      functions
  src/theme.rs        `colour`, which reads a colour of the theme by its name
  src/fonts.rs        the fonts, registered as the UI starts
  src/scene.rs        what the tests mount: made-up runs, workflows, changes, kinds of points and reports, a made-up
                      flow, and the shell on them, or a map or a panel alone
```

Where a new part goes:

- **A page is a pane**, and goes in `pages/`, declared in `pages.rs`. The shell places it.
- **A part of the open run** goes in a file of its own in `pages/run/`, with one line in `pages/run.rs` that places it.
  A panel of its dock is a `panels::Panel` too, which `dock::Shown` draws.
- **What two places share** goes in `components/`, declared in `components.rs`.
- **A rule with no view** goes in `runs.rs`, with its tests.
- **State that the stream feeds** goes in `store.rs`, and `live.rs` alone sets it from flow. Its signals stay private:
  the views read and change it through its functions. Each part, the runs, the changes told of each, their workflows,
  the places, the stream and the run open, is a signal of its own, written only when its value changes: what reads the
  places does not run again at a change of a run. What a view alone keeps, such as the text of the search, stays with
  the view that makes it. What the user does in a section, such as the answer to a question or a run to start, is made
  in the shell, which gives it to the part: it stays while another section is open, as the part goes. What the user does
  about a run is a `kept::Kept` there, one for each thing, such as a question by its run and by when it was asked: it
  stays while another run is open too.
- **An action** calls flow through `act::Caller`, which the root provides once flow has answered, none before: a part
  takes it with `use_context::<Caller>()`. `Caller::call` runs the call under the owner of the shell, and `Caller::ask`
  has the shell ask first, so that both outlive the part that made them, and a `Sending` of the part follows the call.
  The call says where the action is once flow has answered: sent, or to do again when the answer shows that it did
  nothing. Its answer changes nothing that is shown of the runs, which the stream alone changes, and `act::closed` says
  when an action of the open run takes no press: with no caller, while the stream is not live, and once it is sent.
- **What a part reads of flow on its own**, such as the changes of a run, stays with its view, in an nsh `resource`: it
  takes the client with `use_context::<Caller>()`, and reads nothing while nobody can see it. The panels `Changes` and
  `Findings` do it by `pages/run/read.rs`, and draw what follows the value, not one drawing for each answer.
- **A page composes the styles of `look/`**: it lays out its parts, and says which colour of the theme one takes by its
  state, such as `.text_color(colour(|theme| theme.attention))`. It works out no colour, and gives no size or weight of
  a text, no corner and no height of a control. The map keeps its own, in `components/map/look.rs`. A colour comes only
  through `theme::colour`, and nothing reads nsh's own theme.
- **A test** goes beside what it tests: inline, or in `name/tests.rs` beside `name.rs`. A headless one mounts
  `scene::Scene`.

A module is `name.rs`, with its submodules in `name/`, and no `mod.rs`, unlike nsh's examples. One source makes the
window and the page.

The tests run the UI on nsh's headless engine, with no window and no browser:

```bash
cargo test -p flow-ui
```

`scene::Scene` provides flow's theme, gives the store made-up runs, their workflows, the places and where the stream is,
then draws the shell. Given changes of the runs, `then`, it draws a button `Change the runs` too, which gives them to
the store as the stream would, the next one at each press, and the run open among them, which it shows again once it is
open again. Given the run open as flow shows it, `detail`, it opens it, with the entries of its `story`. Given `cuts`,
it draws a button `Change the stream`, which never takes the focus, and cuts the stream at one press and gives it back
at the next. Given a workflow `alone`, it draws its map in place of the shell. Given the `changes` of a branch, or
`points`, kinds of points and the entries of a journal, one for each read, it draws the panel of the changes or the one
of the findings alone on the first ones, in a scroll view, and a button `Read again` gives the next ones at each press,
as another read would. Given `fonts`, it draws a button `Register the fonts`, which registers the fonts of the UI as the
app does at its start. The made-up workflows are `scene::workflow`, which the made-up runs follow, and `scene::row`,
states in a row. Given the workflows `listed`, its client calls a made-up flow that lists them, served in the process
with no port, where any other route is not found, and which refuses a call whose turn in `refuses` is `true`, and lists
them at the others and past the last. Given a `branch`, the changes of each read in order, that flow gives them too, and
`calls` keeps the name of each route called. Else it calls `address`, by default one where nothing answers, so that a
call fails as when flow cannot be reached. Given a flow that it `follows`, `scene::Places`, it follows its stream as the
app does, and that flow holds each call about its places until the test answers it. `scene::start` mounts it in a page
of a browser, 960 points high, and as wide as the test says: 1440 for a desktop, 480 for a phone. The test presses,
types and reads what is on the screen. Every made-up run comes from the one function `scene::run`, the run open as flow
shows it from `scene::shown`, and every entry of its journal from `scene::entry`. `tests/app.rs` mounts the root itself,
with no flow to call.

The UI on a real flow is tested in `src/server/tests/page.rs`: each test starts the program, with settings, a token and
runs of its own, and opens the UI as a page of its address, on nsh's headless engine, in a browser of a desktop 1440
wide, where every column shows, and waits for `Live` in its side bar. It types the token, wrong then right, sees the
runs, a change that flow makes, the theme of the settings, the count of runs at once that the settings change, the
changes of a run, on a worktree with commits and on a run with none, a commit made while a long patch is open and
scrolled, and the points of a report. A run asks, the page answers it, and the run goes on; two pages on the same run
show the same, whichever answers. A run is paused, restarts from the page, then stops from it; a stopped run is cleaned
from the page, and leaves the list. The story of a run shows its entries the newest first, and follows a new one live;
of a journal of more than twenty entries, `Older entries` reads the beginning; the story of a cleaned run goes with it.
A run started from the page comes in the list:

```bash
cargo test -p flow-server --test page
```

`src/server/tests/window.rs` launches the UI as `flow window <settings>` does, on a flow of the test's process, and
`src/server/tests/remote.rs` as `flow window --server` does, on a flow that starts after the window: each is a process
of its own, as the client the UI is launched with is a static. Neither needs GTK: they mount the UI on the headless
engine.

The headless engine measures every family alike, each character 0.55 of the size of its font. The test that the map is
measured again in the fonts of the UI starts the scene from `scene::config` with an engine of its own, a tenth wider in
Inter. It leaves the zoom of a scroll view to the platforms: `scene::Zoom` does of the commands of the map what they do,
makes the gestures of the user, and says where a station is on the screen. The headless engine is a phone: the tests of
a press on a station, which goes on to what is under it on a desktop only, start the scene from `scene::config` on
Linux, in the desktop idiom.

The code for the web is linked with this lint, with flow-map, which the UI draws, and without `--all-targets`, as
nsh's headless engine is not built for the web:

```bash
cargo clippy -p flow-ui -p flow-map --target wasm32-unknown-unknown --locked -- -D warnings
```

To work on it, `cargo quoll dev`, from the root, starts a flow with `src/ui/dev.toml`, on 4172, beside a flow on 4170:
it reads the workflows of this repository, keeps its runs in `target/dev/runs`, and starts none. Then nsh serves the
page at <http://127.0.0.1:8790/>, built with `FLOW_URL=http://127.0.0.1:4172`, and builds it again as its sources
change. The page asks for the token of these settings, which only that flow takes: `flow-dev-token-not-a-secret`.
`cargo quoll` is the CLI of quoll, at the tag that the contract uses:

```bash
cargo install --git https://github.com/4thlabs/quoll --tag v0.20.0 quoll-cli --locked
cargo quoll dev
```

Building the page takes, beside Rust:

- the target `wasm32-unknown-unknown`, from `rustup target add wasm32-unknown-unknown`;
- the `wasm-bindgen` CLI 0.2.130, the version that `src/ui/Cargo.toml` pins with `=`, which nsh runs on the page;
- nsh's CLI 0.12.0, from its [release](https://github.com/longbridge/nsh/releases/tag/v0.12.0);
- clang and `llvm-ar`, from LLVM, which compile C for wasm32: the formulas of nsh-base's `text_view`, and `zstd-sys`,
  which its feature `editor`, for `diff_view`, pulls in. On Ubuntu, `apt-get install clang llvm`. The CI takes those of
  its image, and puts `llvm-ar` on the `PATH`. When they are not on the `PATH` under these names,
  `CC_wasm32_unknown_unknown` and `AR_wasm32_unknown_unknown` name them;
- `jq`, which reads the version below.

nsh.json writes no version: the page takes the one of the root `Cargo.toml`, which `flow-ui` inherits.

`cargo quoll build` runs `nsh package --target web --out dist` in `src/ui`, with no version. The CI gives it the one of
the crate:

```bash
cd src/ui
version="$(cargo metadata --no-deps --format-version 1 --locked | jq -r '.packages[] | select(.name == "flow-ui") | .version')"
nsh package --target web --out dist --app-version "$version"
```

The page is written to `src/ui/dist/flow`, a static site that any web server serves, such as
`python3 -m http.server` run in that folder. Built without `FLOW_URL`, it calls the origin that serves it. nsh's build also writes `src/ui/.nsh` and `src/ui/target`, which git
ignores. The CI runs the lint and builds the page, in its job `ui`, and keeps the page as the artifact `ui-page`.
