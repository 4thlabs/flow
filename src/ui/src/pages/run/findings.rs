//! The tab of the findings of the open run: each kind of point that its workflow declares, with what the finished
//! reports of its journal told of it, as `points::fold` gives it.

use flow_api::{ApiClient, Run, Runs as _, Workflows as _};
use nsh_core::prelude::*;

use super::read::{read, shown};
use crate::components::folded;
use crate::look::{self, Fold};
use crate::points::{Shown, Told, Tone, fold};
use crate::theme::colour;

/// The characters past which a text of a point opens folded: the user presses to read it.
const LONG: usize = 280;

/// A point of a kind, after what it is kept by while the points are read again: its id, or its place among the points
/// of its kind when it has none, as a later report only adds to them.
type Kept = (Result<String, usize>, Shown);

/// The points of `run`, read while the run `is_seen`, and again once the stream tells a change of it: they change only
/// by a report, which the stream tells.
pub(super) fn findings(run: Run, is_seen: Memo<bool>) -> AnyElement {
    let read = read(run, is_seen, async |api: ApiClient, run: Run| {
        // Not the workflow of the store, which is read again only once it cannot show the run: it may lack a kind that
        // its file declares now, and the store does not say why it has none.
        let workflow = api.workflows().show(run.workflow).await?;
        let kinds: Vec<String> = workflow
            .points
            .iter()
            .map(|kind| kind.name.clone())
            .collect();
        let mut entries = Vec::new();
        let mut from = None;

        // With no kind, the journal would give its index.
        while !kinds.is_empty() {
            let part = api
                .runs()
                .journal(run.name.clone(), from, None, kinds.clone())
                .await?;

            entries.extend(part.entries);

            let Some(next) = part.next else { break };

            from = Some(next);
        }

        Ok(fold(&workflow.points, &entries))
    });

    shown(read, drawn)
}

/// Each kind of `told`, under its name and what it is, with its points, or `None yet.`. It is made once, and follows
/// `told`: a text that the user opened stays open.
pub(crate) fn drawn(told: Memo<Vec<Told>>) -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);

    view()
        .test_id("findings")
        .px(px(look::MARGIN))
        .pt(px(8.0))
        .pb(px(32.0))
        .max_w(px(860.0))
        .child(when(
            move || told.with(Vec::is_empty),
            move || {
                text("The workflow of this run declares no kind of point.")
                    .py(px(12.0))
                    .text_color(quiet)
            },
        ))
        .child(each(
            told,
            |kind| kind.name.clone(),
            |kind, _| of_kind(kind),
        ))
}

/// A kind: its name, what it is, then its points, each over a line.
fn of_kind(kind: ReadSignal<Told>) -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);
    let points = move || {
        kind.with(|kind| {
            let points = kind.points.iter().cloned().enumerate();

            points
                .map(|(at, point)| (point.id.clone().ok_or(at), point))
                .collect::<Vec<Kept>>()
        })
    };

    view()
        .pt(px(18.0))
        .child(
            text(move || kind.with(|kind| kind.name.clone()))
                .text_size(px(18.0))
                .font_weight(FontWeight::BOLD),
        )
        .child(
            text(move || kind.with(|kind| kind.about.clone()))
                .mt(px(2.0))
                .text_color(quiet),
        )
        .child(when(
            move || kind.with(|kind| kind.points.is_empty()),
            move || text("None yet.").py(px(14.0)).text_color(quiet),
        ))
        .child(each(
            points,
            |(by, _)| by.clone(),
            |point, _| of_point(point),
        ))
}

/// A point: its levels at the left, in their colours, when it has any, then its title and its other texts, and what
/// became of it. On a narrow screen its levels come above its text. Each text wraps within its column.
fn of_point(point: ReadSignal<Kept>) -> impl IntoElement {
    let quiet = colour(|theme| theme.quiet);

    view()
        .flex_row()
        .flex_wrap()
        .gap_x(px(14.0))
        .gap_y(px(4.0))
        .py(px(14.0))
        .border_b_1()
        .border_b_color(colour(|theme| theme.line))
        .child(dynamic(move || point.with(|(_, point)| levels(point))))
        .child(
            view()
                .basis(px(360.0))
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(dynamic(move || point.with(|(_, point)| title(point))))
                .child(each(
                    move || point.with(|(_, point)| point.texts.clone()),
                    |(key, _)| key.clone(),
                    |text, _| other(text),
                ))
                .child(dynamic(move || {
                    let became = point.with(|(_, point)| point.became.clone());

                    became
                        .into_iter()
                        .map(|became| text(became).text_size(px(look::TAB_TEXT)).text_color(quiet))
                        .collect::<Vec<_>>()
                })),
        )
}

/// The levels of `point`, one above the other, each in the colour of its weight. A point with none gives its text the
/// whole row.
fn levels(point: &Shown) -> Option<View> {
    let levels = point.levels.iter().map(|(level, tone)| {
        let ink = match tone {
            Tone::Attention => colour(|theme| theme.attention),
            Tone::Text => colour(|theme| theme.text),
            Tone::Quiet => colour(|theme| theme.quiet),
        };

        text(level.clone())
            .font_weight(FontWeight::BOLD)
            .text_color(ink)
    });

    (!point.levels.is_empty()).then(|| {
        view()
            .basis(px(76.0))
            .flex_shrink(0.0)
            .gap(px(2.0))
            .children(levels)
    })
}

/// The id of `point`, in `quiet`, its first required text, then the ids of the points that it names, in `quiet`: one
/// text, which wraps whole.
fn title(point: &Shown) -> Option<Text> {
    let quiet = colour(|theme| theme.quiet);
    let names = (!point.names.is_empty()).then(|| point.names.join(", "));
    let parts = [
        point.id.clone().map(|id| text(id).text_color(quiet)),
        point.title.clone().map(text),
        names.map(|names| text(names).text_color(quiet)),
    ];

    parts
        .into_iter()
        .flatten()
        .fold(None, |title: Option<Text>, part| {
            Some(match title {
                Some(title) => title.child("  ").child(part),
                None => text("").child(part),
            })
        })
}

/// Another text of a point, after the name of its key, in `quiet`: folded when it is long as it is first shown.
fn other(said: ReadSignal<(String, String)>) -> AnyElement {
    let quiet = colour(|theme| theme.quiet);
    let (key, is_long) =
        said.with_untracked(|(key, text)| (key.clone(), text.chars().count() > LONG));
    let words = move || said.with(|(_, text)| text.clone());

    match is_long {
        true => folded(
            move || key.clone(),
            text(words).text_size(px(look::TAB_TEXT)).text_color(quiet),
            Fold::Line,
        )
        .into_element(),
        false => text(move || format!("{key}: {}", words()))
            .text_size(px(look::TAB_TEXT))
            .text_color(quiet)
            .into_element(),
    }
}

#[cfg(test)]
mod tests;
