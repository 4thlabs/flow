//! How flow reaches the maintainer: the trait [`Channel`], and [`OrcaMail`], which writes to one of their sessions.

mod orca;

use std::error::Error;
use std::fmt;

use crate::news::News;

pub use orca::OrcaMail;

/// Brings the news of the runs to the maintainer.
pub trait Channel: Send + Sync + 'static {
    /// Tells `news` to the maintainer.
    ///
    /// # Errors
    ///
    /// When it did not reach them.
    fn tell(&self, news: &News) -> impl Future<Output = Result<(), ChannelError>> + Send;
}

/// Why the maintainer was not told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelError(pub(crate) String);

impl fmt::Display for ChannelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for ChannelError {}
