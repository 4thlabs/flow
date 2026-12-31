//! The settings of flow, from its file.

use std::error::Error;
use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::TokenHash;

/// What the file of the settings holds. A relative path starts from the folder of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Where flow listens, on this machine only.
    pub listen: SocketAddr,
    /// The folder of the workflows.
    pub workflows: PathBuf,
    /// The folder where the runs are kept.
    pub runs: PathBuf,
    /// How many runs work at once, until the maintainer wants another number.
    pub parallel: u32,
    /// The language of the maintainer.
    pub language: String,
    /// The program of Orca: its path, or its name in the `PATH`.
    pub orca: PathBuf,
    /// The folder of the page that `cargo quoll build` writes, `web/dist`, which flow serves. Left out, it serves none.
    #[serde(default)]
    pub page: Option<PathBuf>,
    /// The SHA-256 of the token of flow, in hex, as `flow token` gives it. Left out, every route of the runs refuses.
    #[serde(default)]
    pub token_hash: Option<TokenHash>,
}

/// Why the settings cannot be used, with their file.
#[derive(Debug)]
pub struct SettingsError(String);

impl Settings {
    /// Reads the settings in `file`.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, is wrong, has flow listen to other machines, or names a page with no `index.html`.
    pub fn read(file: &Path) -> Result<Self, SettingsError> {
        let wrong = |why: String| SettingsError(format!("{}: {why}", file.display()));
        let text = std::fs::read_to_string(file).map_err(|error| wrong(error.to_string()))?;
        let mut settings: Self = toml::from_str(&text).map_err(|error| wrong(error.to_string()))?;
        let folder = file.parent().unwrap_or(Path::new(""));

        // Who reaches flow can have an agent run any command: it asks for no password.
        if !settings.listen.ip().is_loopback() {
            let why = "other machines could reach flow: `listen` takes 127.0.0.1 or [::1]";

            return Err(wrong(why.to_owned()));
        }

        settings.workflows = folder.join(settings.workflows);
        settings.runs = folder.join(settings.runs);
        settings.page = settings.page.map(|page| folder.join(page));

        // Checked before flow opens its runs, rather than once it serves.
        if let Some(page) = &settings.page {
            let index = page.join("index.html");

            if !index.is_file() {
                let why = format!(
                    "`page` has no {}: build the page with `cargo quoll build`, or leave `page` out",
                    index.display()
                );

                return Err(wrong(why));
            }
        }

        // A name alone is looked for in the `PATH`.
        if settings.orca.components().count() > 1 {
            settings.orca = folder.join(settings.orca);
        }

        Ok(settings)
    }
}

impl SettingsError {
    pub(crate) fn new(why: &str) -> Self {
        Self(why.to_owned())
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for SettingsError {}
