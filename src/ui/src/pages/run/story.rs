//! The tab of the story of the open run: the entries of its journal, the newest first, each with who it is from, when,
//! and what it says.

use flow_api::{Entry, What};
use nsh_core::prelude::*;

use crate::live::Reader;
use crate::points::one_text;
use crate::runs;
use crate::store::{self, Feed};
use crate::theme::colour;
use crate::{clock, look};

/// The entries read of the journal of the open run, the newest first, and the button that reads those before them
/// while there are: nothing while nothing is read.
pub(super) fn story() -> AnyElement {
    let story = computed(store::open_story);
    let newest = move || {
        let mut entries = story.get().unwrap_or_default();

        entries.reverse();
        entries
    };
    let has_older = move || {
        story
            .get()
            .and_then(|entries| entries.first().map(|entry| entry.n > 1))
            .unwrap_or(false)
    };
    let reader = use_context::<Reader>();
    let closed = {
        let has_reader = reader.is_some();

        move || !has_reader || store::feed() != Feed::Live
    };

    view()
        .test_id("story")
        .px(px(look::MARGIN))
        .pt(px(20.0))
        .pb(px(32.0))
        .max_w(px(760.0 + 2.0 * look::MARGIN))
        .child(each(
            newest,
            |entry| entry.n,
            |entry, _| one(entry.get_untracked()),
        ))
        .child(when(has_older, move || {
            let reader = reader.clone();

            look::quiet("Older entries")
                .disabled(closed)
                .on_press(move |_: &()| {
                    if let Some(reader) = &reader {
                        reader.older();
                    }
                })
                .self_start()
        }))
        .into_element()
}

/// One entry: a dot on the line of the story, then who it is from and when, what it is, its text, in Markdown for the
/// summary of a report and as it was written else, folded when it is long, and the points of a report, each key that
/// holds something, a list on one line.
fn one(entry: Entry) -> impl IntoElement {
    let (line, whole) = runs::said(&entry.what);
    let whole = whole.to_owned();
    let folded = runs::beginning(&whole);
    let markdown = runs::in_markdown(&entry.what);
    let open = signal(false);
    let points = match &entry.what {
        What::Report { report, .. } => report.points.clone(),
        _ => Vec::new(),
    };
    let at = entry.at.clone();

    view()
        .flex_row()
        .gap(px(14.0))
        .child(
            view()
                .w(px(14.0))
                .items_center()
                .child(look::dot(colour(|theme| theme.working), false).mt(px(5.0)))
                .child(view().flex_1().w(px(3.0)).bg(colour(|theme| theme.line))),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .pb(px(18.0))
                .gap(px(6.0))
                .child(
                    view()
                        .flex_row()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            text(runs::who(&entry.from).to_owned())
                                .font_weight(FontWeight::BOLD)
                                .text_color(colour(|theme| theme.text)),
                        )
                        .child(look::note(move || {
                            at.as_deref()
                                .and_then(|at| runs::when(at, clock::now_ms()))
                                .unwrap_or_default()
                        })),
                )
                .child(look::aside(line))
                .child(dynamic({
                    let (whole, folded) = (whole.clone(), folded.clone());

                    move || {
                        let shown = match (&folded, open.get()) {
                            (Some(folded), false) => folded.clone(),
                            _ => whole.clone(),
                        };

                        match markdown {
                            true => look::markdown(shown).into_element(),
                            false => look::words(shown).into_element(),
                        }
                    }
                }))
                .children(folded.map(|_| {
                    look::quiet(move || match open.get() {
                        false => "Show all",
                        true => "Show less",
                    })
                    .on_press(move |_: &()| open.update(|open| *open = !*open))
                    .self_start()
                }))
                .children(points.into_iter().map(|point| {
                    view()
                        .gap(px(2.0))
                        .child(
                            text(point.kind)
                                .font_weight(FontWeight::BOLD)
                                .text_color(colour(|theme| theme.text)),
                        )
                        .children(point.keys.into_iter().filter_map(|(key, said)| {
                            let said = one_text(&said);

                            (!said.is_empty()).then(|| look::aside(format!("{key}: {said}")))
                        }))
                })),
        )
}

#[cfg(test)]
mod tests;
