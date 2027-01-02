//! The root of the UI, and its window.

use flow_api::{ApiClient, Theme};
use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

use crate::act::Caller;
use crate::shell::{At, shell};
use crate::{address, clock, fonts, live, look, pages, token};

/// The UI's root: the window `main`, drawn with the fonts of flow. A page that was not launched with its client asks
/// for the token first. Until flow answers, the shell is drawn with the theme of flow-api, and its line says why; once
/// it has, with the theme of flow, on the runs that the stream feeds, and its parts call flow with the caller of the
/// context, `use_context::<Caller>()`, and ask the stream for older entries of a story with its `live::Reader`: none
/// before flow has answered.
#[component]
pub fn App() -> impl IntoElement {
    fonts::register();
    clock::tick();

    // One declaration everywhere: off the desktops, `window()` shows its content in the app's one surface.
    app_window().id("main").attributes(own_bar()).content(root)
}

/// A window whose title bar is the first line of its columns, `look::bar`: the system draws its buttons alone, in the
/// middle of that line. Its title stays the one of the app.
fn own_bar() -> WindowAttributes {
    let mut bar = TitleBarOptions::default();

    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(look::bar_height()));

    let mut attributes = WindowAttributes::default();

    attributes.title_bar = Some(bar);
    attributes
}

/// The token page, the shell while flow is called, or the shell live.
fn root() -> impl IntoElement {
    // A window launched with its client sends its own token: an empty one stands for it.
    let token = move || match address::launched() {
        true => Some(String::new()),
        false => token::given(),
    };
    let connected = resource(token, |token, _| async move {
        let (api, theme) = live::connect(token.clone()).await?;

        Ok::<_, String>(Connected { token, api, theme })
    });

    let at = At::first();

    dynamic(move || {
        let Some(token) = token() else {
            return untracked(|| {
                look::dress(Theme::default());
                pages::token()
            })
            .into_element();
        };

        // A client made for a token that flow refused since is not this one's.
        match connected.get().filter(|connected| connected.token == token) {
            Some(Connected { api, theme, .. }) => untracked(move || {
                // What the region makes, the task that follows the runs among them, ends with it.
                look::dress(theme);
                provide_context(Caller::here(api.clone()));
                live::follow(api);
                shell(at)
            })
            .into_element(),
            None => untracked(move || {
                look::dress(Theme::default());
                shell(at)
            })
            .into_element(),
        }
    })
}

/// What flow answered, and the token it took.
#[derive(Debug, Clone)]
struct Connected {
    token: String,
    api: ApiClient,
    theme: Theme,
}
