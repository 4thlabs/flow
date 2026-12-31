//! The root of the UI, and its window.

use flow_api::Theme;
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

use crate::fonts;
use crate::shell::shell;

/// The UI's root: the window `main`, which shows the shell, drawn with the theme and the fonts of flow.
///
/// The store has no run yet, and its stream is not answered: the second part of #118 feeds the runs, the places and
/// the feed from the stream of flow.
#[component]
pub fn App() -> impl IntoElement {
    provide_context(Theme::default());
    fonts::register();

    // One declaration everywhere: off the desktops, `window()` shows its content in the app's one surface.
    app_window().id("main").content(shell)
}
