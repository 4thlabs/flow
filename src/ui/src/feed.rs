//! Where the stream of the runs is, which the frame says.

/// Where the stream of the runs is. The UI's own: flow does not send it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the second part of #118 sets `Live` and `Lost` from the stream, and only the tests do here"
    )
)]
pub(crate) enum Feed {
    /// The stream is not answered yet, or the runs not read yet.
    Connecting,
    /// The runs are read, and their changes come.
    Live,
    /// The stream failed, for this reason: it is called again after a wait.
    Lost(String),
}
