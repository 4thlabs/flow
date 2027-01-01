//! The texts: each role that one has in the UI, written once, and the Markdown that the agents write. None is bolder
//! than semibold, but what a text in Markdown has in bold.
//!
//! Modified from nsh `v0.12.0`, Apache 2.0, Copyright 2026 Longbridge, whose licence is in `nsh-LICENSE-APACHE`, for
//! the sizes of the titles: `examples/gallery/ui.tsx` and `examples/nsh-gallery-ui/look/overlay.ts`.

use nsh_base::{
    MarkdownOptions, TextViewElement, TextViewLinkPressEvent, TextViewPart, TextViewParts,
    text_view,
};
use nsh_core::LineHeight;
use nsh_core::element::{FONT_MONO, open_url};
use nsh_core::prelude::*;

use super::UNJOINED;
use super::finish::veil;
use super::sizes::{CORNER, sizes};
use crate::theme::colour;

/// The size of a paragraph of a text, Markdown or not, and its line, as a multiple of it: those of nsh-base's
/// `text_view`, so that the words shown as they were written align with the Markdown beside them.
const BODY: f32 = 15.0;
const BODY_LINE: f32 = 1.7;

/// The line of a text that may take several, and the one of a name, as multiples of their sizes.
const LINE: f32 = 1.4;
const NAME_LINE: f32 = 1.3;

/// The size of the mark of flow, the same on every device.
const MARK: f32 = 15.0;

/// The schemes of the links that a press opens. nsh has no list of its own to choose from: its `text_view` opens any
/// scheme that another app registered, but those that run code or name a file.
const LINKS: [&str; 3] = ["http", "https", "mailto"];

/// The title of a page, or of the run open: `words`, the largest.
pub(crate) fn title(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(sizes().title))
        .line_height(LineHeight::Multiple(1.25))
        .letter_spacing(px(-0.2))
        .font_weight(FontWeight::SEMIBOLD)
}

/// The title of a panel: `words`, smaller than the one of a page.
pub(crate) fn heading(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(sizes().heading))
        .line_height(LineHeight::Multiple(1.3))
        .font_weight(FontWeight::SEMIBOLD)
}

/// The title of a section: `words`, such as the one of a group of a list, in `quiet`.
pub(crate) fn section(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(sizes().section))
        .line_height(LineHeight::Multiple(NAME_LINE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(|theme| theme.quiet))
}

/// The name of a thing, `words`, such as a run, a setting or a field, in `text`.
pub(crate) fn name(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(sizes().body))
        .line_height(LineHeight::Multiple(NAME_LINE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colour(|theme| theme.text))
}

/// How high the line of a [`name`] is, in points: what is beside it is put in the middle of it.
pub(super) fn name_line() -> f32 {
    sizes().body * NAME_LINE
}

/// A text, `words`, in `text`.
pub(crate) fn plain(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(sizes().body))
        .line_height(LineHeight::Multiple(LINE))
        .text_color(colour(|theme| theme.text))
}

/// What is said aside, `words`, such as what an entry of a story is, or where the stream is: a [`plain`] text, in
/// `quiet`.
pub(crate) fn aside(words: impl IntoReactive<SharedString>) -> Text {
    plain(words).text_color(colour(|theme| theme.quiet))
}

/// What is smaller still, `words`, in `quiet`, such as when an entry of a story was.
pub(crate) fn note(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(sizes().note))
        .line_height(LineHeight::Multiple(NAME_LINE))
        .text_color(colour(|theme| theme.quiet))
}

/// A line of code among texts, `words`, in the monospaced font, [`UNJOINED`].
pub(crate) fn code(words: impl IntoReactive<SharedString>) -> Text {
    plain(words)
        .text_size(px(sizes().note))
        .font_family(|| {
            let family = tokens().font(FONT_MONO).map(ToString::to_string);

            SharedString::from(family.unwrap_or_else(|| "monospace".to_owned()))
        })
        .font_feature_settings(UNJOINED)
}

/// The mark of flow, its name.
pub(crate) fn mark() -> Text {
    text("flow")
        .text_size(px(MARK))
        .line_height(LineHeight::Multiple(NAME_LINE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(|theme| theme.text))
}

/// Words shown as they were written, each line on its own, in `text`, at the size and the line of a paragraph of
/// Markdown.
pub(crate) fn words(source: String) -> Text {
    text(source)
        .text_size(px(BODY))
        .line_height(px(BODY * BODY_LINE))
        .text_color(colour(|theme| theme.text))
}

/// A text in Markdown, nsh-base's `text_view`, in `text`, its links in `working`, its code on `well`, as it is written:
/// [`UNJOINED`], with no colour for its syntax, and its alerts in `quiet`, in an edge of `line`. Its other parts take
/// nsh's tokens, which [`dress`](super::dress) gives the theme's colours. The look of its parts goes to the text views
/// of the part that calls it. What agents write loads nothing: an image shows its alt text, and HTML shows as text, so
/// that no text opened calls a host. A press on a link of the web or of a mail opens it outside the UI: no other
/// scheme, as it would have another app do what an agent wrote. A `$` is a `$`: no text is a formula.
pub(crate) fn markdown(source: String) -> TextViewElement {
    let (well, line) = (colour(|theme| theme.well), colour(|theme| theme.line));
    let (working, quiet) = (colour(|theme| theme.working), colour(|theme| theme.quiet));

    // nsh binds its own colours, which come after a colour that is not bound: each one here is, to come after them.
    provide_context(
        TextViewParts::new()
            .part(TextViewPart::Paragraph, |style| {
                style.text_size(px(BODY)).line_height(px(BODY * BODY_LINE))
            })
            .part(TextViewPart::Link, move |style| {
                style
                    .text_color(move || working)
                    .text_decoration_color(move || working.opacity(0.4))
            })
            .part(TextViewPart::Code, move |style| {
                style
                    .bg(move || well)
                    .rounded(px(4.0))
                    .px(px(4.0))
                    .font_feature_settings(UNJOINED)
            })
            .part(TextViewPart::CodeBlock, move |style| {
                style.bg(move || well).rounded(px(CORNER))
            })
            // nsh gives each kind of alert a colour of its own, and takes no other for the sign in its ring.
            .part(TextViewPart::Alert, move |style| {
                style
                    .bg(move || veil(0.0))
                    .border_color(move || line)
                    .text_color(move || quiet)
            })
            .part(TextViewPart::AlertIcon, move |style| {
                style.border_color(move || quiet)
            })
            .part(TextViewPart::Highlight, move |style| {
                style.bg(move || working.opacity(0.3))
            })
            .part(TextViewPart::CodeBlockCode, |style| {
                style.font_feature_settings(UNJOINED)
            }),
    );

    text_view()
        .markdown(Some(SharedString::from(source)))
        .options(MarkdownOptions {
            images: false,
            html: false,
            // An agent writes `$HOME` for a shell, and no formula.
            math: false,
            ..MarkdownOptions::default()
        })
        .on_link_press(|pressed: &TextViewLinkPressEvent| {
            let scheme = pressed.url.split(':').next().unwrap_or_default();

            if LINKS.iter().any(|link| link.eq_ignore_ascii_case(scheme)) {
                // Whether it opened is the platform's to show.
                drop(open_url(pressed.url.to_string()));
            }
        })
        .gap(px(8.0))
        .text_color(colour(|theme| theme.text))
}
