//! The places of flow, and how many the runs take.

use nsh_core::prelude::*;

use crate::runs::taken;
use crate::store;
use crate::theme::colour;

/// A box for each place, filled for those taken, then how many are: nothing while flow has not said its places.
pub(crate) fn places() -> impl IntoElement {
    let working = colour(|theme| theme.working);
    let edge = colour(|theme| theme.edge);
    let quiet = colour(|theme| theme.quiet);

    view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .ml(auto())
        .child(dynamic(move || {
            let Some(parallel) = store::parallel() else {
                return Vec::new();
            };
            let taken = taken(&store::runs());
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
