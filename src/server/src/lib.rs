//! The server of flow: it implements the contract of `flow-api`, on the engine of `flow-core`. It also tests a
//! workflow, with `flow-test`.

mod app;
mod cli;
mod flow;
mod look;
mod runs;
mod settings;
mod task;
mod terminals;
mod test;
mod token;
mod turns;
mod utils;
mod window;
mod workflows;

pub(crate) use app::{AGENTS, MAINTAINER, TURNS, forward, remote, router, server};
pub use app::{App, api};
pub use cli::{Cli, Command, Serve, Test, Window};
pub use flow::Flow;
pub use settings::{ForgeSettings, Settings, SettingsError, UiSettings};
pub use test::{TestError, test};
pub(crate) use token::token;
pub use token::{TokenHash, User, print_token};
pub(crate) use window::FLOW_TOKEN;
pub use window::window;
