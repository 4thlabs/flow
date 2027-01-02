//! A program in a pseudo-terminal: what is typed in it, what it prints, its size and its end. It knows neither the
//! program nor who uses it. What goes through it is never logged, nor shown by a `Debug`.

use std::collections::VecDeque;
use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::io::{self, Cursor};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::time::Duration;

use flow_api::{TerminalEnd, TerminalSize};
use pty_process::{Command, OwnedReadPty, OwnedWritePty, Pty};
use rustix::termios::{InputModes, OptionalActions, tcgetattr, tcsetattr};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Child;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::timeout;

use self::passed::Passed;

mod passed;

/// The least that a terminal keeps of what its program printed, in bytes: its last ones, or all of them when there are
/// fewer.
pub const KEPT: usize = 1024 * 1024;

/// How much more than [`KEPT`] a terminal keeps before it lets the oldest bytes go, all at once. Were each byte printed
/// to push one out, the first byte kept would be gone before who skips to it reads it.
const AHEAD: usize = KEPT / 4;

/// The most bytes of one [`Printed`].
pub const PIECE: usize = 64 * 1024;

/// How long the program of a terminal that is closed has to end, before it is killed.
pub const GRACE: Duration = Duration::from_secs(5);

/// How long the last bytes of a program are read after its end. The system may give them just after it, and no end of
/// the output comes while a command in the background still holds the terminal.
const LAST: Duration = Duration::from_millis(250);

/// The variables that describe the terminal where flow was started, which is not the one of the program.
const OTHER_TERMINAL: [&str; 4] = ["COLUMNS", "LINES", "TERM_PROGRAM", "TERM_PROGRAM_VERSION"];

/// What a terminal starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Its name, found in the `PATH`, or its path.
    pub name: OsString,
    /// Its arguments.
    pub arguments: Vec<OsString>,
    /// The folder where it starts.
    pub folder: PathBuf,
    /// The names of the variables of flow's environment that it does not get. It gets the others, with the `TERM` and
    /// the `COLORTERM` of the terminal, and without those that describe the terminal where flow was started.
    pub without: Vec<OsString>,
}

/// Why a terminal does not do what it is asked.
#[derive(Debug)]
pub enum TerminalError {
    /// The program did not start.
    Start(OsString, io::Error),
    /// The program ended, or closed its terminal: it did not read all that was written.
    Unread,
    /// The place is after the last byte printed.
    Place {
        /// The place that was asked.
        asked: u64,
        /// The one after the last byte.
        next: u64,
    },
}

impl fmt::Display for TerminalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start(name, error) => write!(f, "{} did not start: {error}", name.display()),
            Self::Unread => f.write_str("the program no longer reads its terminal"),
            Self::Place { asked, next } => {
                write!(f, "the output has no place {asked}: it ends at {next}")
            }
        }
    }
}

impl Error for TerminalError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Start(_, error) => Some(error),
            _ => None,
        }
    }
}

/// A program in a pseudo-terminal. Dropped, it is closed as by [`Terminal::close`], with nobody to wait for it.
#[derive(Debug)]
pub struct Terminal {
    requests: mpsc::UnboundedSender<Request>,
    writes: mpsc::Sender<Write>,
    kept: watch::Receiver<Kept>,
}

impl Terminal {
    /// Starts `program` in a terminal of its own, of this size.
    ///
    /// # Errors
    ///
    /// When the program does not start, such as one that is not there, or in a folder that is not.
    ///
    /// # Panics
    ///
    /// Outside of a tokio runtime.
    pub fn open(program: Program, size: TerminalSize) -> Result<Self, TerminalError> {
        let (pty, child) = start(&program, size).map_err(|error| {
            let error = match error {
                pty_process::Error::Io(error) => error,
                error => io::Error::other(error),
            };

            TerminalError::Start(program.name, error)
        })?;
        let (requests, asked) = mpsc::unbounded_channel();
        // One at a time: who writes more than the program reads waits, rather than fill the memory.
        let (writes, written) = mpsc::channel(1);
        let (output, kept) = watch::channel(Kept::default());

        tokio::spawn(async move {
            let end = match hold(pty, child, asked, written, &output).await {
                Ok(status) => end(status),
                Err(error) => {
                    tracing::warn!("the program of a terminal is lost: {error}");

                    TerminalEnd::Lost
                }
            };

            output.send_modify(|kept| kept.end = Some(end));
        });

        Ok(Self {
            requests,
            writes,
            kept,
        })
    }

    /// Writes `bytes`, as typed, and waits until the terminal has them all. Two writes never mix: the second one waits
    /// for the first. Dropped while it waits, it has written either nothing or, in the end, all of them.
    ///
    /// # Errors
    ///
    /// When the program no longer reads its terminal: it may have read a part of them.
    pub async fn write(&self, bytes: Vec<u8>) -> Result<(), TerminalError> {
        let (done, is_done) = oneshot::channel();
        let write = Write {
            bytes: Cursor::new(bytes),
            done,
        };

        self.writes
            .send(write)
            .await
            .map_err(|_| TerminalError::Unread)?;

        tokio::select! {
            // First: a write that is done is so, whatever came after it.
            biased;
            written = is_done => written.map_err(|_| TerminalError::Unread),
            () = self.writes.closed() => Err(TerminalError::Unread),
        }
    }

    /// Changes its size, which the system tells to the program. It does nothing once the program has ended.
    pub fn resize(&self, size: TerminalSize) {
        // It fails only once the program has ended.
        let _ = self.requests.send(Request::Resize(size));
    }

    /// How many bytes its program has printed: the place after the last one.
    pub fn printed(&self) -> u64 {
        self.kept.borrow().next()
    }

    /// Its output from a place: the count of the bytes printed before it, since the start of the program. From a place
    /// that is no longer kept, it begins with a [`Skipped`].
    ///
    /// # Errors
    ///
    /// When the place is after the last byte printed.
    pub fn follow(&self, from: u64) -> Result<Output, TerminalError> {
        let next = self.printed();

        if from > next {
            return Err(TerminalError::Place { asked: from, next });
        }

        Ok(Output {
            kept: self.kept.clone(),
            place: from,
        })
    }

    /// How its program ended, once it has.
    pub fn end(&self) -> Option<TerminalEnd> {
        self.kept.borrow().end
    }

    /// Begins what [`Terminal::close`] does, and does not wait for it.
    pub(crate) fn hang_up(&self) {
        // It fails only once the program has ended.
        let _ = self.requests.send(Request::Close);
    }

    /// Ends its program as the close of any terminal does, with `SIGHUP`, kills it when it has not ended after
    /// [`GRACE`], and waits for its end. The program ends even when this is dropped. It does nothing once the program has
    /// ended.
    ///
    /// When flow itself was started with `SIGHUP` ignored, as by `nohup`, so does its program, as the system keeps it
    /// so: it is then killed after [`GRACE`], and a command that it started may stay.
    pub async fn close(&self) {
        self.hang_up();

        // An error is the end of the runtime, which kills the program.
        let _ = self.kept.clone().wait_for(|kept| kept.end.is_some()).await;
    }
}

/// The output of a terminal, followed from a place. It holds back neither the program, nor the end of the terminal.
///
/// Once the program and its commands have all closed their terminal, flow lets it go, even if one of them opens it
/// again: nothing more is read, nor written, until the program ends.
#[derive(Debug)]
pub struct Output {
    kept: watch::Receiver<Kept>,
    /// Where the next piece begins.
    place: u64,
}

impl Output {
    /// The next piece: at once while there is more, then once the program prints. It begins where the one before it
    /// ends. When that is no longer kept, as for who reads slower than the program prints, a [`Skipped`] comes first.
    /// `None` after the last byte of a program that has ended: the close of the terminal drops what was printed and not
    /// read yet. Dropped while it waits, it misses nothing.
    pub async fn next(&mut self) -> Option<Piece> {
        loop {
            {
                let kept = self.kept.borrow_and_update();

                if self.place < kept.first {
                    self.place = kept.first;

                    return Some(Piece::Skipped(Skipped {
                        place: kept.first,
                        restore: kept.passed.restore(),
                    }));
                }

                if let Some(printed) = kept.piece(self.place) {
                    self.place = printed.next();

                    return Some(Piece::Printed(printed));
                }

                if kept.end.is_some() {
                    return None;
                }
            }

            self.kept.changed().await.ok()?;
        }
    }

    /// How the program ended, once it has: always so after [`Output::next`] gave `None`, unless flow is stopping.
    pub fn end(&self) -> Option<TerminalEnd> {
        self.kept.borrow().end
    }
}

/// What an [`Output`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// What comes next is no longer kept.
    Skipped(Skipped),
    /// What comes next.
    Printed(Printed),
}

/// The bytes before a place are no longer kept. Who shows the output resets its screen, writes `restore`, then goes on
/// with what comes.
#[derive(Clone, PartialEq, Eq)]
pub struct Skipped {
    /// The place of the first byte kept, where the output goes on.
    pub place: u64,
    /// What puts back the private modes that the bytes before `place` left, such as the other screen or the mouse, then
    /// the start of the escape sequence that `place` cuts, if it cuts one. They count in no place.
    pub restore: Vec<u8>,
}

/// Its place only: the start of a sequence was printed.
impl fmt::Debug for Skipped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Skipped")
            .field("place", &self.place)
            .finish_non_exhaustive()
    }
}

/// A piece of what a program printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Printed {
    /// The place of its first byte.
    pub place: u64,
    /// Its bytes, [`PIECE`] at most, as the program printed them: it may cut a character, or an escape sequence.
    pub bytes: Vec<u8>,
}

impl Printed {
    /// The place after its last byte, from which [`Terminal::follow`] goes on.
    pub fn next(&self) -> u64 {
        self.place + self.bytes.len() as u64
    }
}

/// Its places only, never what was printed.
impl fmt::Debug for Printed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_places(f, "Printed", self.place, self.next())
    }
}

/// The last bytes that a program printed, and its end.
#[derive(Default)]
struct Kept {
    /// The place of the first of `bytes`.
    first: u64,
    bytes: VecDeque<u8>,
    /// What is known of the bytes before `first`.
    passed: Passed,
    end: Option<TerminalEnd>,
}

impl Kept {
    /// The place after the last byte.
    fn next(&self) -> u64 {
        self.first + self.bytes.len() as u64
    }

    /// Adds `bytes`, [`KEPT`] at most. Past [`AHEAD`] more than it, the oldest go, down to [`KEPT`].
    fn add(&mut self, bytes: &[u8]) {
        let total = self.bytes.len() + bytes.len();
        let excess = if total > KEPT + AHEAD {
            total - KEPT
        } else {
            0
        };

        for byte in self.bytes.drain(..excess) {
            self.passed.add(byte);
        }

        self.first += excess as u64;
        self.bytes.extend(bytes);
    }

    /// The piece at `place`, which is not before `first`. `None` when there is nothing after it.
    fn piece(&self, place: u64) -> Option<Printed> {
        let begins = usize::try_from(place - self.first).expect("what is kept fits in the memory");
        let ends = self.bytes.len().min(begins + PIECE);

        (begins < ends).then(|| Printed {
            place,
            bytes: self.bytes.range(begins..ends).copied().collect(),
        })
    }
}

/// Its places only, never what was printed.
impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_places(f, "Kept", self.first, self.next())
    }
}

fn debug_places(f: &mut fmt::Formatter<'_>, name: &str, first: u64, next: u64) -> fmt::Result {
    f.debug_struct(name)
        .field("places", &(first..next))
        .finish_non_exhaustive()
}

/// What the task of a terminal is asked, and does at once.
enum Request {
    Resize(TerminalSize),
    Close,
}

/// Bytes to write, which the task of a terminal writes as the program reads them.
struct Write {
    bytes: Cursor<Vec<u8>>,
    /// Told once they are all written. Dropped before, they never will be.
    done: oneshot::Sender<()>,
}

fn start(program: &Program, size: TerminalSize) -> pty_process::Result<(Pty, Child)> {
    let (pty, pts) = pty_process::open()?;

    pty.resize(cells(size))?;
    erase_whole_characters(&pty)?;

    let mut command = Command::new(&program.name)
        .args(&program.arguments)
        .current_dir(&program.folder)
        .kill_on_drop(true);

    for name in OTHER_TERMINAL {
        command = command.env_remove(name);
    }

    for name in &program.without {
        command = command.env_remove(name);
    }

    let child = command
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .spawn(pts)?;

    Ok((pty, child))
}

fn cells(size: TerminalSize) -> pty_process::Size {
    pty_process::Size::new(size.rows.get(), size.columns.get())
}

/// Has the system erase a whole character of UTF-8, not its last byte, where it edits the line itself, as for `cat`.
fn erase_whole_characters(pty: &Pty) -> io::Result<()> {
    let mut modes = tcgetattr(pty)?;

    modes.input_modes |= InputModes::IUTF8;
    tcsetattr(pty, OptionalActions::Now, &modes)?;
    Ok(())
}

fn end(status: ExitStatus) -> TerminalEnd {
    let code = status.code().map(TerminalEnd::Code);

    code.or_else(|| status.signal().map(TerminalEnd::Signal))
        .unwrap_or(TerminalEnd::Lost)
}

/// Holds a terminal, which nothing else does, until its program has ended, on its own or as it is asked to close.
///
/// # Errors
///
/// When the system does not let it wait for the program, or kill it.
async fn hold(
    pty: Pty,
    mut child: Child,
    mut asked: mpsc::UnboundedReceiver<Request>,
    mut writes: mpsc::Receiver<Write>,
    output: &watch::Sender<Kept>,
) -> io::Result<ExitStatus> {
    let (mut reader, mut writer) = pty.into_split();
    let mut buffer = vec![0; PIECE];
    let mut is_let_go = false;
    let mut writing = None;

    loop {
        tokio::select! {
            status = child.wait() => {
                let last = async { while read(&mut reader, &mut buffer, output).await {} };

                // Past it, only a command in the background still prints.
                let _ = timeout(LAST, last).await;

                return status;
            }
            request = asked.recv() => match request {
                Some(Request::Resize(size)) => {
                    if let Err(error) = writer.resize(cells(size)) {
                        tracing::warn!("a terminal keeps its size: {error}");
                    }
                }
                Some(Request::Close) | None => break,
            },
            goes_on = read(&mut reader, &mut buffer, output), if !is_let_go => if !goes_on {
                // Linux would take a part of a write, then be ready for the rest for ever, and never take it.
                is_let_go = true;
                writing = None;
                writes.close();
            },
            write = writes.recv(), if writing.is_none() && !is_let_go => writing = write,
            () = write(&mut writer, &mut writing), if writing.is_some() => {}
        }
    }

    // The close of the terminal: the system sends `SIGHUP` to its program.
    drop((reader, writer));

    if let Ok(status) = timeout(GRACE, child.wait()).await {
        return status;
    }

    child.start_kill()?;
    child.wait().await
}

/// Reads once what the program printed, and keeps it. `false` when no program has the terminal open any more, which
/// Linux says with an error, and macOS with no byte.
async fn read(reader: &mut OwnedReadPty, buffer: &mut [u8], output: &watch::Sender<Kept>) -> bool {
    match reader.read(buffer).await {
        Ok(0) | Err(_) => false,
        Ok(count) => {
            output.send_modify(|kept| kept.add(&buffer[..count]));

            true
        }
    }
}

/// Writes once what the terminal takes of `writing`, and empties it when it is over: all is written, or no program has
/// the terminal open any more. Dropped while it waits, it has written nothing.
async fn write(writer: &mut OwnedWritePty, writing: &mut Option<Write>) {
    let Some(write) = writing else {
        return;
    };
    let written = writer.write_buf(&mut write.bytes).await;
    let is_whole = write.bytes.position() == write.bytes.get_ref().len() as u64;

    if written.is_err() {
        *writing = None;
    } else if is_whole && let Some(write) = writing.take() {
        // Who asked for it may no longer wait.
        let _ = write.done.send(());
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use tokio::time::Instant;

    use super::*;

    const SMALL: (u16, u16) = (80, 24);

    fn size((columns, rows): (u16, u16)) -> TerminalSize {
        let cells = |count| NonZeroU16::new(count).expect("a size is not 0");

        TerminalSize {
            columns: cells(columns),
            rows: cells(rows),
        }
    }

    fn sh(script: &str) -> Program {
        Program {
            name: "sh".into(),
            arguments: vec!["-c".into(), script.into()],
            folder: "/".into(),
            without: Vec::new(),
        }
    }

    /// `script` in a terminal, and its output from the start.
    fn open(script: &str) -> (Terminal, Output) {
        let terminal = Terminal::open(sh(script), size(SMALL)).expect("sh starts");
        let output = terminal.follow(0).expect("the start is a place");

        (terminal, output)
    }

    /// The next piece of `output`, which skips nothing.
    async fn printed(output: &mut Output) -> Option<Printed> {
        match output.next().await? {
            Piece::Printed(printed) => Some(printed),
            Piece::Skipped(skipped) => panic!("{skipped:?}"),
        }
    }

    /// Where `output` goes on, and what to write before, when it skips to it.
    async fn skipped(output: &mut Output) -> (u64, Vec<u8>) {
        match output.next().await {
            Some(Piece::Skipped(Skipped { place, restore })) => (place, restore),
            other => panic!("it skips nothing: {other:?}"),
        }
    }

    /// Reads `output` until it holds `text`.
    async fn until(output: &mut Output, text: &str) {
        let mut read = Vec::new();

        while !String::from_utf8_lossy(&read).contains(text) {
            let printed = printed(output).await;

            read.extend(printed.expect("the program prints the text").bytes);
        }
    }

    /// What `output` gives until the program ends, each piece right after the one before it.
    async fn rest(output: &mut Output) -> Vec<u8> {
        let mut read = Vec::new();
        let mut next = output.place;

        while let Some(printed) = printed(output).await {
            assert_eq!(printed.place, next);
            assert!(printed.bytes.len() <= PIECE);

            next = printed.next();
            read.extend(printed.bytes);
        }

        read
    }

    async fn rest_as_text(output: &mut Output) -> String {
        String::from_utf8(rest(output).await).expect("the program prints UTF-8")
    }

    /// What `seq 1 <last>` prints in a terminal, which ends its lines with a carriage return too.
    fn numbers(last: u32) -> Vec<u8> {
        let lines = (1..=last).map(|number| format!("{number}\r\n"));

        lines.collect::<String>().into_bytes()
    }

    #[tokio::test]
    async fn a_program_prints_in_its_folder_and_ends_with_its_code() {
        let folder = tempfile::tempdir().expect("a folder");
        let folder = folder.path().canonicalize().expect("it is there");
        let program = Program {
            arguments: ["-c", "pwd; stty size; echo \"$0\"; exit 3", "an argument"]
                .map(OsString::from)
                .to_vec(),
            folder: folder.clone(),
            ..sh("")
        };
        let terminal = Terminal::open(program, size((100, 40))).expect("sh starts");
        let mut output = terminal.follow(0).expect("the start is a place");

        assert_eq!(
            rest_as_text(&mut output).await,
            format!("{}\r\n40 100\r\nan argument\r\n", folder.display())
        );
        assert_eq!(output.end(), Some(TerminalEnd::Code(3)));
        assert_eq!(terminal.end(), Some(TerminalEnd::Code(3)));
    }

    #[tokio::test]
    async fn a_signal_that_ends_a_program_is_told() {
        let (_terminal, mut output) = open("kill -TERM $$");

        assert_eq!(rest(&mut output).await, b"");
        assert_eq!(output.end(), Some(TerminalEnd::Signal(15)));
    }

    #[tokio::test]
    async fn a_program_that_does_not_start_says_why() {
        let program = Program {
            name: "no-such-program".into(),
            ..sh("")
        };
        let error = Terminal::open(program, size(SMALL)).expect_err("it is not there");

        assert!(
            error
                .to_string()
                .starts_with("no-such-program did not start: "),
            "{error}"
        );
    }

    #[tokio::test]
    async fn a_program_gets_the_environment_but_what_is_left_out() {
        // cargo gives both to a test.
        let program = Program {
            without: vec!["CARGO_PKG_NAME".into()],
            ..sh("echo \"[$CARGO_PKG_NAME] [$CARGO_MANIFEST_DIR] $TERM $COLORTERM\"")
        };
        let terminal = Terminal::open(program, size(SMALL)).expect("sh starts");
        let mut output = terminal.follow(0).expect("the start is a place");

        assert!(std::env::var_os("CARGO_PKG_NAME").is_some());
        assert_eq!(
            rest_as_text(&mut output).await,
            format!(
                "[] [{}] xterm-256color truecolor\r\n",
                env!("CARGO_MANIFEST_DIR")
            )
        );
    }

    #[tokio::test]
    async fn an_erase_takes_a_whole_character() {
        let (terminal, mut output) = open("stty -echo; echo ready; read x; printf '[%s]' \"$x\"");

        until(&mut output, "ready\r\n").await;
        terminal
            .write("é\x7f\n".into())
            .await
            .expect("the program reads");

        assert_eq!(rest_as_text(&mut output).await, "[]");
    }

    #[tokio::test]
    async fn a_program_is_told_its_new_size() {
        let (terminal, mut output) =
            open("trap 'stty size; exit' WINCH; sleep 1000 & echo ready; wait");

        until(&mut output, "ready").await;
        terminal.resize(size((120, 50)));

        assert!(rest_as_text(&mut output).await.ends_with("50 120\r\n"));
    }

    #[tokio::test]
    async fn an_output_left_and_followed_again_is_whole() {
        let (terminal, mut output) = open("seq 1 10000; read line; seq 10001 50000");
        let first = printed(&mut output).await.expect("the program prints");
        let mut again = terminal.follow(first.next()).expect("a place");

        // The rest comes while nobody follows from this place.
        drop(output);
        terminal
            .write(b"\n".to_vec())
            .await
            .expect("the program reads");

        let mut whole = terminal.follow(0).expect("the start is a place");
        let whole = rest(&mut whole).await;
        let parts = [first.bytes, rest(&mut again).await].concat();

        assert!(parts == whole, "the parts are not the whole output");
        // The terminal shows the line typed, among the numbers.
        assert_eq!(whole.len(), numbers(50000).len() + 2);
    }

    #[tokio::test]
    async fn who_is_too_late_skips_to_the_first_byte_kept_with_the_modes_set_before_it() {
        // The other screen stays, the cursor is hidden then shown, and the mouse is let go.
        let set = "\x1b[?1049h\x1b[?25;1000h\x1b[?2004h\x1b[?1000l";
        let (terminal, mut slow) = open(&format!("printf '{set}'; read line; seq 1 300000"));
        let whole = [set.as_bytes(), b"\r\n", &numbers(300_000)].concat();

        until(&mut slow, "\x1b[?1000l").await;

        let read = slow.place;

        terminal
            .write(b"\n".to_vec())
            .await
            .expect("the program reads");

        // The program ends while the slow one does not read, and holds nothing back.
        while terminal.end().is_none() {
            slow.kept.changed().await.expect("the terminal is held");
        }

        // The program has ended: what is kept does not change any more.
        let begins = terminal.kept.borrow().first;
        let kept = terminal.printed() - begins;

        assert!(read < begins);
        assert!((KEPT as u64..=(KEPT + AHEAD) as u64).contains(&kept));
        assert_eq!(terminal.printed(), whole.len() as u64);

        let mut late = terminal.follow(0).expect("the start is a place");

        for output in [&mut slow, &mut late] {
            let (place, restore) = skipped(output).await;

            assert_eq!(place, begins);
            assert_eq!(
                String::from_utf8_lossy(&restore),
                "\x1b[?1049h\x1b[?25h\x1b[?2004h\x1b[?1000l"
            );
            // Nothing else is skipped.
            assert!(
                rest(output).await == whole[whole.len() - kept as usize..],
                "it is not all that is kept"
            );
        }

        // The first byte kept is a place as any other.
        let mut first = terminal.follow(begins).expect("a place");

        assert_eq!(printed(&mut first).await.expect("it is kept").place, begins);
    }

    #[tokio::test]
    async fn who_skips_while_the_program_prints_reads_on() {
        let (program, kept) = watch::channel(Kept::default());
        let mut output = Output { kept, place: 0 };
        let print = || program.send_modify(|kept| kept.add(&[b'a'; PIECE]));

        while program.borrow().first == 0 {
            print();
        }

        let mut skips = 0;

        // The program prints a whole piece before each one that is read.
        for _ in 0..100 {
            if let Some(Piece::Skipped(Skipped { place, .. })) = output.next().await {
                skips += 1;
                print();

                let next = printed(&mut output).await.expect("it is kept");

                assert_eq!((next.place, next.bytes.len()), (place, PIECE));
            }

            print();
        }

        assert!(skips > 1, "it never skips again: {skips}");
    }

    #[test]
    fn a_sequence_that_the_limit_cuts_is_whole_for_who_reads_after_it() {
        let set = b"\x1b[?1049h";

        for cut in 0..=set.len() {
            let mut kept = Kept::default();
            // One byte past what is kept at most: this many go, and the last of them are the start of the sequence.
            let gone = AHEAD + 1;

            kept.add(&[&vec![b'b'; gone - cut], &set[..]].concat());
            assert_eq!(kept.first, 0);
            kept.add(&vec![b'a'; KEPT - set.len() + cut]);

            let (one, other) = kept.bytes.as_slices();
            let read = [&kept.passed.restore(), one, other].concat();

            assert_eq!((kept.first, kept.bytes.len()), (gone as u64, KEPT));
            assert!(read.starts_with(b"\x1b[?1049ha"), "cut at {cut}");
        }
    }

    #[tokio::test]
    async fn a_place_after_the_end_is_refused() {
        let (terminal, mut output) = open("printf abc");

        rest(&mut output).await;

        let mut at_the_end = terminal.follow(3).expect("the end is a place");
        let error = terminal.follow(4).expect_err("it is after the end");

        assert_eq!(at_the_end.next().await, None);
        assert_eq!(error.to_string(), "the output has no place 4: it ends at 3");
    }

    #[tokio::test]
    async fn long_writes_arrive_whole_and_do_not_mix() {
        let (terminal, mut output) = open("stty raw -echo; echo ready; exec cat");
        let long = |byte| vec![byte; 300 * 1024];

        until(&mut output, "ready\n").await;

        let reads = async {
            let mut read = Vec::new();

            while read.len() < 2 * long(0).len() {
                read.extend(printed(&mut output).await.expect("cat prints").bytes);
            }

            read
        };
        let (one, other, read) = tokio::join!(
            terminal.write(long(b'a')),
            terminal.write(long(b'b')),
            reads
        );

        one.expect("cat reads");
        other.expect("cat reads");
        assert!(read == [long(b'a'), long(b'b')].concat(), "they mix");
    }

    #[tokio::test]
    async fn a_program_that_does_not_read_holds_back_nothing_but_the_write() {
        let (terminal, mut output) = open(
            "stty raw -echo; trap 'stty size' WINCH; sleep 1000 & echo ready; while :; do wait; done",
        );

        until(&mut output, "ready").await;

        let others = async {
            terminal.resize(size((120, 50)));
            until(&mut output, "50 120").await;
            terminal.close().await;
        };
        // More than a system takes for a program that does not read.
        let (written, ()) = tokio::join!(terminal.write(vec![b'a'; KEPT]), others);

        assert!(matches!(written, Err(TerminalError::Unread)));
        assert_eq!(terminal.end(), Some(TerminalEnd::Signal(1)));
    }

    #[tokio::test]
    async fn a_write_to_a_program_that_closed_its_terminal_is_unread() {
        let (terminal, mut output) =
            open("stty raw -echo; echo ready; exec sleep 1000 <&- >&- 2>&-");

        until(&mut output, "ready").await;

        // The program still runs: only its terminal is closed.
        let long = terminal.write(vec![b'a'; KEPT]).await;
        let next = terminal.write(b"a".to_vec()).await;

        assert!(matches!(long, Err(TerminalError::Unread)));
        assert!(matches!(next, Err(TerminalError::Unread)));
        assert_eq!(terminal.end(), None);

        terminal.close().await;
        assert_eq!(terminal.end(), Some(TerminalEnd::Signal(1)));
    }

    #[tokio::test]
    async fn a_closed_terminal_hangs_up_on_its_program() {
        let (terminal, mut output) = open("echo ready; exec sleep 1000");

        until(&mut output, "ready").await;
        terminal.close().await;

        assert_eq!(terminal.end(), Some(TerminalEnd::Signal(1)));
        assert_eq!(output.next().await, None);

        // Again, it does nothing, and nothing can be written.
        terminal.close().await;
        terminal.resize(size(SMALL));
        assert!(matches!(
            terminal.write(b"a".to_vec()).await,
            Err(TerminalError::Unread)
        ));
        assert_eq!(terminal.end(), Some(TerminalEnd::Signal(1)));
    }

    #[tokio::test]
    async fn a_dropped_terminal_hangs_up_on_its_program() {
        let (terminal, mut output) = open("echo ready; exec sleep 1000");

        until(&mut output, "ready").await;
        drop(terminal);
        rest(&mut output).await;

        assert_eq!(output.end(), Some(TerminalEnd::Signal(1)));
    }

    #[tokio::test]
    async fn a_program_that_stays_after_the_close_is_killed() {
        let (terminal, mut output) = open("trap '' HUP; echo ready; exec sleep 1000");

        until(&mut output, "ready").await;
        // The clock goes on by itself to the next time limit.
        tokio::time::pause();

        let closes = Instant::now();

        terminal.close().await;

        assert_eq!(terminal.end(), Some(TerminalEnd::Signal(9)));
        assert!(closes.elapsed() >= GRACE);
    }

    #[tokio::test]
    async fn a_command_in_the_background_does_not_hold_back_the_end() {
        // It reads the terminal, so it ends once flow lets the terminal go.
        let (_terminal, mut output) =
            open("trap '' HUP; exec 3<&0; cat <&3 3<&- & echo done; exit 4");

        assert_eq!(rest(&mut output).await, b"done\r\n");
        assert_eq!(output.end(), Some(TerminalEnd::Code(4)));
    }

    #[tokio::test]
    async fn what_goes_through_a_terminal_is_not_in_its_debug() {
        let (terminal, mut output) = open("echo secret");
        let printed = output.next().await.expect("the program prints");

        rest(&mut output).await;

        let skipped = Skipped {
            place: 7,
            restore: b"secret".to_vec(),
        };
        let debug = format!("{terminal:?} {output:?} {printed:?} {skipped:?}");

        assert!(debug.contains("places: 0..8"), "{debug}");
        // Its first two bytes, as a list shows them: one alone could be in the address of something.
        assert!(
            !debug.contains("secret") && !debug.contains("115, 101"),
            "{debug}"
        );
    }
}
