//! The panel of the changes of the open run: its files, then the file that is open, as flow reads them from git in its
//! worktree, against main.

mod patch;

use std::time::Duration;

use flow_api::{ApiClient, ChangedFile, Changes, Run, Runs as _, Status};
use nsh_core::prelude::*;

use self::patch::patch;
use super::read::{read, shown};
use crate::components::{Opened, folded};
use crate::look::{self, Fold};
use crate::runs::counts;
use crate::store;
use crate::theme::colour;

/// The lines added and removed past which a patch opens folded: the user presses to see it.
const LONG: u32 = 400;

/// The width that the files take beside the file open, and the least that it takes beside them: in a panel narrower
/// than both, the files come above it.
const FILES: f32 = 220.0;
const FILE: f32 = 380.0;

/// The wait before the changes of a run at work are read again. Its agent commits during its turn, which flow tells
/// only once the turn ends: the stream does not say when the changes change.
const AGAIN: Duration = Duration::from_secs(10);

/// The changes of `run`, read while the run `is_seen`: again once the stream tells a change of it, and every [`AGAIN`]
/// while it works. What it gives draws them, as many times as the panel is placed.
pub(super) fn changes(run: Run, is_seen: Memo<bool>) -> impl Fn() -> AnyElement {
    let read = read(run, is_seen, async |api: ApiClient, run: Run| {
        api.runs().changes(run.name).await
    });

    spawn(async move {
        loop {
            timer(AGAIN).await;

            // A new load drops the one in flight: a read longer than the wait would never end. While no one sees the
            // run, the read has no source, and `refetch` loads nothing: the wait goes on, and asks nothing of flow.
            let is_working = store::open_run().is_some_and(|run| run.status == Status::Working);

            if is_working && !read.loading() {
                read.refetch();
            }
        }
    });

    let pressed = Pressed::new();

    move || shown(read, move |changes| drawn(changes, pressed))
}

/// What the user pressed in the changes of a run.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pressed {
    /// The path of the file open. It stays open as long as the branch changes it, whether the user pressed it or not: a
    /// new file that comes first does not take its place. The first one opens otherwise.
    open: Signal<Option<String>>,
    /// The patches that they saw open, by the path of their file: one that grew long since stays open.
    patches: Opened,
}

impl Pressed {
    /// Nothing is pressed yet.
    pub(crate) fn new() -> Self {
        Self {
            open: signal(None),
            patches: Opened::new(),
        }
    }
}

/// The files of `changes`, each a press that opens it, the paths held in no commit, then the file open, on `well`, down
/// to the bottom of the panel. On a narrow screen the files come above the file. It is made once, and follows
/// `changes`.
pub(crate) fn drawn(changes: Memo<Changes>, pressed: Pressed) -> impl IntoElement {
    let Pressed { open, patches } = pressed;
    let is_empty = computed(move || {
        changes.with(|changes| {
            changes.files.is_empty() && changes.uncommitted.is_empty() && changes.left_out == 0
        })
    });

    effect(move || {
        let first = changes.with(|changes| {
            let is_there = open.with(|open| {
                let mut files = changes.files.iter();

                files.any(|file| Some(&file.path) == open.as_ref())
            });

            (!is_there).then(|| changes.files.first().map(|file| file.path.clone()))
        });

        if let Some(first) = first {
            open.set(first);
        }
    });

    // nsh does not stretch the lines of a row that wraps: one that holds both panes does not wrap, so that the line
    // between them reaches the bottom.
    let is_narrow = signal(false);

    when(
        move || is_empty.get(),
        || {
            look::aside("No change against main yet.")
                .px(px(look::MARGIN))
                .py(px(look::TOP))
        },
    )
    .otherwise(move || {
        view()
            .test_id("changes")
            .flex_grow(1.0)
            .flex_row()
            .on_layout(move |bounds: &Bounds<Points>| {
                is_narrow.set(bounds.size.width < px(FILES + FILE));
            })
            .style_with(move |style| {
                if is_narrow.get() {
                    style.flex_wrap()
                } else {
                    style
                }
            })
            .bg(colour(|theme| theme.well))
            .child(list(changes, open).style_with(move |style| {
                // The file is below them, and not at their right.
                if is_narrow.get() {
                    style.border_r(px(0.0))
                } else {
                    style
                }
            }))
            .child(
                view()
                    .test_id("file")
                    .basis(px(FILE))
                    .flex_grow(999.0)
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .child(file(changes, open, patches)),
            )
    })
}

/// The files of `changes`, how many flow left out, then the paths held in no commit that are none of them.
fn list(changes: Memo<Changes>, open: Signal<Option<String>>) -> View {
    let files = move || changes.with(|changes| changes.files.clone());

    look::lined_right()
        .test_id("files")
        .basis(px(FILES))
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .min_w(px(0.0))
        // The names start on the vertical of the heading.
        .px(px(look::MARGIN - look::ROW))
        .py(px(14.0))
        .gap(px(2.0))
        .child(each(
            files,
            |file| file.path.clone(),
            move |file, _| {
                let path = file.with_untracked(|file| file.path.clone());

                entry(path, file, changes, open)
            },
        ))
        .child(dynamic(move || {
            let left_out = changes.with(|changes| changes.left_out);

            (left_out > 0).then(|| {
                look::aside(format!("And at least {left_out} more files."))
                    .px(px(look::ROW))
                    .py(px(8.0))
            })
        }))
        .child(dynamic(move || {
            let paths = changes.with(only_uncommitted);

            (!paths.is_empty()).then(|| {
                view()
                    .px(px(look::ROW))
                    .pt(px(14.0))
                    .gap(px(look::NAMED))
                    .child(look::section("Not committed"))
                    .children(paths.into_iter().map(look::plain))
            })
        }))
}

/// The paths of `changes` that only the worktree changes, in no commit.
fn only_uncommitted(changes: &Changes) -> Vec<String> {
    let is_file = |path: &&String| changes.files.iter().any(|file| file.path == **path);

    changes
        .uncommitted
        .iter()
        .filter(|path| !is_file(path))
        .cloned()
        .collect()
}

/// The `file` at `path` in the list, `Not committed` when the worktree changes it again. A press opens it in `open`.
fn entry(
    path: String,
    file: ReadSignal<ChangedFile>,
    changes: Memo<Changes>,
    open: Signal<Option<String>>,
) -> impl IntoElement {
    let note = {
        let path = path.clone();

        move || {
            let is_uncommitted = changes.with(|changes| changes.uncommitted.contains(&path));

            is_uncommitted.then_some("Not committed")
        }
    };
    let is_open = {
        let path = path.clone();

        move || open.with(|open| open.as_ref() == Some(&path))
    };

    look::file(
        path.clone(),
        move || file.with(|file| counts(file.added, file.removed)),
        note,
        is_open,
    )
    .on_press(move |_: &()| open.set(Some(path.clone())))
}

/// What the pane of a file shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pane {
    /// Its patch, of one piece, or of several, as for a file that became a link: git removes one and adds the other.
    Patch { is_several: bool },
    /// That it is binary.
    Binary,
    /// That flow gives no patch for it, as it is too large.
    TooLarge,
    /// That no line of it changes: a rename with no edit, a change of its mode alone, or a file added empty. nsh would
    /// show its own summary of such a patch, and flow gives none past the bound of the patches of its answer, however
    /// small the file.
    NoLine,
}

impl Pane {
    /// What shows of `file`.
    fn of(file: &ChangedFile) -> Self {
        match &file.patch {
            None if file.binary => Self::Binary,
            None if file.added == 0 && file.removed == 0 => Self::NoLine,
            None => Self::TooLarge,
            Some(patch) if !patch.contains("\n@@") => Self::NoLine,
            Some(patch) => Self::Patch {
                is_several: patch.contains("\ndiff --git "),
            },
        }
    }
}

/// The pane of the file of `changes` at `open`: made again only when another file opens, or when it shows something
/// else, so that what the user opened stays open, at its place, while the changes are read again.
fn file(changes: Memo<Changes>, open: Signal<Option<String>>, patches: Opened) -> AnyElement {
    let file = computed(move || {
        open.with(|open| {
            changes.with(|changes| {
                let mut files = changes.files.iter();

                files
                    .find(|file| Some(&file.path) == open.as_ref())
                    .cloned()
            })
        })
    });
    let pane = computed(move || {
        file.with(|file| {
            let file = file.as_ref()?;

            Some((file.path.clone(), Pane::of(file)))
        })
    });

    dynamic(move || {
        let (path, pane) = pane.get()?;

        Some(untracked(|| filled(pane, file, path, patches)))
    })
}

/// What `pane` shows of `file`, which it follows: its patch, folded when it is long as the pane is made and `patches`
/// does not hold its `path`, or why it has none.
fn filled(
    pane: Pane,
    file: Memo<Option<ChangedFile>>,
    path: String,
    patches: Opened,
) -> AnyElement {
    let counted = move || {
        file.with(|file| {
            file.as_ref()
                .map(|file| counts(file.added, file.removed))
                .unwrap_or_default()
        })
    };
    let said = |words: Text| words.px(px(20.0)).py(px(14.0)).into_element();

    match pane {
        Pane::Binary => said(look::aside("A binary file: no lines to show.")),
        Pane::TooLarge => said(look::aside(move || {
            format!("Too large to show: {}.", counted())
        })),
        Pane::NoLine => said(look::aside("No line changes.")),
        Pane::Patch { is_several } => {
            let lines = file.with(|file| {
                file.as_ref()
                    .map_or(0, |file| file.added.saturating_add(file.removed))
            });
            let shown = patch(
                move || {
                    let text = file.with(|file| file.as_ref().and_then(|file| file.patch.clone()));

                    SharedString::from(text.unwrap_or_default())
                },
                is_several,
            );

            if lines > LONG {
                return folded(patches, path, counted, shown, Fold::Pane).into_element();
            }

            // One that grows past it while it shows does not fold under the user, nor as the pane is made again.
            patches.open(&path);
            shown.into_element()
        }
    }
}

#[cfg(test)]
mod tests;
