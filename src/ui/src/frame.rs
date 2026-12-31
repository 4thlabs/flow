//! The frame of the UI: at the top, the mark, the search and the places taken; on the left, the runs in three groups;
//! beside them, the place of the open run. On a narrow screen, the runs come first, then the run.

use flow_api::{Parallel, Run, Status};
use nsh_base::{button, input};
use nsh_core::LineHeight;
use nsh_core::prelude::*;

use crate::feed::Feed;
use crate::open::open;
use crate::theme::colour;

/// The frame, on `runs` as flow gives them, its places, and where their stream is. Nothing in it changes flow: opening
/// a run only reads, so all of it works while the stream is lost.
pub(crate) fn frame(
    runs: ReadSignal<Vec<Run>>,
    parallel: ReadSignal<Option<Parallel>>,
    feed: ReadSignal<Feed>,
) -> impl IntoElement {
    let search = signal(String::new());
    let opened = signal(None::<String>);
    let open_run = move || {
        let name = opened.get()?;

        runs.with(|runs| runs.iter().find(|run| run.name == name).cloned())
    };

    view()
        .flex_1()
        .bg(colour(|theme| theme.ground))
        .text_color(colour(|theme| theme.text))
        .child(header(runs, parallel, search))
        .child(feed_line(feed))
        // On a narrow screen the run comes below the runs, so the two scroll together. The row grows to the window's
        // height at least, and its lines stretch to it, as a wrapping row of CSS does: the column of the runs and its
        // line reach the bottom.
        .child(
            scroll().flex_1().child(
                view()
                    .flex_grow(1.0)
                    .flex_row()
                    .flex_wrap()
                    .content_stretch()
                    .items_stretch()
                    .child(nav(runs, feed, search, opened))
                    .child(
                        view()
                            .basis(px(640.0))
                            .flex_grow(999.0)
                            .flex_shrink(1.0)
                            .min_w(px(0.0))
                            .child(open(open_run)),
                    ),
            ),
        )
}

/// The mark, the search and the places taken.
fn header(
    runs: ReadSignal<Vec<Run>>,
    parallel: ReadSignal<Option<Parallel>>,
    search: Signal<String>,
) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_y(px(12.0))
        .gap_x(px(28.0))
        .px(px(24.0))
        .py(px(14.0))
        .border_b_1()
        .border_b_color(colour(|theme| theme.line))
        .child(
            text("flow")
                .text_size(px(28.0))
                .line_height(LineHeight::Multiple(1.0))
                .font_weight(FontWeight::EXTRA_BOLD),
        )
        .child(
            input()
                .value(move || search.get())
                .on_change(move |text: &str| search.set(text.to_owned()))
                .placeholder("Find a run")
                .placeholder_color(colour(|theme| theme.quiet).dark)
                .label("Find a run")
                .basis(px(260.0))
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .max_w(px(560.0))
                .min_h(px(44.0))
                .px(px(16.0))
                .rounded(px(22.0))
                .bg(colour(|theme| theme.panel))
                .border_1()
                .border_color(colour(|theme| theme.edge))
                .text_color(colour(|theme| theme.text)),
        )
        .child(places(runs, parallel))
}

/// A box for each place, filled for those taken, then how many are: nothing while flow has not said its places.
fn places(runs: ReadSignal<Vec<Run>>, parallel: ReadSignal<Option<Parallel>>) -> impl IntoElement {
    let working = colour(|theme| theme.working);
    let edge = colour(|theme| theme.edge);
    let quiet = colour(|theme| theme.quiet);

    view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .ml(auto())
        .child(dynamic(move || {
            let Some(parallel) = parallel.get() else {
                return Vec::new();
            };
            let taken = runs.with(|runs| taken(runs));
            let boxes = (0..parallel.count).map(move |place| {
                let filled = place < taken;

                view()
                    .w(px(22.0))
                    .h(px(12.0))
                    .rounded(px(3.0))
                    .border(px(1.5))
                    .border_color(if filled { working } else { edge })
                    .style_with(move |style| if filled { style.bg(working) } else { style })
            });

            vec![
                view()
                    .flex_row()
                    .gap(px(4.0))
                    .children(boxes)
                    .into_element(),
                text(format!("{taken} of {} places taken", parallel.count))
                    .text_color(quiet)
                    .into_element(),
            ]
        }))
}

/// How many of `runs` take a place.
fn taken(runs: &[Run]) -> u32 {
    let taking = runs.iter().filter(|run| run.status.takes_place()).count();

    u32::try_from(taking).unwrap_or(u32::MAX)
}

/// What the stream is, while it is not live: nothing once it is.
fn feed_line(feed: ReadSignal<Feed>) -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);
    let attention = colour(|theme| theme.attention);

    dynamic(move || {
        let (said, ink) = match feed.get() {
            Feed::Live => return None,
            Feed::Connecting => ("Connecting to flow…".to_owned(), quiet),
            Feed::Lost(why) => (format!("Not live, trying again: {why}"), attention),
        };

        Some(
            text(said)
                .px(px(24.0))
                .py(px(8.0))
                .border_b_1()
                .border_b_color(colour(|theme| theme.line))
                .text_color(ink),
        )
    })
}

/// The runs that the search finds, in their groups, each a card that a press opens.
fn nav(
    runs: ReadSignal<Vec<Run>>,
    feed: ReadSignal<Feed>,
    search: Signal<String>,
    opened: Signal<Option<String>>,
) -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);
    let groups = move || {
        let search = search.get();

        runs.with(|runs| grouped(runs, &search))
    };

    view()
        .test_id("runs")
        .label("Runs")
        .basis(px(290.0))
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .px(px(16.0))
        .pt(px(20.0))
        .pb(px(28.0))
        .gap(px(24.0))
        .border_r_1()
        .border_r_color(colour(|theme| theme.line))
        .child(when(
            move || feed.get() == Feed::Live && runs.with(Vec::is_empty),
            move || text("No run yet.").mx(px(8.0)).text_color(quiet),
        ))
        .child(each(
            groups,
            |(group, _)| *group,
            move |shown, _| {
                let group = shown.with_untracked(|(group, _)| *group);
                let cards = move || shown.with(|(_, runs)| runs.clone());

                view()
                    .gap(px(8.0))
                    .child(
                        text(group.heading())
                            .mx(px(8.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(quiet),
                    )
                    .child(each(
                        cards,
                        |run| run.name.clone(),
                        move |run, _| card(run, opened),
                    ))
            },
        ))
}

/// A run, which a press opens: its name, its subject, and what it does.
fn card(run: ReadSignal<Run>, opened: Signal<Option<String>>) -> impl IntoElement {
    let name = run.with_untracked(|run| run.name.clone());
    let is_open = {
        let name = name.clone();

        move || opened.with(|opened| opened.as_deref() == Some(name.as_str()))
    };
    let waits = move || run.with(|run| Group::of(&run.status) == Group::Waits);
    let (panel, selected) = (colour(|theme| theme.panel), colour(|theme| theme.selected));
    let (text_ink, attention) = (colour(|theme| theme.text), colour(|theme| theme.attention));
    let ground = {
        let is_open = is_open.clone();

        move || if is_open() { selected } else { panel }
    };
    let edge = {
        let is_open = is_open.clone();

        move || match (is_open(), waits()) {
            (true, _) => text_ink,
            (false, true) => attention,
            (false, false) => panel,
        }
    };

    button()
        .selected(is_open)
        .accessibility_label(move || {
            let label = run.with(|run| format!("{}, {}", run.name, doing(run)));

            Some(SharedString::from(label))
        })
        .on_press(move |_: &()| opened.set(Some(name.clone())))
        .px(px(16.0))
        .py(px(14.0))
        .gap(px(3.0))
        .rounded(px(12.0))
        .border_2()
        .border_color(edge)
        .bg(ground)
        .active(|style| style.opacity(0.85))
        .child(
            text(move || run.with(|run| run.name.clone()))
                .text_size(px(18.0))
                .font_weight(FontWeight::EXTRA_BOLD),
        )
        .child(text(move || run.with(|run| run.subject.clone())).text_size(px(15.0)))
        .child(
            text(move || run.with(doing))
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(move || if waits() { attention } else { text_ink }),
        )
}

/// The three groups of runs, in the order they show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Group {
    /// A run that waits for the maintainer.
    Waits,
    /// A run that goes on with no one.
    UnderWay,
    /// A run that is over.
    Arrived,
}

impl Group {
    /// The groups, in the order they show.
    const ALL: [Self; 3] = [Self::Waits, Self::UnderWay, Self::Arrived];

    /// The group of a run that does `status`.
    fn of(status: &Status) -> Self {
        match status {
            Status::Asking | Status::Paused { .. } => Self::Waits,
            Status::Queued | Status::Working => Self::UnderWay,
            Status::Ended | Status::Stopped => Self::Arrived,
        }
    }

    /// What heads the group.
    fn heading(self) -> &'static str {
        match self {
            Self::Waits => "Waits for you",
            Self::UnderWay => "Under way",
            Self::Arrived => "Arrived",
        }
    }
}

/// The runs that `search` finds, in their groups, in the order of the groups, then in the order given. A group with no
/// run is left out.
fn grouped(runs: &[Run], search: &str) -> Vec<(Group, Vec<Run>)> {
    let found: Vec<&Run> = runs.iter().filter(|run| finds(search, run)).collect();

    Group::ALL
        .into_iter()
        .map(|group| {
            let runs = found.iter().filter(|run| Group::of(&run.status) == group);

            (group, runs.map(|run| (*run).clone()).collect::<Vec<_>>())
        })
        .filter(|(_, runs)| !runs.is_empty())
        .collect()
}

/// Whether `search` finds `run`: in its name, its subject, its repository or its workflow, case ignored. An empty
/// search finds every run.
fn finds(search: &str, run: &Run) -> bool {
    let search = search.trim().to_lowercase();

    [&run.name, &run.subject, &run.repo, &run.workflow]
        .iter()
        .any(|field| field.to_lowercase().contains(&search))
}

/// What the card of `run` says it does.
fn doing(run: &Run) -> String {
    match &run.status {
        Status::Asking => "Asks you a question".to_owned(),
        Status::Paused { why } => format!("Paused: {why}"),
        Status::Working => format!("{}, at work", run.state),
        Status::Queued => "In the queue".to_owned(),
        Status::Ended => "Ended".to_owned(),
        Status::Stopped => "Stopped".to_owned(),
    }
}

#[cfg(test)]
mod tests;
