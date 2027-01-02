//! The conversation of an agent as flow serves it, whatever runner gives it: its texts bounded, with the words of
//! the user told from flow's own, and followed as it grows. Nothing in it is masked, and flow never logs it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use flow_api::{By, ConversationEntry, ConversationEvent, ConversationPart, EditedFile, Piece};
use uuid::Uuid;

use crate::journal::{Journal, MAINTAINER, What};
use crate::run::{RunError, Talks, blocking, lock};
use crate::runner::{Host, Runner};

/// The longest text of an entry, in bytes.
pub const TEXT: usize = 16 * 1024;

/// The longest patch of an edit, in bytes.
pub const PATCH: usize = 64 * 1024;

/// The most paths of a [`ConversationEvent::MoreEdits`].
pub const PATHS: usize = 100;

/// The time between two reads of a conversation that is followed, once it has given what it holds.
pub const AGAIN: Duration = Duration::from_millis(250);

/// Which part of a conversation to read. A place is 0, or the `first` or the `next` of a part that was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// The part that begins at the place.
    From(u64),
    /// The part that ends at the place.
    Before(u64),
    /// The part that ends where the conversation does, at the last of its whole lines.
    Last,
}

/// `part` with its texts bounded, and the words of the user told from flow's own. Each text is cut past [`TEXT`], at a
/// character. A patch is left out past [`PATCH`] instead, as a part of a patch is not one, and the paths of the other
/// files that a tool changed are counted past [`PATHS`]. Words whose text, trimmed,
/// is one of `words`, the user's, are theirs, and so are those that end with them after a blank line: the first message
/// of a new conversation that goes on with the user's words.
pub(crate) fn bound(part: ConversationPart, words: &[String]) -> ConversationPart {
    let entries = part.entries.into_iter().map(|entry| ConversationEntry {
        what: bound_event(entry.what, words),
        ..entry
    });

    ConversationPart {
        entries: entries.collect(),
        ..part
    }
}

fn bound_event(event: ConversationEvent, words: &[String]) -> ConversationEvent {
    match event {
        ConversationEvent::Text { text } => ConversationEvent::Text { text: cut(text) },
        ConversationEvent::Tool { id, name, input } => ConversationEvent::Tool {
            id,
            name,
            input: cut(input),
        },
        ConversationEvent::Result { tool, text, error } => ConversationEvent::Result {
            tool,
            text: cut(text),
            error,
        },
        ConversationEvent::Edit { tool, file } => ConversationEvent::Edit {
            tool,
            file: bound_file(file),
        },
        ConversationEvent::MoreEdits {
            tool,
            mut paths,
            left_out,
        } => {
            let past = paths.len().saturating_sub(PATHS) as u64;

            paths.truncate(PATHS);

            ConversationEvent::MoreEdits {
                tool,
                paths: paths.into_iter().map(bound_path).collect(),
                left_out: left_out + past,
            }
        }
        ConversationEvent::Words { text, by } => {
            let said = text.text.trim();
            // A new conversation that begins with the user's words reads the prompt of its task first, then them.
            let is_users = words.iter().any(|words| {
                said == words
                    || said.strip_suffix(words.as_str()).is_some_and(|before| {
                        before.trim_end_matches([' ', '\t']).ends_with("\n\n")
                    })
            });

            ConversationEvent::Words {
                text: cut(text),
                by: match is_users {
                    true => By::User,
                    false => by,
                },
            }
        }
        ConversationEvent::End => ConversationEvent::End,
    }
}

fn bound_file(file: EditedFile) -> EditedFile {
    EditedFile {
        path: bound_path(file.path),
        patch: file.patch.filter(|patch| patch.len() <= PATCH),
        ..file
    }
}

/// `path` cut past [`TEXT`], which no path of a system reaches.
fn bound_path(path: String) -> String {
    let path = Piece {
        text: path,
        left_out: 0,
    };

    cut(path).text
}

/// `piece` cut past [`TEXT`] at a character, with what the runner cut already.
fn cut(piece: Piece) -> Piece {
    let mut text = piece.text;
    let end = text.floor_char_boundary(TEXT);
    let left_out = (text.len() - end) as u64;

    text.truncate(end);

    Piece {
        text,
        left_out: piece.left_out + left_out,
    }
}

/// Where a run keeps the words of its user: its journal, and the words being sent, until the journal holds them.
#[derive(Debug, Clone)]
pub(crate) struct Voices {
    pub(crate) journal: Arc<Mutex<Journal>>,
    /// The words that the run sends to an agent, trimmed, from before the send until the journal holds them: the
    /// agent may write them in its conversation before. Those that may have reached it with no answer stay.
    pub(crate) saying: Arc<Mutex<Vec<String>>>,
}

/// The part of the conversation `id` of an agent in `worktree` that `reading` says, as `runner` reads it, its texts
/// bounded, with the words of the user in `voices` told from flow's own.
///
/// # Errors
///
/// When the runner cannot read it.
async fn part<H: Host>(
    runner: &Runner<H>,
    worktree: &Path,
    id: Uuid,
    voices: Voices,
    reading: Reading,
) -> Result<ConversationPart, RunError> {
    let part = runner.read(worktree, id, reading).await;
    let part = part.map_err(RunError::Runner)?;
    let has_words = part
        .entries
        .iter()
        .any(|entry| matches!(entry.what, ConversationEvent::Words { .. }));
    let words = match has_words {
        true => users_words(voices).await,
        false => Vec::new(),
    };

    Ok(bound(part, &words))
}

/// The words of the user in `voices`, trimmed: their messages, their answers, and what they said with a restart, and
/// those being sent.
async fn users_words(voices: Voices) -> Vec<String> {
    let words = blocking(move || {
        // Those being sent first: words that leave them are in the journal already.
        let saying = lock(&voices.saying).clone();
        let journal = lock(&voices.journal);
        let entries = journal.entries().iter();
        let by_user = entries.filter(|entry| entry.from == MAINTAINER);
        let words = by_user.filter_map(|entry| match &entry.what {
            What::Message { words, .. }
            | What::Answer { words, .. }
            | What::Restart { words, .. } => Some(words.trim().to_owned()),
            What::Report { .. } | What::Lost { .. } => None,
        });

        let words = words.filter(|words| !words.is_empty());

        Ok(saying.into_iter().chain(words).collect())
    });

    words
        .await
        .expect("a read of the journal does not panic, and the runtime runs while it is awaited")
}

/// The conversation `id` of a run, followed from a place: each part that [`Following::next`] gives goes on from the
/// one before it, with no entry missed nor given twice.
///
/// It does nothing between two calls of [`Following::next`]: no task, no timer. With nobody reading, flow does no work
/// for it.
#[derive(Debug)]
pub struct Following<H> {
    runner: Runner<H>,
    worktree: PathBuf,
    id: Uuid,
    voices: Voices,
    /// What its run shows of its conversations, while the run is in the list: once it has left it, as cleaned, the
    /// following ends.
    run: Weak<Mutex<Talks>>,
    /// Where the next part begins.
    from: u64,
    /// Whether the conversation gave all that it holds: the next read waits for [`AGAIN`] first.
    is_read: bool,
    /// Whether a read failed: the following is over.
    is_over: bool,
}

impl<H: Host> Following<H> {
    pub(crate) fn new(
        runner: Runner<H>,
        worktree: PathBuf,
        id: Uuid,
        voices: Voices,
        run: Weak<Mutex<Talks>>,
        from: u64,
    ) -> Self {
        Self {
            runner,
            worktree,
            id,
            voices,
            run,
            from,
            is_read: false,
            is_over: false,
        }
    }

    /// The part that `reading` says, wherever the following is, with no wait: it may hold no entry. It does not move
    /// on.
    ///
    /// # Errors
    ///
    /// When the runner cannot read the conversation.
    pub(crate) async fn read(&self, reading: Reading) -> Result<ConversationPart, RunError> {
        part(
            &self.runner,
            &self.worktree,
            self.id,
            self.voices.clone(),
            reading,
        )
        .await
    }

    /// One read from where it is, with no wait: the part, when it holds entries. It moves on past it either way, as
    /// [`Following::next`] does.
    ///
    /// # Errors
    ///
    /// When the runner cannot read the conversation, such as from a place that is none: it does not move on.
    pub async fn step(&mut self) -> Result<Option<ConversationPart>, RunError> {
        let part = self.read(Reading::From(self.from)).await?;

        // Only once nothing else is awaited: a call dropped before it gives the part again.
        self.from = part.next;
        self.is_read = !part.more;
        Ok(Some(part).filter(|part| !part.entries.is_empty()))
    }

    /// The next part that holds entries: at once while the conversation holds more than one part gave,
    /// then once it grows, which it sees by reading it again every [`AGAIN`]. A part with no entry, such as one of lines
    /// that the runner leaves out, is not given, but the next one goes on after it. `None` after an error, which ends
    /// the following. It can be dropped at any time, and misses nothing: the next one goes on from the `next` of the
    /// last part it gave. `None` too once the run has left the list, as cleaned: its conversations are no longer
    /// served.
    ///
    /// # Errors
    ///
    /// When the runner cannot read the conversation: the following is then over.
    pub async fn next(&mut self) -> Option<Result<ConversationPart, RunError>> {
        while !self.is_over {
            if self.is_read {
                tokio::time::sleep(AGAIN).await;
            }

            if self.run.strong_count() == 0 {
                self.is_over = true;

                return None;
            }

            match self.step().await {
                Ok(Some(part)) => return Some(Ok(part)),
                Ok(None) => {}
                Err(error) => {
                    self.is_over = true;

                    return Some(Err(error));
                }
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use flow_api::Edited;

    use super::*;

    fn entry(what: ConversationEvent) -> ConversationPart {
        ConversationPart {
            entries: vec![ConversationEntry {
                place: 0,
                at: None,
                what,
            }],
            first: 0,
            next: 1,
            more: false,
        }
    }

    fn bound_one(what: ConversationEvent, words: &[String]) -> ConversationEvent {
        let mut part = bound(entry(what), words);

        part.entries.remove(0).what
    }

    #[test]
    fn a_text_is_cut_with_what_the_runner_cut() {
        let text = Piece {
            text: "a".repeat(TEXT + 10),
            left_out: 5,
        };
        let ConversationEvent::Text { text } = bound_one(ConversationEvent::Text { text }, &[])
        else {
            panic!("a text");
        };

        assert_eq!((text.text.len(), text.left_out), (TEXT, 15));
    }

    #[test]
    fn a_patch_past_its_bound_is_left_out() {
        let edit = |patch: String| ConversationEvent::Edit {
            tool: "t".to_owned(),
            file: EditedFile {
                path: "a.env".to_owned(),
                change: Edited::Changed,
                added: 1,
                removed: 0,
                patch: Some(patch),
            },
        };
        let patch = |what| match what {
            ConversationEvent::Edit { file, .. } => file.patch,
            what => panic!("{what:?}"),
        };

        assert_eq!(
            patch(bound_one(edit("+a\n".to_owned()), &[])).as_deref(),
            Some("+a\n")
        );
        assert_eq!(patch(bound_one(edit("+a\n".repeat(PATCH)), &[])), None);
    }

    #[test]
    fn the_paths_past_their_bound_are_counted() {
        let edits = |count: usize, left_out| ConversationEvent::MoreEdits {
            tool: "t".to_owned(),
            paths: (0..count).map(|n| format!("{n}.rs")).collect(),
            left_out,
        };

        assert_eq!(bound_one(edits(PATHS, 0), &[]), edits(PATHS, 0));
        assert_eq!(bound_one(edits(PATHS + 20, 3), &[]), edits(PATHS, 23));
    }

    #[test]
    fn only_the_words_of_the_user_are_theirs() {
        let words = |text: &str| ConversationEvent::Words {
            text: Piece {
                text: text.to_owned(),
                left_out: 0,
            },
            by: By::Flow,
        };
        let by = |what| match what {
            ConversationEvent::Words { by, .. } => by,
            what => panic!("{what:?}"),
        };
        let users = ["Look at x.".to_owned()];

        assert_eq!(by(bound_one(words("\nLook at x. "), &users)), By::User);
        assert_eq!(by(bound_one(words("Look at x. Then y."), &users)), By::Flow);

        // After the prompt of a task, in a new conversation, and never at the end of another text.
        assert_eq!(
            by(bound_one(words("Write.\n\nLook at x.\n"), &users)),
            By::User
        );
        assert_eq!(by(bound_one(words("Write. Look at x."), &users)), By::Flow);
        assert_eq!(by(bound_one(words("Write.\nLook at x."), &users)), By::Flow);

        // Words that begin with blanks, which a trim of their own takes away.
        assert_eq!(
            by(bound_one(words("Write.\n\n \tLook at x."), &users)),
            By::User
        );
    }
}
