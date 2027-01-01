//! The look of nsh-base's components in flow, each written once from the theme: nsh gives them none. A part takes its
//! titles, its buttons, its Markdown and its words, its rows, its entries of a menu, its tabs, its options and its dots
//! from here, and only lays them out.

use flow_api::{Colour, Theme};
use nsh_base::text_view::PartStyle;
use nsh_base::{
    ButtonElement, DiffViewStyles, Input, MarkdownOptions, NumberInputElement, RadioElement,
    SelectElement, SelectEntry, TabElement, TabsElement, TextViewElement, TextViewLinkPressEvent,
    TextViewPart, TextViewParts, button, input, number_input, radio, select, tab, tabs, text_view,
};
use nsh_core::element::{ImageSrc, StyleRefinement, Svg, open_url};
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;
use nsh_core::{EdgeInsets, LineHeight};

use crate::theme::colour;

/// The corner of a field, a button, an entry and an option.
const CORNER: f32 = 10.0;

/// The height of what takes a press, which a finger reaches.
const PRESS: f32 = 44.0;

/// The space at the left, at the right and below what a page shows. A part as wide as its column takes it back.
pub(crate) const MARGIN: f32 = 28.0;

/// The size of the texts of a tab of the open run that are beside its titles: its rows, and what it says in `quiet`.
pub(crate) const TAB_TEXT: f32 = 14.0;

/// The size of a paragraph of a text, Markdown or not, and its line, as a multiple of it: those of nsh-base's
/// `text_view`, so that the words shown as they were written align with the Markdown beside them.
const BODY: f32 = 15.0;
const BODY_LINE: f32 = 1.7;

/// The schemes of the links that a press opens. nsh has no list of its own to choose from: its `text_view` opens any
/// scheme that another app registered, but those that run code or name a file.
const LINKS: [&str; 3] = ["http", "https", "mailto"];

/// The title of a page, or of the run open: `words`, big and bold.
pub(crate) fn title(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(27.0))
        .line_height(LineHeight::Multiple(1.2))
        .font_weight(FontWeight::EXTRA_BOLD)
}

/// The title of a panel: `words`, smaller than the one of a page, and bold.
pub(crate) fn heading(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(19.0))
        .line_height(LineHeight::Multiple(1.3))
        .font_weight(FontWeight::EXTRA_BOLD)
}

/// The button that goes to another column of a compact window: `label`, in `working`, on no ground of its own, at the
/// start of its line.
pub(crate) fn way(label: &'static str) -> ButtonElement {
    button()
        .self_start()
        .min_h(px(PRESS))
        .justify_center()
        .active(|style| style.opacity(0.85))
        .child(
            text(label)
                .font_weight(FontWeight::BOLD)
                .text_color(colour(|theme| theme.working)),
        )
}

/// The button of the main action of a part: `label`, in `ground`, on the colour that `fill` gives, after the line of
/// its `icon`, if any, as an entry of the menu draws it. It is dimmed while it takes no press.
pub(crate) fn action(
    fill: fn(&Theme) -> Colour,
    icon: Option<&str>,
    label: impl IntoReactive<SharedString>,
) -> ButtonElement {
    let ground = colour(|theme| theme.ground);

    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .min_h(px(PRESS))
        .px(px(20.0))
        .rounded(px(CORNER))
        .bg(colour(fill))
        .active(|style| style.opacity(0.85))
        .disabled_style(|style| style.opacity(0.6))
        .children(icon.map(|icon| drawn(icon).text_color(ground)))
        .child(text(label).font_weight(FontWeight::BOLD).text_color(ground))
}

/// The button of another action: `label`, in `text`, in an edge, on no ground of its own. It is dimmed while it takes
/// no press.
pub(crate) fn quiet(label: impl IntoReactive<SharedString>) -> ButtonElement {
    button()
        .min_h(px(PRESS))
        .px(px(18.0))
        .justify_center()
        .rounded(px(CORNER))
        .border_1()
        .border_color(colour(|theme| theme.edge))
        .active(|style| style.opacity(0.85))
        .disabled_style(|style| style.opacity(0.6))
        .child(
            text(label)
                .font_weight(FontWeight::BOLD)
                .text_color(colour(|theme| theme.text)),
        )
}

/// The panel of what waits for the user, such as a question or a refusal: on `panel`, in an edge of `attention`.
pub(crate) fn waits() -> View {
    view()
        .gap(px(14.0))
        .p(px(20.0))
        .rounded(px(14.0))
        .bg(colour(|theme| theme.panel))
        .border_2()
        .border_color(colour(|theme| theme.attention))
}

/// A text in Markdown, nsh-base's `text_view`, in `text`, its code on `well`. The look of its parts goes to the text
/// views of the part that calls it. What agents write loads nothing: an image shows its alt text, and HTML shows as
/// text, so that no text opened calls a host. A press on a link of the web or of a mail opens it outside the UI: no
/// other scheme, as it would have another app do what an agent wrote. A `$` is a `$`: no text is a formula.
pub(crate) fn markdown(source: String) -> TextViewElement {
    let well = colour(|theme| theme.well);

    provide_context(
        TextViewParts::new()
            .part(TextViewPart::Paragraph, |style| {
                style.text_size(px(BODY)).line_height(px(BODY * BODY_LINE))
            })
            .part(TextViewPart::Code, move |style| {
                style.bg(well).rounded(px(4.0)).px(px(4.0))
            })
            .part(TextViewPart::CodeBlock, move |style| {
                style.bg(well).rounded(px(CORNER)).p(px(12.0))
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

/// What a tab of the open run says aside, `words`, such as what an entry of its story is: smaller than the text beside
/// it, in `quiet`.
pub(crate) fn aside(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(TAB_TEXT))
        .text_color(colour(|theme| theme.quiet))
}

/// What is smaller still, `words`, in `quiet`, such as when an entry of a story was.
pub(crate) fn note(words: impl IntoReactive<SharedString>) -> Text {
    text(words)
        .text_size(px(13.0))
        .text_color(colour(|theme| theme.quiet))
}

/// Words shown as they were written, each line on its own, in `text`, at the size and the line of a paragraph of
/// Markdown.
pub(crate) fn words(source: String) -> Text {
    text(source)
        .text_size(px(BODY))
        .line_height(px(BODY * BODY_LINE))
        .text_color(colour(|theme| theme.text))
}

/// A field, nsh-base's `input`, framed as every field is. Its placeholder is in `quiet`.
pub(crate) fn field() -> Input {
    framed(input()).placeholder_color(colour(|theme| theme.quiet).dark)
}

/// A field of several lines, which grows with them: with one, it is as high as any field.
pub(crate) fn lines() -> Input {
    field().multiline(true).py(px(12.0))
}

/// A field of several lines, such as what an agent has to do, as high as a paragraph from the start.
pub(crate) fn area() -> Input {
    lines().min_h(px(150.0))
}

/// A choice among items, nsh-base's `select`, whose trigger is drawn as a field that says `said`, then a mark: its list
/// on `panel` in an edge, the item under the pointer on `selected`.
pub(crate) fn choice(said: impl IntoReactive<SharedString>) -> SelectElement {
    let (panel, edge, selected) = (
        colour(|theme| theme.panel),
        colour(|theme| theme.edge),
        colour(|theme| theme.selected),
    );

    select()
        .trigger(
            framed(view())
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(text(said))
                .child(text("▾").text_color(colour(|theme| theme.quiet))),
        )
        .popup_style(move |style| {
            style
                .bg(panel)
                .border_1()
                .border_color(edge)
                .rounded(px(CORNER))
                .p(px(6.0))
        })
        .render_item(move |entry: &SelectEntry| {
            text(entry.title.clone())
                .px(px(10.0))
                .py(px(9.0))
                .rounded(px(6.0))
                .hover(move |style| style.bg(selected))
        })
}

/// The frame of a field, a text, a number or a choice: on `ground`, in an edge, as high as a press, its text in `text`.
fn framed<S: Styled>(style: S) -> S {
    style
        .min_h(px(PRESS))
        .px(px(14.0))
        .rounded(px(CORNER))
        .bg(colour(|theme| theme.ground))
        .border_1()
        .border_color(colour(|theme| theme.edge))
        .text_color(colour(|theme| theme.text))
}

/// A whole number, nsh-base's `number_input`: its field, framed as every field is, between a button `−` and a button
/// `+`, in `text`. It is dimmed while it takes nothing.
pub(crate) fn count() -> NumberInputElement {
    let (edge, text_ink) = (colour(|theme| theme.edge), colour(|theme| theme.text));
    let step = |sign: &'static str| {
        text(sign)
            .text_size(px(20.0))
            .font_weight(FontWeight::BOLD)
            .text_color(text_ink)
    };
    let button = move |style: StyleRefinement| {
        style
            .w(px(PRESS))
            .h(px(PRESS))
            .items_center()
            .justify_center()
            .rounded(px(CORNER))
            .border_1()
            .border_color(edge)
    };

    number_input()
        .step(1.0)
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .disabled_style(|style| style.opacity(0.6))
        .input_style(|style: StyleRefinement| framed(style).w(px(72.0)).text_size(px(18.0)))
        .decrement_button_style(button)
        .increment_button_style(button)
        .decrement_button(step("−"))
        .increment_button(step("+"))
}

/// A row of a list, nsh-base's `button`, which a press opens: on no ground of its own, on `selected` under the pointer
/// and once it is the `selected` one. What it shows is the caller's.
pub(crate) fn row(selected: impl Fn() -> bool + 'static) -> ButtonElement {
    let ground = colour(|theme| theme.selected);

    button()
        .selected(selected)
        .px(px(12.0))
        .py(px(11.0))
        .rounded(px(CORNER))
        .hover(move |style| style.bg(ground))
        .selected_style(move |style| style.bg(ground))
        .active(|style| style.opacity(0.85))
}

/// The row of a file in a list, a [`row`] named by its `path`, which it says, then its `counts` in `quiet` at its end,
/// and under them a [`note`], `note_of`, when it has one.
pub(crate) fn file(
    path: String,
    counts: impl Fn() -> String + 'static,
    note_of: impl Fn() -> Option<&'static str> + 'static,
    selected: impl Fn() -> bool + 'static,
) -> ButtonElement {
    let quiet = colour(|theme| theme.quiet);

    row(selected)
        .accessibility_label(path.clone())
        .gap(px(2.0))
        .text_size(px(TAB_TEXT))
        .child(
            view()
                .flex_row()
                .justify_between()
                .gap(px(10.0))
                .child(text(path).flex_1().min_w(px(0.0)))
                .child(
                    text(counts)
                        .whitespace_nowrap()
                        .flex_shrink(0.0)
                        .text_color(quiet),
                ),
        )
        .child(dynamic(move || note_of().map(note)))
}

/// An icon: a line along `icon`, an SVG path in a box of 18 points, in the colour of its text, `currentColor`. Screen
/// readers do not hear it: the label beside it says what it is for.
fn drawn(icon: &str) -> Svg {
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="{icon}"/></svg>"#
    );

    svg(ImageSrc::svg_markup(&markup))
        .accessibility_elements_hidden(true)
        .w(px(18.0))
        .h(px(18.0))
        .flex_shrink(0.0)
}

/// An entry of a menu, nsh-base's `tab`, which says `label` after its icon, a line along `icon`, an SVG path in a box
/// of 18 points: in `quiet`, and once it is the `selected` one, in `text`, on `selected`. What follows the label, such
/// as a badge, is the caller's child.
pub(crate) fn entry(
    label: &'static str,
    icon: &str,
    selected: impl Fn() -> bool + Copy + 'static,
) -> TabElement {
    let (quiet, text_ink) = (colour(|theme| theme.quiet), colour(|theme| theme.text));
    let ground = colour(|theme| theme.selected);
    let ink = move || if selected() { text_ink } else { quiet };

    tab()
        .selected(selected)
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .min_h(px(PRESS))
        .px(px(12.0))
        .rounded(px(CORNER))
        .selected_style(move |style| style.bg(ground))
        .active(|style| style.opacity(0.85))
        .child(drawn(icon).test_id("icon").text_color(ink))
        .child(
            text(label)
                .flex_1()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink),
        )
}

/// A row of tabs, nsh-base's `tabs`, named `label`, each one a [`part`]: over a line in `line`, with a line in
/// `working` under the open one.
pub(crate) fn parts(label: &'static str) -> TabsElement {
    let working = colour(|theme| theme.working);

    tabs()
        .orientation(Axis::Horizontal)
        .accessibility_label(label)
        .flex_row()
        .flex_wrap()
        .gap_x(px(24.0))
        .px(px(MARGIN))
        .border_b_1()
        .border_b_color(colour(|theme| theme.line))
        .indicator_style(move |style| style.bottom(px(0.0)).h(px(3.0)).bg(working))
}

/// A tab of [`parts`], nsh-base's `tab`, named `label`: in `quiet`, and once it is the `selected` one, in `text`.
pub(crate) fn part(
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
) -> TabElement {
    let (quiet, text_ink) = (colour(|theme| theme.quiet), colour(|theme| theme.text));

    tab()
        .selected(selected)
        .accessibility_label(label)
        .min_h(px(46.0))
        .justify_center()
        .active(|style| style.opacity(0.85))
        .child(
            text(label)
                .font_weight(FontWeight::BOLD)
                .text_color(move || if selected() { text_ink } else { quiet }),
        )
}

/// Where a region folds, which gives the look of the button that shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fold {
    /// A pane of its own, such as the changes of a file: the button is padded, in bold.
    Pane,
    /// A text among others, in a column: the button is a line in `quiet`, at the size of the texts beside it.
    Line,
}

/// The button that shows a folded region, and folds it again: `label`, in the look of `fold`.
pub(crate) fn fold(label: impl IntoReactive<SharedString>, fold: Fold) -> ButtonElement {
    let button = button().active(|style| style.opacity(0.85));

    match fold {
        Fold::Pane => button
            .px(px(20.0))
            .py(px(14.0))
            .child(text(label).font_weight(FontWeight::BOLD)),
        Fold::Line => button.child(aside(label)),
    }
}

/// The features of Overpass Mono that code goes without: `liga` joins `fi` and `ffi`, and `calt` joins `->`, each into
/// one sign of one column, so that what follows on the line would leave its columns.
pub(crate) const UNJOINED: &str = "'liga' off, 'calt' off";

/// The styles of the parts of nsh-base's `diff_view`, which draws them in its own colours otherwise: on `well`, its
/// text in `text`, its line numbers in `quiet`, the lines added on `added`, and the lines removed on `removed`.
pub(crate) fn diff() -> DiffViewStyles {
    let part = |style: StyleRefinement| Some(PartStyle(style.into()));
    let (well, text_ink, quiet) = (
        colour(|theme| theme.well),
        colour(|theme| theme.text),
        colour(|theme| theme.quiet),
    );
    let mut styles = DiffViewStyles::default();

    styles.side = part(
        StyleRefinement::default()
            .bg(well)
            .text_color(text_ink)
            .font_feature_settings(UNJOINED),
    );
    styles.gutter = part(StyleRefinement::default().bg(well));
    styles.line_number = part(StyleRefinement::default().text_color(quiet));
    styles.line_added = part(StyleRefinement::default().bg(colour(|theme| theme.added)));
    styles.line_deleted = part(StyleRefinement::default().bg(colour(|theme| theme.removed)));
    styles.indicator_added = part(StyleRefinement::default().text_color(text_ink));
    styles.indicator_deleted = part(StyleRefinement::default().text_color(text_ink));
    styles.separator = part(
        StyleRefinement::default()
            .bg(colour(|theme| theme.panel))
            .text_color(quiet)
            // It quotes a line of the file, outside of the side.
            .font_feature_settings(UNJOINED),
    );
    styles.line_selected = part(StyleRefinement::default().bg(colour(|theme| theme.selected)));
    styles
}

/// The space above the first line of a `diff_view`, and below its last one.
pub(crate) fn diff_inset() -> EdgeInsets {
    EdgeInsets {
        top: px(14.0),
        bottom: px(24.0),
        ..EdgeInsets::default()
    }
}

/// The head of a piece of a `diff_view` whose patch has several, which nsh draws in its own colours otherwise: `path`,
/// in `quiet`, on `panel`. It is in no side of the diff, so it takes [`UNJOINED`] itself.
pub(crate) fn diff_head(path: SharedString) -> Text {
    text(path)
        .px(px(12.0))
        .bg(colour(|theme| theme.panel))
        .text_color(colour(|theme| theme.quiet))
        .font_feature_settings(UNJOINED)
}

/// A row of a page over a line, such as a workflow or a setting: what it holds is the caller's.
pub(crate) fn lined() -> View {
    view()
        .py(px(18.0))
        .border_t_1()
        .border_t_color(colour(|theme| theme.line))
}

/// A dot of 10 points in `ink`, or a ring of it when it is not `filled`: the mark of a status or of the stream. Screen
/// readers do not hear it: the text beside it says what it marks.
pub(crate) fn dot(ink: AdaptiveColor, filled: bool) -> View {
    view()
        .accessibility_elements_hidden(true)
        .w(px(10.0))
        .h(px(10.0))
        .flex_shrink(0.0)
        .rounded_full()
        .border(px(2.5))
        .border_color(ink)
        .style_with(move |style| if filled { style.bg(ink) } else { style })
}

/// How many things wait for the user, `count`, in `attention`, in a ring of the same.
pub(crate) fn badge(count: impl Fn() -> usize + 'static) -> View {
    let attention = colour(|theme| theme.attention);

    view()
        .min_w(px(22.0))
        .px(px(6.0))
        .rounded(px(11.0))
        .border(px(1.5))
        .border_color(attention)
        .items_center()
        .child(
            text(move || count().to_string())
                .text_size(px(13.0))
                .font_weight(FontWeight::BOLD)
                .text_color(attention),
        )
}

/// An option of a list that filters, nsh-base's `radio`, named `label`, which says it in `quiet`, then `count` at its
/// end: once it is the `checked` one, in `text`, on `panel`.
pub(crate) fn filter(
    label: impl Fn() -> String + Clone + 'static,
    count: impl Fn() -> String + 'static,
    checked: impl Fn() -> bool + Clone + 'static,
) -> RadioElement {
    let (quiet, text_ink) = (colour(|theme| theme.quiet), colour(|theme| theme.text));
    let ground = colour(|theme| theme.panel);
    let inked = checked.clone();
    let name = label.clone();

    radio()
        .checked(checked)
        .accessibility_label(move || Some(SharedString::from(name())))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .min_h(px(40.0))
        .px(px(12.0))
        .rounded(px(CORNER))
        .checked_style(move |style| style.bg(ground))
        .active(|style| style.opacity(0.85))
        .child(text(label).text_color(move || if inked() { text_ink } else { quiet }))
        .child(text(count).text_size(px(13.0)).text_color(quiet))
}

/// An option of a set, nsh-base's `radio`, which says `label`: in an edge, and once it is the one checked, on
/// `selected`, in an edge of the colour that `tone` gives. It is dimmed while it takes no press.
pub(crate) fn option(label: String, tone: fn(&Theme) -> Colour) -> RadioElement {
    let (selected, tone) = (colour(|theme| theme.selected), colour(tone));

    radio()
        .min_h(px(PRESS))
        .px(px(14.0))
        .py(px(9.0))
        .justify_center()
        .rounded(px(CORNER))
        .border(px(1.5))
        .border_color(colour(|theme| theme.edge))
        .checked_style(move |style| style.bg(selected).border_color(tone))
        .active(|style| style.opacity(0.85))
        .disabled_style(|style| style.opacity(0.45))
        .child(
            text(label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colour(|theme| theme.text)),
        )
}
