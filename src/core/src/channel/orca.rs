//! [`OrcaMail`], the channel to the session that the maintainer joined flow from, by the mail of Orca.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::Mutex;

use super::{Channel, ChannelError};
use crate::news::News;
use crate::orca::{Program, flag, yes};

/// The longest mail, in bytes. It goes in one argument, and Linux takes none over 128 KiB.
const LONGEST: usize = 100 * 1024;

/// What is left of the end of a longer one.
const END: usize = 1024;

/// Writes to the last session that joined.
///
/// The mail of Orca waits while the maintainer types: a text typed in their terminal would be sent with what they have
/// begun to write.
#[derive(Debug, Clone)]
pub struct OrcaMail {
    program: Program,
    file: PathBuf,
    /// One session is kept at a time, as they share the file that is written first.
    keeping: Arc<Mutex<()>>,
}

impl OrcaMail {
    /// Calls `program`: `orca`, or its path. The terminal of the session is kept in `file`, for the next start of flow.
    pub fn new(program: impl Into<PathBuf>, file: impl Into<PathBuf>) -> Self {
        Self {
            program: Program(program.into()),
            file: file.into(),
            keeping: Arc::default(),
        }
    }

    /// Writes from now on to the session in `terminal`, by its name in Orca.
    ///
    /// # Errors
    ///
    /// When Orca has no such terminal, or it cannot be kept.
    pub async fn join(&self, terminal: &str) -> Result<(), ChannelError> {
        self.check(terminal).await?;

        let _keeping = self.keeping.lock().await;

        // In one step, as the file may be read at the same time.
        let new = self.file.with_extension("new");
        let kept = match tokio::fs::write(&new, terminal).await {
            Ok(()) => tokio::fs::rename(&new, &self.file).await,
            error => error,
        };

        kept.map_err(|error| ChannelError(format!("{}: {error}", self.file.display())))
    }

    /// Orca takes a mail for a closed terminal too, and nobody reads it.
    async fn check(&self, terminal: &str) -> Result<(), ChannelError> {
        let shown = self
            .program
            .call(["terminal", "show"], &[flag("--terminal=", terminal)])
            .await;
        let is_there = shown.and_then(|shown| yes(&shown, "/terminal/connected"));

        match is_there {
            Ok(true) => Ok(()),
            Ok(false) => Err(ChannelError(format!("the terminal {terminal} is closed"))),
            Err(error) => Err(ChannelError(format!("the terminal {terminal:?}: {error}"))),
        }
    }
}

impl Channel for OrcaMail {
    async fn tell(&self, news: &News) -> Result<(), ChannelError> {
        let terminal = match tokio::fs::read_to_string(&self.file).await {
            Ok(terminal) => terminal,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(ChannelError("no session has joined flow".to_owned()));
            }
            Err(error) => {
                let file = self.file.display();

                return Err(ChannelError(format!("{file}: {error}")));
            }
        };

        self.check(&terminal).await?;

        // A mail needs a terminal that sends it, and flow has none: the session writes to itself.
        let mail = [
            flag("--from=", &terminal),
            flag("--to=", &terminal),
            "--type=question".into(),
            flag("--subject=", &news.run),
            flag("--body=", fitting(news.to_string())),
        ];
        let sent = self.program.call(["orchestration", "send"], &mail).await;

        sent.map(drop)
            .map_err(|error| ChannelError(error.to_string()))
    }
}

/// `text`, with its middle cut when it is too long. Its end says what to do with it.
fn fitting(text: String) -> String {
    if text.len() <= LONGEST {
        return text;
    }

    let start = text.floor_char_boundary(LONGEST - END);
    let end = text.ceil_char_boundary(text.len() - END);

    format!(
        "{}\n[cut here: `runs_show` gives it whole]\n{}",
        &text[..start],
        &text[end..]
    )
}
