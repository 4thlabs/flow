//! The places of flow, and how many the runs take.

use nsh_core::prelude::*;

use crate::runs::taken;
use crate::store;
use crate::theme::colour;

/// `Places`, then a box for each place, filled for those taken, and how many are: nothing while flow has not said its
/// places.
pub(super) fn places() -> impl IntoElement {
    let working = colour(|theme| theme.working);
    let edge = colour(|theme| theme.edge);

    dynamic(move || {
        let parallel = store::parallel()?;
        let taken = taken(&store::runs());
        let boxes = (0..parallel.count).map(move |place| {
            let filled = place < taken;

            view()
                .w(px(16.0))
                .h(px(10.0))
                .rounded(px(3.0))
                .border(px(1.5))
                .border_color(if filled { working } else { edge })
                .style_with(move |style| if filled { style.bg(working) } else { style })
        });

        Some(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .label(format!("{taken} of {} places taken", parallel.count))
                .child(text("Places"))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_row()
                                .gap(px(3.0))
                                .accessibility_elements_hidden(true)
                                .children(boxes),
                        )
                        .child(text(format!("{taken} of {}", parallel.count))),
                ),
        )
    })
}
