//! The root of the UI, and its window.

use flow_api::Theme;
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

use crate::feed::Feed;
use crate::fonts;
use crate::frame::frame;

/// The UI's root: the window `main`, which shows the frame, drawn with the theme and the fonts of flow.
///
/// The frame has no run yet, and its stream is not answered: the second part of #118 feeds the runs, the places and
/// the feed from the stream of flow.
#[component]
pub fn App() -> impl IntoElement {
    provide_context(Theme::default());
    fonts::register();

    let runs = signal(Vec::new());
    let parallel = signal(None);
    let feed = signal(Feed::Connecting);

    // One declaration everywhere: off the desktops, `window()` shows its content in the app's one surface.
    app_window()
        .id("main")
        .content(move || frame(runs.read_only(), parallel.read_only(), feed.read_only()))
}
