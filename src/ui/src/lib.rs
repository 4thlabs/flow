//! The UI of flow in nsh: one source for the window and the page. `nsh run`, `nsh package` and `nsh test` make the
//! runner of each target, and mount [`App`], which `nsh.json` names. Every colour comes from the theme that flow gives,
//! and the UI shows the runs as flow-api gives them, live, from the stream of flow. A program that opens the UI in a
//! window gives it its client first, with [`launched_with`].

mod act;
mod address;
mod app;
mod clock;
mod columns;
mod components;
mod fonts;
mod kept;
mod layout;
mod live;
mod look;
mod pages;
mod panels;
mod points;
mod runs;
#[cfg(test)]
mod scene;
mod shell;
mod store;
mod theme;
mod token;

pub use address::launched_with;
pub use app::App;

// Linked for its version alone, which Cargo.toml pins: nsh runs the `wasm-bindgen` CLI of this one on the web runtime.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen as _;

/// The UI's components, for `nsh`, which describes them, and for a TSX entry, which would import them.
#[nsh_core::prelude::native_module("flow/native")]
fn native(registry: &mut nsh_core::prelude::Registry) {
    registry.register::<App>();
}
