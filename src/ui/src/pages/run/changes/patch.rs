//! A file as nsh's `DiffView` draws its patch, in flow's colours, those of `look::diff`: one column, with `+` and `−`
//! before the lines that change. No colour of nsh's theme shows: its syntax colours and its tints are off.

use nsh_base::{DiffFile, DiffIndicators, DiffInline, DiffLayout, DiffViewEvent, diff_view};
use nsh_core::prelude::*;

use crate::look;

/// The file of `patch`, which it follows: nsh keeps where it is scrolled while its patch changes. It is as tall as its
/// lines, and at most as the window: a longer one scrolls within it. `is_several` says that the patch is of more than
/// one piece, whose headers nsh draws in its own colours unless flow does.
pub(super) fn patch(
    patch: impl Fn() -> SharedString + 'static,
    is_several: bool,
) -> impl IntoElement {
    let rows = signal(None::<Points>);

    diff_view()
        .test_id("patch")
        .patch(move || Some(patch()))
        .highlighting(false)
        .layout(DiffLayout::Unified)
        .indicators(DiffIndicators::Classic)
        .inline(DiffInline::None)
        // nsh's own tints, of its theme, in the gutter too: the rows take flow's from their parts.
        .background(false)
        .styles(look::diff())
        .content_inset(look::diff_inset())
        .when(is_several, |diff| {
            diff.render_file_header(|file: &DiffFile| look::diff_head(file.path.clone()))
        })
        .on_scroll(move |event: &DiffViewEvent| {
            if let DiffViewEvent::Scroll(_, content, _) = event {
                rows.set(Some(content.height));
            }
        })
        .w_full()
        .style_with(move |style| {
            let tallest = window().height;

            style.h(rows.get().map_or(tallest, |rows| rows.min(tallest)))
        })
}
