//! What a panel of the open run reads of flow on its own, beside what the stream feeds: its read, made while someone
//! can see the panel, and what it draws of it, which stays while it is read again.

use std::future::Future;

use flow_api::{ApiClient, Run};
use nsh_core::prelude::*;

use crate::act::Caller;
use crate::look;
use crate::store;
use crate::theme::colour;
use crate::{live, token};

/// What a panel reads of its run, or why it did not read it.
pub(super) type Read<T> = Resource<T, String>;

/// The read of `run` by `load`, made as the panel shows, then again at each change of that run that the stream tells.
/// nsh keeps what the last one gave meanwhile, and after a failure. While the run is not `is_seen`, nothing is read,
/// not even by a `refetch`: the read on its way is dropped, and the panel reads again once the run is seen. A token
/// that flow refuses is forgotten, and the UI asks for another one. With no caller of flow, as before flow has
/// answered, nothing is read.
pub(super) fn read<T, Fut>(
    run: Run,
    is_seen: Memo<bool>,
    load: impl Fn(ApiClient, Run) -> Fut + 'static,
) -> Read<T>
where
    T: 'static,
    Fut: Future<Output = Result<T, quoll::Error>> + 'static,
{
    let api = use_context::<Caller>().map(|caller| caller.api().clone());
    let name = run.name.clone();
    // A change of another run tells nothing of this one, and a resource loads again each time its source runs.
    let told = computed(move || store::told(&name));

    resource(
        move || {
            if !is_seen.get() {
                return None;
            }

            told.get();
            api.clone()
        },
        move |api, _| {
            let loaded = load(api, run.clone());

            async move {
                loaded.await.map_err(|error| {
                    let why = live::said(&error);

                    if live::is_refused(&error) {
                        token::refused(&why);
                    }

                    why
                })
            }
        },
    )
}

/// What `drawn` makes of what `read` gives, made once, when the first read ends: it follows the next ones by the value
/// it is given, so that what the user opened in it stays open, at its place. Why the last read failed shows above it,
/// in `attention`, until one works.
pub(super) fn shown<T, E>(read: Read<T>, drawn: impl Fn(Memo<T>) -> E + 'static) -> AnyElement
where
    T: Clone + Default + PartialEq + 'static,
    E: IntoElement,
{
    let is_read = computed(move || read.with(|value| value.is_some()));

    view()
        .flex_grow(1.0)
        .child(dynamic(move || {
            read.error().map(|why| {
                look::plain(why)
                    .px(px(look::MARGIN))
                    .py(px(look::TOP))
                    .text_color(colour(|theme| theme.attention))
            })
        }))
        .child(when(
            move || is_read.get(),
            move || drawn(computed(move || read.get().unwrap_or_default())),
        ))
        .into_element()
}
