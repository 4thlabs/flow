//! The file that Claude Code keeps of each conversation, read as a [`ConversationPart`], for any runner that starts it.
//!
//! The file holds a JSON object on each line, appended as the conversation goes, after a `--resume` and through a
//! compaction too. Its form changes with the versions of Claude Code: only what a conversation shows is read, and a
//! line or a field that is not known is skipped. No run depends on the chat, so nothing that a line holds fails a read.

use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use flow_api::{
    By, ConversationEntry, ConversationEvent, ConversationPart, Edited, EditedFile, Piece,
};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::conversation::Reading;
use crate::journal::{moment, read_moment};
use crate::runner::RunnerError;

/// What a part reads of the file at most, past its first line.
const BUDGET: u64 = 256 * 1024;

/// What is read of the file at a time.
const BLOCK: usize = 64 * 1024;

/// The longest line that is read: one that is longer is read through and skipped, never held whole.
const LINE: usize = 16 * 1024 * 1024;

/// The longest name of a folder of `projects/`, in UTF-16 units, as Claude Code writes it: a file system takes no name
/// of more than 255 bytes, so it cuts a longer one to this length, then adds `-` and a hash of the path.
const NAME: usize = 200;

/// The longest patch of an [`EditedFile`].
const PATCH: usize = 64 * 1024;

/// The start of the tag that opens a paste, up to its id.
const PASTE: &str = "<pasted_content id=\"";

/// The marks of a line that the conversation does not show: the work of a subagent, a message of the program's own,
/// the summary of a compaction, and what the program shows to the user alone.
const HIDDEN: [&str; 4] = [
    "isSidechain",
    "isMeta",
    "isCompactSummary",
    "isVisibleInTranscriptOnly",
];

/// The part of the conversation `id` of an agent in `worktree` that `reading` says.
///
/// # Errors
///
/// A [`RunnerError::Refused`] `no_such_place` when the place of `reading` is not the start of a line of the file, and a
/// [`RunnerError::NoAnswer`] when the file cannot be read. A file that is not there yet gives an empty part.
pub(crate) async fn read(
    worktree: &Path,
    id: Uuid,
    reading: Reading,
) -> Result<ConversationPart, RunnerError> {
    let worktree = worktree.to_owned();
    let read = tokio::task::spawn_blocking(move || match config() {
        Some(config) => read_in(&config, &worktree, id, reading),
        None => nothing(reading),
    });

    read.await
        .map_err(|error| RunnerError::NoAnswer(format!("the conversation was not read: {error}")))?
}

/// The folder of Claude Code: `CLAUDE_CONFIG_DIR`, else `.claude` in the home folder.
fn config() -> Option<PathBuf> {
    let config = env::var_os("CLAUDE_CONFIG_DIR").filter(|config| !config.is_empty());

    config
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|home| home.join(".claude")))
}

/// [`read`], in the folder of Claude Code `config`.
fn read_in(
    config: &Path,
    worktree: &Path,
    id: Uuid,
    reading: Reading,
) -> Result<ConversationPart, RunnerError> {
    // Claude Code names the folder after the real path of its folder, and gives the paths of the files under it: a
    // worktree reached through a link is read where the link leads. One that is gone has no real path any more: its
    // path is the one that it had, as flow keeps it.
    let real = fs::canonicalize(worktree);
    let worktree = real.as_deref().unwrap_or(worktree);

    let Some(path) = find(config, worktree, id) else {
        return nothing(reading);
    };

    let file = match File::open(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return nothing(reading),
        file => file.map_err(|error| cannot_read(id, &error))?,
    };

    read_file(&file, worktree, reading).map_err(|error| match error {
        Failed::Place(place) => no_such_place(place),
        Failed::Io(error) => cannot_read(id, &error),
    })
}

/// The file of the conversation `id`, in the folder of its worktree. When the name of that folder is longer than
/// [`NAME`], Claude Code cuts it and adds a hash that flow does not make: the file is then in a folder whose name
/// begins with what is left. Else a file that is not in its folder is not there yet.
fn find(config: &Path, worktree: &Path, id: Uuid) -> Option<PathBuf> {
    let projects = config.join("projects");
    let file = format!("{id}.jsonl");
    let name = folder(worktree);

    // The name holds ASCII alone, so that its bytes are its UTF-16 units.
    let Some(cut) = name.get(..NAME).filter(|_| name.len() > NAME) else {
        let path = projects.join(name).join(file);

        return path.is_file().then_some(path);
    };

    let cut = format!("{cut}-");
    let folders = fs::read_dir(&projects).ok()?;

    folders
        .filter_map(Result::ok)
        .filter(|folder| folder.file_name().to_string_lossy().starts_with(&cut))
        .map(|folder| folder.path().join(&file))
        .find(|path| path.is_file())
}

/// The name of the folder of `worktree`: its absolute path with each character that is not an ASCII letter or digit
/// written `-`, as Claude Code writes it, which counts in UTF-16, so that a character past it gives two.
fn folder(worktree: &Path) -> String {
    let path = worktree.to_string_lossy();
    let mut name = String::with_capacity(path.len());

    for character in path.chars() {
        match character.is_ascii_alphanumeric() {
            true => name.push(character),
            false => name.extend(std::iter::repeat_n('-', character.len_utf16())),
        }
    }

    name
}

/// The part of a file that is not there: an empty one at its start, which is its only place.
fn nothing(reading: Reading) -> Result<ConversationPart, RunnerError> {
    match reading {
        Reading::Last | Reading::From(0) | Reading::Before(0) => Ok(ConversationPart::default()),
        Reading::From(place) | Reading::Before(place) => Err(no_such_place(place)),
    }
}

fn no_such_place(place: u64) -> RunnerError {
    RunnerError::Refused {
        code: "no_such_place".to_owned(),
        message: format!(
            "{place} is not the start of a line of the conversation: read from 0, or the last part again"
        ),
    }
}

fn cannot_read(id: Uuid, error: &io::Error) -> RunnerError {
    RunnerError::NoAnswer(format!("the conversation {id} was not read: {error}"))
}

/// Why a file was not read.
#[derive(Debug)]
enum Failed {
    /// The place to read from, or before, is not the start of a line.
    Place(u64),
    Io(io::Error),
}

impl From<io::Error> for Failed {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The part of `file` that `reading` says, in the conversation of an agent in `worktree`. A part that is read from its
/// end is first found backwards, then its lines are read as those of any other.
fn read_file(file: &File, worktree: &Path, reading: Reading) -> Result<ConversationPart, Failed> {
    let len = file.metadata()?.len();
    let (first, end) = match reading {
        Reading::From(from) => (check_place(file, from, len)?, None),
        Reading::Before(before) => {
            let end = check_place(file, before, len)?;

            (first_before(file, end)?, Some(end))
        }
        Reading::Last => {
            // A line that is still being written is left to the next read from there.
            let end = last_start(file, 0, len)?.unwrap_or(0);

            (first_before(file, end)?, Some(end))
        }
    };

    let mut reader = BufReader::with_capacity(BLOCK, file);
    let mut line = Vec::new();
    let mut part = ConversationPart {
        first,
        next: first,
        ..ConversationPart::default()
    };

    reader.seek(SeekFrom::Start(first))?;

    while end.is_none_or(|end| part.next < end) {
        // The first line is read whole, however long it is, so that a part always goes on past it.
        let room = match part.next - first {
            0 => u64::MAX,
            read => BUDGET.saturating_sub(read),
        };

        // A line that is not whole yet ends the part: it is read again, from its start, once it is. The first line of
        // a part is then read from its start at each read, up to the end of the file: Claude Code writes a line in one
        // write, so that it is seldom seen half written, and for a moment.
        let Some(whole) = next_line(&mut reader, &mut line, room)? else {
            break;
        };

        if whole.is_held {
            part.entries.extend(entries(&line, part.next, worktree));
        }

        part.next += whole.len;
    }

    part.more = last_start(file, part.next, len)?.is_some();
    Ok(part)
}

/// `place`, when it is the start of a line of `file`, which holds `len` bytes: its start, or after a `\n`.
fn check_place(mut file: &File, place: u64, len: u64) -> Result<u64, Failed> {
    if place > len {
        return Err(Failed::Place(place));
    }

    if let Some(before) = place.checked_sub(1) {
        let mut byte = [0];

        file.seek(SeekFrom::Start(before))?;
        file.read_exact(&mut byte)?;

        if byte != *b"\n" {
            return Err(Failed::Place(place));
        }
    }

    Ok(place)
}

/// Where the part of `file` that ends at `end`, the start of a line, begins: at the earliest line from which the part
/// holds [`BUDGET`] at most, else at the last line alone, however long it is. Nothing before the part is held.
fn first_before(mut file: &File, end: u64) -> io::Result<u64> {
    // The `\n` before the earliest line that the budget could hold.
    let Some(start) = end.checked_sub(BUDGET + 1) else {
        return Ok(0);
    };

    file.seek(SeekFrom::Start(start))?;

    // Up to the byte before the last `\n` of the part, after which no line of it begins.
    let skipped = BufReader::with_capacity(BLOCK, file.take(BUDGET)).skip_until(b'\n')? as u64;

    if skipped < BUDGET {
        return Ok(start + skipped);
    }

    // No line begins there, or an empty one, at its last byte.
    Ok(last_start(file, 0, end - 1)?.unwrap_or(0))
}

/// The start of the last line that follows a `\n` in `file`, for a `\n` between `from` and `to`, looked for by blocks
/// from `to`. `None` when there is no `\n` there.
fn last_start(mut file: &File, from: u64, to: u64) -> io::Result<Option<u64>> {
    let mut block = Vec::new();
    let mut end = to;

    while end > from {
        let start = end.saturating_sub(BLOCK as u64).max(from);

        block.clear();
        file.seek(SeekFrom::Start(start))?;
        file.take(end - start).read_to_end(&mut block)?;

        if let Some(at) = block.iter().rposition(|&byte| byte == b'\n') {
            return Ok(Some(start + at as u64 + 1));
        }

        end = start;
    }

    Ok(None)
}

/// A whole line of the file.
#[derive(Debug)]
struct Whole {
    /// Its length, with its `\n`.
    len: u64,
    /// Whether it is held, rather than too long.
    is_held: bool,
}

/// Reads the next line into `line`, when it is whole, and holds it unless it is longer than [`LINE`]. `None` at the end
/// of the file, for a line that has no `\n` yet, and for one longer than `room`, its `\n` with it, which is read no
/// further than that.
fn next_line(
    reader: &mut impl BufRead,
    line: &mut Vec<u8>,
    room: u64,
) -> io::Result<Option<Whole>> {
    let mut whole = Whole {
        len: 0,
        is_held: true,
    };

    line.clear();

    loop {
        let read = reader.fill_buf()?;
        let end = read.iter().position(|&byte| byte == b'\n');
        let taken = end.map_or(read.len(), |end| end + 1);

        if taken == 0 || whole.len + taken as u64 > room {
            return Ok(None);
        }

        if whole.is_held && line.len() + taken <= LINE {
            line.extend_from_slice(&read[..taken]);
        } else {
            whole.is_held = false;
            line.clear();
        }

        reader.consume(taken);
        whole.len += taken as u64;

        if end.is_some() {
            return Ok(Some(whole));
        }
    }
}

/// The entries of the line at `place`, each at the place of the line and its index in it. A line holds fewer entries
/// than bytes, so that no two share a place.
fn entries(line: &[u8], place: u64, worktree: &Path) -> Vec<ConversationEntry> {
    let Ok(read) = serde_json::from_slice::<Value>(line) else {
        return Vec::new();
    };

    let at = text(&read, "timestamp").and_then(read_moment).map(moment);

    (place..)
        .zip(events(&read, line, worktree))
        .map(|(place, what)| ConversationEntry {
            place,
            at: at.clone(),
            what,
        })
        .collect()
}

/// What a line of the file shows: `line`, read from `raw`.
fn events(line: &Value, raw: &[u8], worktree: &Path) -> Vec<ConversationEvent> {
    if is_hidden(line) {
        return Vec::new();
    }

    match text(line, "type") {
        Some("assistant") => said(line, &inputs(raw)),
        Some("user") => got(line, worktree),
        Some("attachment") => queued(line).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Whether a line is one that the conversation does not show, by its marks, or by its origin: a message of the
/// program's own, such as the notice that a command in the background ended, says where it is from. An older version
/// writes no origin.
fn is_hidden(line: &Value) -> bool {
    let origin = line.get("origin").and_then(|origin| text(origin, "kind"));

    HIDDEN
        .iter()
        .any(|mark| line.get(mark) == Some(&Value::Bool(true)))
        || origin.is_some_and(|origin| origin != "human")
}

/// What the model says in a line of its message: its texts and its tools, then the end of its turn.
///
/// The program writes each block of a message on a line of its own, each with the stop reason of the whole message.
/// Its thinking comes first, and is left out: a line of thinking alone does not end the turn, the line after it does.
fn said(line: &Value, inputs: &[Option<&RawValue>]) -> Vec<ConversationEvent> {
    let Some(message) = line.get("message") else {
        return Vec::new();
    };

    let mut events = Vec::new();
    let mut is_thought = false;

    match message.get("content") {
        Some(Value::String(said)) => events.push(ConversationEvent::Text { text: piece(said) }),
        Some(Value::Array(blocks)) => {
            is_thought = !blocks.is_empty()
                && blocks.iter().all(|block| {
                    matches!(text(block, "type"), Some("thinking" | "redacted_thinking"))
                });

            let inputs = inputs.iter().copied().chain(std::iter::repeat(None));
            let said = blocks.iter().zip(inputs);

            events.extend(said.filter_map(|(block, input)| block_said(block, input)));
        }
        _ => {}
    }

    // A turn that pauses goes on without a message, and a tool is the model's own turn still.
    let is_end =
        text(message, "stop_reason").is_some_and(|stop| stop != "tool_use" && stop != "pause_turn");

    if is_end && !is_thought {
        events.push(ConversationEvent::End);
    }

    events
}

/// What is given to the tool of each block of the message of a line, as the line has it: a [`Value`] holds its keys in
/// another order, and a long input is cut, so that its first keys are those that are read. None for a message of
/// another form.
fn inputs(line: &[u8]) -> Vec<Option<&RawValue>> {
    #[derive(Deserialize)]
    struct Line<'a> {
        #[serde(borrow)]
        message: Message<'a>,
    }

    #[derive(Deserialize)]
    struct Message<'a> {
        #[serde(borrow)]
        content: Vec<Block<'a>>,
    }

    #[derive(Deserialize)]
    struct Block<'a> {
        #[serde(borrow)]
        input: Option<&'a RawValue>,
    }

    let line = serde_json::from_slice::<Line<'_>>(line);
    let blocks = line.map_or_else(|_| Vec::new(), |line| line.message.content);

    blocks.into_iter().map(|block| block.input).collect()
}

/// What a block of a message of the model says, when it is a text or a tool, which was given `input`.
fn block_said(block: &Value, input: Option<&RawValue>) -> Option<ConversationEvent> {
    match text(block, "type")? {
        "text" => Some(ConversationEvent::Text {
            text: piece(text(block, "text")?),
        }),
        "tool_use" => Some(ConversationEvent::Tool {
            id: text(block, "id")?.to_owned(),
            name: text(block, "name")?.to_owned(),
            input: Piece {
                text: match input {
                    Some(input) => input.get().to_owned(),
                    None => block
                        .get("input")
                        .map_or_else(|| "{}".to_owned(), Value::to_string),
                },
                left_out: 0,
            },
        }),
        _ => None,
    }
}

/// What the agent gets in a line: words, and what its tools give, with the files that they change.
fn got(line: &Value, worktree: &Path) -> Vec<ConversationEvent> {
    let content = line
        .get("message")
        .and_then(|message| message.get("content"));
    let mut events = Vec::new();
    let mut tool = None;

    match content {
        Some(Value::String(words)) => events.push(words_of(words)),
        Some(Value::Array(blocks)) => {
            for block in blocks {
                match text(block, "type") {
                    Some("text") => events.extend(text(block, "text").map(words_of)),
                    Some("tool_result") => {
                        let Some(id) = text(block, "tool_use_id") else {
                            continue;
                        };

                        events.push(ConversationEvent::Result {
                            tool: id.to_owned(),
                            text: piece(&result_text(block.get("content"))),
                            error: block.get("is_error") == Some(&Value::Bool(true)),
                        });
                        tool = Some(id);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    // What the line says of its tool: a line holds one result, whose tool made these changes.
    let Some(tool) = tool else {
        return events;
    };

    let result = line.get("toolUseResult").and_then(Value::as_object);
    let files = result
        .map(|result| edits(result, worktree))
        .unwrap_or_default();

    events.extend(files.into_iter().map(|file| ConversationEvent::Edit {
        tool: tool.to_owned(),
        file,
    }));
    events.extend(result.and_then(|result| more_edits(tool, result, worktree)));
    events
}

/// The files that a command changed and whose change the program does not give: it gives those of a few, counts the
/// others, and names them all. `None` when there is no other.
fn more_edits(
    tool: &str,
    result: &Map<String, Value>,
    worktree: &Path,
) -> Option<ConversationEvent> {
    let diff = result.get("bashEditDiff")?;
    let list = |key| {
        diff.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    let given: Vec<&str> = list("files")
        .filter_map(|file| text(file, "filePath"))
        .collect();
    let others = list("changedFiles")
        .filter_map(Value::as_str)
        .filter(|path| !given.contains(path));
    let paths: Vec<String> = others.map(|path| relative(path, worktree)).collect();

    let counted = diff.get("moreFiles").and_then(Value::as_u64).unwrap_or(0);
    let left_out = counted.saturating_sub(paths.len() as u64);

    (!paths.is_empty() || left_out > 0).then(|| ConversationEvent::MoreEdits {
        tool: tool.to_owned(),
        paths,
        left_out,
    })
}

/// Words that reached the agent while it worked, which the program keeps aside from its messages.
fn queued(line: &Value) -> Option<ConversationEvent> {
    let attachment = line.get("attachment")?;

    if text(attachment, "type")? != "queued_command" || text(attachment, "commandMode")? != "prompt"
    {
        return None;
    }

    text(attachment, "prompt").map(words_of)
}

fn words_of(words: &str) -> ConversationEvent {
    ConversationEvent::Words {
        text: piece(&unpasted(words)),
        by: By::Flow,
    }
}

/// `words` as they were sent. Claude Code takes a long text that reaches its terminal as a paste, and keeps it between
/// two tags of its own, each on its line. It sets that pair apart from what was typed around it by a blank line, and
/// writes one before it, and the end of a line after it, even when nothing was typed.
fn unpasted(words: &str) -> String {
    let mut sent = String::with_capacity(words.len());
    let mut rest = words;

    while let Some((before, pasted, after)) = paste(rest) {
        sent.push_str(before.strip_suffix("\n\n").unwrap_or(before));
        sent.push_str(pasted);
        rest = match after {
            "\n" => "",
            after => after.strip_prefix("\n\n").unwrap_or(after),
        };
    }

    sent.push_str(rest);
    sent
}

/// The first paste of `words`, with what is before its opening tag and after its closing one. The opening tag begins a
/// line, and the closing one, which has the same id, ends one: a tag with no such partner is text, and so is one within
/// the paste.
fn paste(words: &str) -> Option<(&str, &str, &str)> {
    words.match_indices(PASTE).find_map(|(start, tag)| {
        let before = &words[..start];
        let (id, inside) = words[start + tag.len()..].split_once('"')?;
        let inside = inside.strip_prefix(">\n")?;

        if !(before.is_empty() || before.ends_with('\n')) {
            return None;
        }

        let close = format!("\n</pasted_content id=\"{id}\">");

        inside.match_indices(&close).find_map(|(end, close)| {
            let after = &inside[end + close.len()..];
            let is_line_end = after.is_empty() || after.starts_with('\n');

            is_line_end.then_some((before, &inside[..end], after))
        })
    })
}

/// What a tool gave: its text, or its blocks, each text as it is and each other one by its kind.
fn result_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(content)) => content.clone(),
        Some(Value::Array(blocks)) => {
            let blocks = blocks.iter().map(|block| match text(block, "type") {
                Some("text") => text(block, "text").unwrap_or_default().to_owned(),
                kind => format!("[{}]", kind.unwrap_or("?")),
            });

            blocks.collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    }
}

/// The files that the result of a tool changed: that of a tool that edits or writes a file, and those that a command
/// changed.
fn edits(result: &Map<String, Value>, worktree: &Path) -> Vec<EditedFile> {
    let mut files = Vec::new();
    let text_of = |key| result.get(key).and_then(Value::as_str);

    if let Some(path) = text_of("filePath") {
        let hunks = result.get("structuredPatch").and_then(Value::as_array);

        match (text_of("type"), text_of("content"), hunks) {
            (Some("create"), Some(content), _) => files.push(created(path, content, worktree)),
            (_, _, Some(hunks)) if !hunks.is_empty() => {
                files.push(edited(path, Edited::Changed, hunks, worktree));
            }
            _ => {}
        }
    }

    let changed = result
        .get("bashEditDiff")
        .and_then(|diff| diff.get("files"));

    for file in changed.and_then(Value::as_array).into_iter().flatten() {
        let Some(path) = text(file, "filePath") else {
            continue;
        };

        let is = |key| file.get(key) == Some(&Value::Bool(true));
        let change = match (is("created"), is("deleted")) {
            (true, _) => Edited::Added,
            (_, true) => Edited::Removed,
            _ => Edited::Changed,
        };
        let hunks = file.get("hunks").and_then(Value::as_array);
        let hunks = hunks.map_or(&[][..], Vec::as_slice);

        if !hunks.is_empty() || change != Edited::Changed {
            files.push(edited(path, change, hunks, worktree));
        }
    }

    files
}

/// A file that a tool made, with `content`: all its lines added.
fn created(path: &str, content: &str, worktree: &Path) -> EditedFile {
    // Its last line ends with a `\n` most of the time, which begins no other.
    let lines: Vec<String> = match content.strip_suffix('\n').unwrap_or(content) {
        _ if content.is_empty() => Vec::new(),
        lines => lines.split('\n').map(|line| format!("+{line}")).collect(),
    };
    let count = lines.len();
    let hunks = match count {
        0 => Vec::new(),
        _ => vec![Hunk {
            old: (0, 0),
            new: (1, count as u64),
            lines: lines.iter().map(String::as_str).collect(),
        }],
    };

    file(path, Edited::Added, &hunks, worktree)
}

/// A file that a tool changed, with the hunks that the program gives, in the form `{oldStart, oldLines, newStart,
/// newLines, lines}`. A hunk of another form is left out.
fn edited(path: &str, change: Edited, hunks: &[Value], worktree: &Path) -> EditedFile {
    let hunks: Vec<Hunk<'_>> = hunks.iter().filter_map(Hunk::of).collect();

    file(path, change, &hunks, worktree)
}

/// A hunk of a patch.
#[derive(Debug)]
struct Hunk<'a> {
    /// Where it starts in the file before, and how many lines of it it holds.
    old: (u64, u64),
    /// The same, in the file after.
    new: (u64, u64),
    /// Its lines, each from ` `, `+` or `-`.
    lines: Vec<&'a str>,
}

impl<'a> Hunk<'a> {
    fn of(hunk: &'a Value) -> Option<Self> {
        let number = |key| hunk.get(key).and_then(Value::as_u64);
        let lines = hunk.get("lines")?.as_array()?;

        Some(Self {
            old: (number("oldStart")?, number("oldLines")?),
            new: (number("newStart")?, number("newLines")?),
            lines: lines.iter().filter_map(Value::as_str).collect(),
        })
    }
}

/// The change of the file at `path`, with its patch while it is within [`PATCH`].
fn file(path: &str, change: Edited, hunks: &[Hunk<'_>], worktree: &Path) -> EditedFile {
    let path = relative(path, worktree);
    let (before, after) = match change {
        Edited::Added => ("/dev/null".to_owned(), format!("b/{path}")),
        Edited::Removed => (format!("a/{path}"), "/dev/null".to_owned()),
        Edited::Changed => (format!("a/{path}"), format!("b/{path}")),
    };
    let mut patch = Some(format!(
        "diff --git a/{path} b/{path}\n--- {before}\n+++ {after}\n"
    ));
    let (mut added, mut removed) = (0_u32, 0_u32);

    for hunk in hunks {
        let (old, new) = (hunk.old, hunk.new);

        write(
            &mut patch,
            &format!("@@ -{},{} +{},{} @@", old.0, old.1, new.0, new.1),
        );

        for line in &hunk.lines {
            match line.as_bytes().first() {
                Some(b'+') => added = added.saturating_add(1),
                Some(b'-') => removed = removed.saturating_add(1),
                _ => {}
            }

            write(&mut patch, line);
        }
    }

    EditedFile {
        path,
        change,
        added,
        removed,
        patch,
    }
}

/// Adds `line` to `patch`, which is left out once it is past [`PATCH`].
fn write(patch: &mut Option<String>, line: &str) {
    let Some(text) = patch else {
        return;
    };

    if text.len() + line.len() + 1 > PATCH {
        *patch = None;
        return;
    }

    text.push_str(line);
    text.push('\n');
}

/// `path` relative to `worktree` when it is in it, else as it is.
fn relative(path: &str, worktree: &Path) -> String {
    let relative = Path::new(path).strip_prefix(worktree).ok();
    let relative = relative
        .and_then(Path::to_str)
        .filter(|relative| !relative.is_empty());

    relative.unwrap_or(path).to_owned()
}

/// A text of the program, whole: the engine cuts it.
fn piece(text: &str) -> Piece {
    Piece {
        text: text.to_owned(),
        left_out: 0,
    }
}

/// The text under `key`, when there is one.
fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    const WORKTREE: &str = "/home/a/.x/w-1";

    /// A folder of Claude Code, with the file of one conversation of the agent in [`WORKTREE`].
    struct Claude {
        config: TempDir,
        id: Uuid,
    }

    impl Claude {
        fn new() -> Self {
            let claude = Self {
                config: tempfile::tempdir().expect("a folder"),
                id: Uuid::new_v4(),
            };

            fs::create_dir_all(claude.file().parent().expect("a folder")).expect("a folder");
            claude
        }

        fn file(&self) -> PathBuf {
            let folder = self.config.path().join("projects/-home-a--x-w-1");

            folder.join(format!("{}.jsonl", self.id))
        }

        /// Adds `text` to the file, as it is.
        fn write(&self, text: &str) {
            let file = File::options().create(true).append(true).open(self.file());

            file.expect("the file")
                .write_all(text.as_bytes())
                .expect("it writes");
        }

        /// Adds each of `lines` to the file, on a line.
        fn add(&self, lines: &[Value]) {
            for line in lines {
                self.write(&format!("{line}\n"));
            }
        }

        fn read(&self, from: u64) -> Result<ConversationPart, RunnerError> {
            self.part(Reading::From(from))
        }

        fn part(&self, reading: Reading) -> Result<ConversationPart, RunnerError> {
            read_in(self.config.path(), Path::new(WORKTREE), self.id, reading)
        }

        fn len(&self) -> u64 {
            self.file().metadata().expect("the file").len()
        }

        /// Every part from the end back to 0, in the order of the conversation, each ending where the one after it
        /// begins.
        fn back(&self) -> Vec<ConversationPart> {
            let mut parts = vec![self.part(Reading::Last).expect("a part")];

            while let Some(first) = parts
                .last()
                .map(|part| part.first)
                .filter(|&first| first > 0)
            {
                let part = self.part(Reading::Before(first)).expect("a part");

                assert_eq!((part.next, part.more), (first, true));
                assert!(part.first < first);
                parts.push(part);
            }

            parts.reverse();
            parts
        }

        /// Every entry, read from the start.
        fn whole(&self) -> Vec<ConversationEntry> {
            let mut part = self.read(0).expect("a part");
            let mut entries = part.entries;

            while part.more {
                let first = part.next;

                part = self.read(first).expect("a part");
                assert_eq!(part.first, first);
                entries.append(&mut part.entries);
            }

            entries
        }

        /// What the conversation holds from `from`, and where it goes on.
        fn what(&self, from: u64) -> (Vec<ConversationEvent>, u64) {
            let part = self.read(from).expect("a part");

            assert!(!part.more);
            (
                part.entries.into_iter().map(|entry| entry.what).collect(),
                part.next,
            )
        }
    }

    fn assistant(content: Value, stop: Option<&str>) -> Value {
        json!({
            "type": "assistant",
            "isSidechain": false,
            "timestamp": "2026-12-23T10:04:05.123Z",
            "uuid": "u-1",
            "message": { "id": "m-1", "role": "assistant", "content": content, "stop_reason": stop },
        })
    }

    fn user(content: Value) -> Value {
        json!({
            "type": "user",
            "isSidechain": false,
            "timestamp": "2026-12-23T10:04:06.5Z",
            "message": { "role": "user", "content": content },
        })
    }

    /// The line of the result of the tool `id`, with what the program says of it.
    fn result(id: &str, text: &str, tool: Value) -> Value {
        let mut line = user(json!([{ "type": "tool_result", "tool_use_id": id, "content": text }]));

        line["toolUseResult"] = tool;
        line
    }

    fn piece(text: &str) -> Piece {
        super::piece(text)
    }

    fn said(text: &str) -> ConversationEvent {
        ConversationEvent::Text { text: piece(text) }
    }

    fn words(text: &str) -> ConversationEvent {
        ConversationEvent::Words {
            text: piece(text),
            by: By::Flow,
        }
    }

    fn edit(
        tool: &str,
        path: &str,
        change: Edited,
        count: (u32, u32),
        patch: &str,
    ) -> ConversationEvent {
        ConversationEvent::Edit {
            tool: tool.to_owned(),
            file: EditedFile {
                path: path.to_owned(),
                change,
                added: count.0,
                removed: count.1,
                patch: Some(patch.to_owned()),
            },
        }
    }

    #[test]
    fn the_folder_of_a_worktree_is_its_path_with_dashes() {
        assert_eq!(folder(Path::new(WORKTREE)), "-home-a--x-w-1");
        assert_eq!(folder(Path::new("/a/é/😀")), "-a-----");
        assert_eq!(folder(Path::new("/a/😀b")), "-a---b");
    }

    #[test]
    fn a_conversation_that_is_not_there_is_empty() {
        let claude = Claude::new();

        assert_eq!(claude.read(0), Ok(ConversationPart::default()));
        assert!(
            matches!(claude.read(1), Err(RunnerError::Refused { code, .. }) if code == "no_such_place")
        );
    }

    #[test]
    fn a_worktree_reached_through_a_link_is_read_where_it_leads() {
        let claude = Claude::new();
        let place = tempfile::tempdir().expect("a folder");
        let real = place.path().join("real");

        fs::create_dir(&real).expect("a folder");

        let real = fs::canonicalize(&real).expect("its real path");
        let link = place.path().join("link");

        std::os::unix::fs::symlink(&real, &link).expect("a link");

        let folder = claude.config.path().join("projects").join(folder(&real));
        let edited = json!({
            "filePath": real.join("src/a.rs"),
            "structuredPatch": [{ "oldStart": 1, "oldLines": 1, "newStart": 1, "newLines": 1, "lines": ["-a", "+b"] }],
        });

        fs::create_dir_all(&folder).expect("a folder");
        fs::write(
            folder.join(format!("{}.jsonl", claude.id)),
            format!("{}\n", result("t-1", "ok", edited)),
        )
        .expect("it writes");

        let read = |worktree: &Path| {
            let part = read_in(claude.config.path(), worktree, claude.id, Reading::From(0));
            let part = part.expect("a part");
            let paths = part
                .entries
                .into_iter()
                .filter_map(|entry| match entry.what {
                    ConversationEvent::Edit { file, .. } => Some(file.path),
                    _ => None,
                });

            paths.collect::<Vec<_>>()
        };

        assert_eq!(read(&link), ["src/a.rs"]);

        // Once the worktree is gone, its real path, which the run keeps, still finds the file: the link no longer does.
        fs::remove_dir(&real).expect("it is removed");
        assert_eq!(read(&real), ["src/a.rs"]);
        assert_eq!(read(&link), Vec::<String>::new());
    }

    #[test]
    fn the_folder_of_a_long_path_is_found_by_its_start() {
        let claude = Claude::new();
        let long = format!("/{}", "a".repeat(NAME + 20));
        let cut = format!("-{}", "a".repeat(NAME - 1));

        // Another folder, which Claude Code would make for a path with the same start, holds no such file.
        for folder in [format!("{cut}-other"), format!("{cut}-1x2y3z")] {
            fs::create_dir_all(claude.config.path().join("projects").join(folder))
                .expect("a folder");
        }

        let folder = claude.config.path().join(format!("projects/{cut}-1x2y3z"));
        let file = folder.join(format!("{}.jsonl", claude.id));

        fs::write(file, format!("{}\n", user(json!("Hi.")))).expect("it writes");

        let read = |worktree: &str| {
            read_in(
                claude.config.path(),
                Path::new(worktree),
                claude.id,
                Reading::From(0),
            )
        };

        assert_eq!(read(&long).expect("a part").entries.len(), 1);

        // A path that Claude Code does not cut has its file in its own folder alone.
        assert_eq!(read("/elsewhere"), Ok(ConversationPart::default()));
    }

    #[test]
    fn a_text_a_tool_and_its_result_are_read_with_their_time() {
        let claude = Claude::new();

        claude.add(&[
            user(json!("Write.")),
            assistant(json!([{ "type": "thinking", "thinking": "Hm.", "signature": "s" }]), Some("tool_use")),
            assistant(json!([{ "type": "text", "text": "I *look*." }]), Some("tool_use")),
            assistant(
                json!([{ "type": "tool_use", "id": "t-1", "name": "Bash", "input": { "command": "ls", "n": 1 } }]),
                Some("tool_use"),
            ),
            result("t-1", "a.rs", json!({ "stdout": "a.rs", "stderr": "", "interrupted": false })),
            user(json!([{
                "type": "tool_result",
                "tool_use_id": "t-2",
                "is_error": true,
                "content": [{ "type": "text", "text": "no" }, { "type": "image", "source": {} }, { "type": "text", "text": "way" }],
            }])),
            assistant(json!([{ "type": "thinking", "thinking": "Done." }]), Some("end_turn")),
            assistant(json!([{ "type": "text", "text": "Done." }]), Some("end_turn")),
        ]);

        let part = claude.read(0).expect("a part");
        let what: Vec<_> = part
            .entries
            .iter()
            .map(|entry| entry.what.clone())
            .collect();

        assert_eq!(
            what,
            [
                words("Write."),
                said("I *look*."),
                ConversationEvent::Tool {
                    id: "t-1".to_owned(),
                    name: "Bash".to_owned(),
                    input: piece(r#"{"command":"ls","n":1}"#),
                },
                ConversationEvent::Result {
                    tool: "t-1".to_owned(),
                    text: piece("a.rs"),
                    error: false,
                },
                ConversationEvent::Result {
                    tool: "t-2".to_owned(),
                    text: piece("no\n[image]\nway"),
                    error: true,
                },
                said("Done."),
                ConversationEvent::End,
            ]
        );
        assert_eq!(part.entries[0].at.as_deref(), Some("2026-12-23T10:04:06Z"));
        assert_eq!(part.entries[1].at.as_deref(), Some("2026-12-23T10:04:05Z"));

        // Each entry is at the start of its line, and the next one of the same line after it.
        let len = |line: &Value| format!("{line}\n").len() as u64;
        let last = claude.file().metadata().expect("the file").len();
        let end = &part.entries[5..];

        assert_eq!(part.entries[0].place, 0);
        assert_eq!(end[1].place, end[0].place + 1);
        assert_eq!(
            end[0].place
                + len(&assistant(
                    json!([{ "type": "text", "text": "Done." }]),
                    Some("end_turn")
                )),
            last
        );
        assert_eq!((part.next, part.more), (last, false));
    }

    #[test]
    fn the_changes_of_files_follow_their_result() {
        let claude = Claude::new();
        let edited = json!({
            "filePath": "/home/a/.x/w-1/src/a.rs",
            "oldString": "a",
            "newString": "b",
            "originalFile": "x\na\n",
            "structuredPatch": [{ "oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 2, "lines": [" x", "-a", "+b"] }],
            "userModified": false,
        });
        let created = json!({
            "type": "create",
            "filePath": "/home/a/.x/w-1/new.md",
            "content": "# A\n\nB\n",
            "structuredPatch": [],
            "originalFile": null,
        });
        let command = json!({
            "stdout": "",
            "stderr": "",
            "bashEditDiff": {
                "files": [
                    { "filePath": "/tmp/out.txt", "hunks": [{ "oldStart": 0, "oldLines": 0, "newStart": 1, "newLines": 1, "lines": ["+o"] }], "created": true },
                    { "filePath": "/home/a/.x/w-1/old.rs", "hunks": [{ "oldStart": 1, "oldLines": 1, "newStart": 0, "newLines": 0, "lines": ["-z"] }], "deleted": true },
                    { "filePath": "/home/a/.x/w-1/same.rs", "hunks": [] },
                ],
                "changedFiles": [],
                "moreFiles": 0,
            },
        });

        claude.add(&[
            result("t-1", "ok", edited),
            result("t-2", "ok", created),
            result("t-3", "ok", command),
        ]);

        let (what, _) = claude.what(0);
        let result = |tool: &str| ConversationEvent::Result {
            tool: tool.to_owned(),
            text: piece("ok"),
            error: false,
        };

        assert_eq!(
            what,
            [
                result("t-1"),
                edit(
                    "t-1",
                    "src/a.rs",
                    Edited::Changed,
                    (1, 1),
                    "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,2 @@\n x\n-a\n+b\n",
                ),
                result("t-2"),
                edit(
                    "t-2",
                    "new.md",
                    Edited::Added,
                    (3, 0),
                    "diff --git a/new.md b/new.md\n--- /dev/null\n+++ b/new.md\n@@ -0,0 +1,3 @@\n+# A\n+\n+B\n",
                ),
                result("t-3"),
                edit(
                    "t-3",
                    "/tmp/out.txt",
                    Edited::Added,
                    (1, 0),
                    "diff --git a//tmp/out.txt b//tmp/out.txt\n--- /dev/null\n+++ b//tmp/out.txt\n@@ -0,0 +1,1 @@\n+o\n",
                ),
                edit(
                    "t-3",
                    "old.rs",
                    Edited::Removed,
                    (0, 1),
                    "diff --git a/old.rs b/old.rs\n--- a/old.rs\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-z\n",
                ),
            ]
        );
    }

    #[test]
    fn the_files_whose_change_is_not_given_are_named() {
        let claude = Claude::new();
        let path = |n: usize| format!("{WORKTREE}/{n}.rs");
        let file = |n: usize| json!({ "filePath": path(n), "hunks": [{ "oldStart": 0, "oldLines": 0, "newStart": 1, "newLines": 1, "lines": ["+a"] }] });
        let command = |given: usize, named: usize, more: u64| {
            json!({ "bashEditDiff": {
                "files": (0..given).map(file).collect::<Vec<_>>(),
                "changedFiles": (0..named).map(path).collect::<Vec<_>>(),
                "moreFiles": more,
            } })
        };

        claude.add(&[
            result("t-1", "ok", command(5, 7, 2)),
            result("t-2", "ok", command(5, 5, 4)),
            result("t-3", "ok", command(0, 2, 2)),
            result("t-4", "ok", command(2, 2, 0)),
        ]);

        let (what, _) = claude.what(0);
        let given = |tool: &str| {
            let is_edit = |what: &&ConversationEvent| matches!(what, ConversationEvent::Edit { tool: of, .. } if of == tool);

            what.iter().filter(is_edit).count()
        };
        let more: Vec<_> = what
            .iter()
            .filter(|what| matches!(what, ConversationEvent::MoreEdits { .. }))
            .cloned()
            .collect();
        let others = |tool: &str, paths: &[&str], left_out| ConversationEvent::MoreEdits {
            tool: tool.to_owned(),
            paths: paths.iter().map(|&path| path.to_owned()).collect(),
            left_out,
        };

        assert_eq!(["t-1", "t-2", "t-3", "t-4"].map(given), [5, 5, 0, 2]);
        assert_eq!(
            more,
            [
                others("t-1", &["5.rs", "6.rs"], 0),
                others("t-2", &[], 4),
                others("t-3", &["0.rs", "1.rs"], 0),
            ]
        );

        // After the changes that are given.
        assert_eq!(what[6], more[0]);
    }

    #[test]
    fn what_a_tool_is_given_keeps_the_order_of_the_file() {
        let claude = Claude::new();
        let input = r#"{"file_path":"src/a.rs","content":"b","z":{"y":1,"x":2},"a":1.0}"#;
        let tool = |block: &str| {
            format!(
                r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":"I write."}},{block}]}}}}"#
            ) + "\n"
        };

        claude.write(&tool(&format!(
            r#"{{"type":"tool_use","id":"t-1","name":"Write","input":{input}}}"#
        )));
        claude.write(&tool(r#"{"type":"tool_use","id":"t-2","name":"Look"}"#));

        // A block of another form does not hide the input of the others.
        claude.write(&tool(
            r#"12,{"type":"tool_use","id":"t-3","name":"Write","input":{"a":1}}"#,
        ));

        let (what, _) = claude.what(0);
        let inputs: Vec<&str> = what
            .iter()
            .filter_map(|what| match what {
                ConversationEvent::Tool { input, .. } => Some(input.text.as_str()),
                _ => None,
            })
            .collect();

        assert_eq!(inputs, [input, "{}", r#"{"a":1}"#]);

        // A long one, once cut, still says its file.
        let claude = Claude::new();
        let content = "x".repeat(20 * 1024);

        claude.write(&tool(&format!(
            r#"{{"type":"tool_use","id":"t-1","name":"Write","input":{{"file_path":"src/a.rs","content":"{content}"}}}}"#
        )));

        let part = crate::conversation::bound(claude.read(0).expect("a part"), &[]);
        let ConversationEvent::Tool { input, .. } = &part.entries[1].what else {
            panic!("{:?}", part.entries[1]);
        };

        assert!(input.left_out > 0);
        assert!(
            input
                .text
                .starts_with(r#"{"file_path":"src/a.rs","content":"xx"#)
        );
    }

    #[test]
    fn a_patch_past_its_bound_is_left_out_and_counted() {
        let lines: Vec<String> = (0..10_000).map(|n| format!("+line {n}")).collect();
        let hunk = json!({ "oldStart": 0, "oldLines": 0, "newStart": 1, "newLines": 10_000, "lines": lines });
        let file = edited("/w/a.txt", Edited::Changed, &[hunk], Path::new("/w"));

        assert_eq!((file.added, file.removed, file.patch), (10_000, 0, None));
    }

    #[test]
    fn what_the_program_keeps_for_itself_is_left_out() {
        let claude = Claude::new();
        let mut meta = user(json!("<local-command-caveat>x</local-command-caveat>"));
        let mut sidechain = assistant(
            json!([{ "type": "text", "text": "Sub." }]),
            Some("end_turn"),
        );
        let mut summary = user(json!("This session is being continued."));

        let mut notice = user(json!("<task-notification>x</task-notification>"));

        notice["origin"] = json!({ "kind": "task-notification" });
        meta["isMeta"] = json!(true);
        sidechain["isSidechain"] = json!(true);
        summary["isCompactSummary"] = json!(true);
        claude.add(&[
            json!({ "type": "queue-operation", "operation": "enqueue", "content": "x" }),
            json!({ "type": "file-history-snapshot", "snapshot": {} }),
            json!({ "type": "system", "subtype": "compact_boundary", "content": "Conversation compacted" }),
            json!({ "type": "attachment", "attachment": { "type": "hook_success", "content": "x" } }),
            json!({ "type": "attachment", "attachment": { "type": "queued_command", "commandMode": "task-notification", "prompt": "x" } }),
            json!({ "type": "a-kind-to-come", "message": { "content": "x" } }),
            json!({ "type": "assistant", "message": "not an object" }),
            json!({ "type": "user", "message": { "content": 12 } }),
            meta,
            notice,
            sidechain,
            summary,
            assistant(json!([{ "type": "redacted_thinking", "data": "x" }, { "type": "a_block_to_come" }]), None),
        ]);

        let (what, next) = claude.what(0);

        assert_eq!(what, []);
        assert_eq!(next, claude.file().metadata().expect("the file").len());
    }

    #[test]
    fn words_at_rest_and_words_that_came_while_it_worked_are_read() {
        let claude = Claude::new();

        claude.add(&[
            user(json!([{ "type": "text", "text": "Look." }, { "type": "image", "source": {} }])),
            json!({
                "type": "attachment",
                "timestamp": "2026-12-23T10:04:07Z",
                "attachment": { "type": "queued_command", "commandMode": "prompt", "prompt": "And this." },
            }),
        ]);

        assert_eq!(claude.what(0).0, [words("Look."), words("And this.")]);
    }

    /// `text` as Claude Code keeps a paste, under `id`.
    fn pasted(id: &str, text: &str) -> String {
        format!("<pasted_content id=\"{id}\">\n{text}\n</pasted_content id=\"{id}\">")
    }

    #[test]
    fn a_pasted_text_is_read_as_it_was_sent() {
        let claude = Claude::new();
        let text = "Look at x.\n\n  Then at y.\n";
        let pair = pasted("a1b2", text);

        claude.add(&[
            // At rest: nothing typed, then something typed before, after, and around two of them.
            user(json!(format!("\n\n{pair}\n"))),
            user(json!([{ "type": "text", "text": format!("\n\n{pair}\n") }])),
            user(json!(format!("Read this. \n\n{pair}\n"))),
            user(json!(format!("\n\n{pair}\n\n Go."))),
            user(json!(format!(
                "A \n\n{pair}\n\n B \n\n{}\n",
                pasted("c3d4", "C")
            ))),
            // While it worked: nothing is around the pair.
            json!({
                "type": "attachment",
                "attachment": { "type": "queued_command", "commandMode": "prompt", "prompt": pair },
            }),
        ]);

        let expected = [
            text.to_owned(),
            text.to_owned(),
            format!("Read this. {text}"),
            format!("{text} Go."),
            format!("A {text} B C"),
            text.to_owned(),
        ];

        assert_eq!(claude.what(0).0, expected.map(|text| words(&text)));
    }

    #[test]
    fn a_tag_that_is_no_paste_stays() {
        let within = format!("It says:\n{}\nNo?", pasted("c3d4", "z"));

        assert_eq!(unpasted(&pasted("a1b2", &within)), within);

        for text in [
            "<pasted_content id=\"a1b2\">\nalone",
            "alone\n</pasted_content id=\"a1b2\">",
            "<pasted_content id=\"a1b2\">\nx\n</pasted_content id=\"c3d4\">",
            "<pasted_content id=\"a1b2\">\nx\n</pasted_content id=\"a1b2\"> and on",
            "<pasted_content id=\"a1b2\">x\n</pasted_content id=\"a1b2\">",
            "<pasted_content id=\"a1b2",
            "Typed.\n\nWith a blank line.\n",
        ] {
            assert_eq!(unpasted(text), text);
        }

        let inline = format!("In a line: {}", pasted("a1b2", "x"));

        assert_eq!(unpasted(&inline), inline);

        // A tag with no partner hides no paste after it.
        let text = format!(
            "<pasted_content id=\"c3d4\">\n\n\n{}\n",
            pasted("a1b2", "x")
        );

        assert_eq!(unpasted(&text), "<pasted_content id=\"c3d4\">\nx");
    }

    #[test]
    fn a_half_written_line_is_read_again_once_whole() {
        let claude = Claude::new();
        let line = user(json!("Whole.")).to_string();
        let (half, rest) = line.split_at(10);

        claude.add(&[user(json!("First."))]);
        claude.write(half);

        let (what, next) = claude.what(0);

        assert_eq!(what, [words("First.")]);

        // Nothing is read twice, and nothing is missed.
        assert_eq!(claude.what(next), (vec![], next));

        claude.write(&format!("{rest}\n"));

        let (what, last) = claude.what(next);

        assert_eq!(what, [words("Whole.")]);
        assert_eq!(last, next + line.len() as u64 + 1);
    }

    #[test]
    fn a_line_that_does_not_parse_is_skipped() {
        let claude = Claude::new();

        claude.write("{\"type\": \"user\", \"message\n");
        claude.write("\n");
        claude.add(&[user(json!("After."))]);

        assert_eq!(claude.what(0).0, [words("After.")]);
    }

    #[test]
    fn a_place_that_is_no_line_start_is_refused() {
        let claude = Claude::new();

        claude.add(&[user(json!("A."))]);

        let len = claude.file().metadata().expect("the file").len();

        for from in [1, len - 1, len + 1] {
            let refused = claude.read(from);

            assert!(
                matches!(refused, Err(RunnerError::Refused { ref code, .. }) if code == "no_such_place"),
                "{from}"
            );
        }

        assert_eq!(claude.what(len), (vec![], len));
    }

    #[test]
    fn a_part_stops_at_its_budget() {
        let claude = Claude::new();
        let long = "x".repeat(100 * 1024);

        claude.add(&[user(json!(long)), user(json!(long)), user(json!(long))]);

        let first = claude.read(0).expect("a part");
        let rest = claude.read(first.next).expect("a part");

        assert_eq!((first.entries.len(), first.more), (2, true));
        assert_eq!((rest.entries.len(), rest.more), (1, false));
        assert_eq!(rest.next, claude.file().metadata().expect("the file").len());
    }

    #[test]
    fn a_line_past_the_budget_is_read_whole_and_alone() {
        let claude = Claude::new();
        let long = "x".repeat(300 * 1024);

        claude.add(&[user(json!(long)), user(json!("After."))]);

        let first = claude.read(0).expect("a part");

        assert_eq!((first.entries.len(), first.more), (1, true));
        assert_eq!(claude.what(first.next).0, [words("After.")]);
    }

    #[test]
    fn a_line_is_read_no_further_than_the_room_that_is_left() {
        let claude = Claude::new();
        let before = user(json!("Before.")).to_string();

        // A line that is still being written, and already past the budget.
        claude.write(&format!("{before}\n"));
        claude.write(&"x".repeat(300 * 1024));

        let first = claude.read(0).expect("a part");
        let start = before.len() as u64 + 1;

        assert_eq!(
            (first.entries.len(), first.next, first.more),
            (1, start, false)
        );
        assert_eq!(claude.what(start), (vec![], start));
    }

    #[test]
    fn words_of_the_user_that_say_where_they_are_from_are_read() {
        let claude = Claude::new();
        let mut typed = user(json!("Typed."));

        typed["origin"] = json!({ "kind": "human" });
        claude.add(&[typed]);

        assert_eq!(claude.what(0).0, [words("Typed.")]);
    }

    #[test]
    fn a_line_too_long_to_hold_is_skipped() {
        let claude = Claude::new();

        claude.write(&"x".repeat(LINE + 1));
        claude.write("\n");
        claude.add(&[user(json!("After."))]);

        let first = claude.read(0).expect("a part");

        assert_eq!(
            (first.entries, first.next, first.more),
            (vec![], LINE as u64 + 2, true)
        );
        assert_eq!(claude.what(first.next).0, [words("After.")]);
    }

    #[test]
    fn the_parts_back_to_the_start_are_the_whole_conversation() {
        let claude = Claude::new();

        // Lines of many lengths, some past the budget, and some that are not shown.
        for n in 0..400_usize {
            let text = "x".repeat(n * 7919 % 9000);

            claude.add(&[match n {
                100 | 101 | 399 => user(json!("x".repeat(300 * 1024))),
                _ if n % 3 == 0 => json!({ "type": "system", "content": text }),
                _ => assistant(json!([{ "type": "text", "text": text }]), Some("end_turn")),
            }]);
        }

        let parts = claude.back();

        assert!(parts.len() > 5, "{}", parts.len());
        assert_eq!(
            parts.last().map(|part| (part.next, part.more)),
            Some((claude.len(), false))
        );

        for part in &parts {
            assert!(part.next - part.first <= BUDGET || part.entries.len() == 1);
        }

        let back: Vec<_> = parts.into_iter().flat_map(|part| part.entries).collect();

        assert_eq!(back, claude.whole());
    }

    #[test]
    fn a_part_back_begins_at_the_earliest_line_within_the_budget() {
        let claude = Claude::new();
        let line = |len: u64| {
            format!(
                "{}\n",
                "x".repeat(usize::try_from(len - 1).expect("a length"))
            )
        };
        let first = || claude.part(Reading::Last).expect("a part").first;

        // The budget exactly, from the start, then after a line.
        claude.write(&line(BUDGET / 2));
        claude.write(&line(BUDGET / 2));
        assert_eq!(first(), 0);
        claude.write(&line(BUDGET / 2));
        assert_eq!(first(), BUDGET / 2);

        // One byte more.
        claude.write(&line(BUDGET / 2 + 1));
        assert_eq!(first(), BUDGET / 2 * 3);

        // An empty line, after one that the budget cannot hold.
        claude.write(&line(BUDGET));
        claude.write("\n");
        assert_eq!(first(), claude.len() - 1);
    }

    #[test]
    fn a_last_line_half_written_is_left_to_the_next_read() {
        let claude = Claude::new();
        let line = user(json!("Whole.")).to_string();
        let (half, rest) = line.split_at(10);

        claude.write(half);
        assert_eq!(claude.part(Reading::Last), Ok(ConversationPart::default()));

        claude.write(&format!("{rest}\n"));
        claude.write(half);

        let last = claude.part(Reading::Last).expect("a part");

        assert_eq!(
            (last.first, last.next, last.more),
            (0, line.len() as u64 + 1, false)
        );
        assert_eq!(last.entries.len(), 1);
        assert_eq!(claude.what(last.next), (vec![], last.next));

        claude.write(&format!("{rest}\n"));
        assert_eq!(
            claude.what(last.next),
            (vec![words("Whole.")], claude.len())
        );
    }

    #[test]
    fn a_line_past_the_budget_or_too_long_to_hold_is_passed_going_back() {
        let claude = Claude::new();

        claude.add(&[user(json!("Before."))]);

        let before = claude.len();

        claude.write(&"x".repeat(LINE + 1));
        claude.write("\n");

        let after = claude.len();

        claude.add(&[user(json!("x".repeat(300 * 1024)))]);

        let parts: Vec<_> = claude
            .back()
            .into_iter()
            .map(|part| (part.first, part.next, part.entries.len()))
            .collect();

        assert_eq!(
            parts,
            [(0, before, 1), (before, after, 0), (after, claude.len(), 1)]
        );
    }

    #[test]
    fn a_part_back_that_shows_nothing_still_goes_back() {
        let claude = Claude::new();
        let hidden = json!({ "type": "system", "content": "x".repeat(200 * 1024) });

        claude.add(&[user(json!("First.")), hidden.clone(), hidden]);

        let last = claude.part(Reading::Last).expect("a part");

        assert_eq!(last.entries, []);
        assert!(last.first > 0);

        let before = claude.part(Reading::Before(last.first)).expect("a part");

        assert_eq!((before.entries.len(), before.first), (1, 0));
    }

    #[test]
    fn a_part_ends_at_the_start_of_a_line_alone() {
        let claude = Claude::new();
        let refused = |before| {
            let part = claude.part(Reading::Before(before));

            matches!(part, Err(RunnerError::Refused { ref code, .. }) if code == "no_such_place")
        };

        // A file that is not there.
        assert_eq!(claude.part(Reading::Last), Ok(ConversationPart::default()));
        assert_eq!(
            claude.part(Reading::Before(0)),
            Ok(ConversationPart::default())
        );
        assert!(refused(1));

        claude.add(&[user(json!("A."))]);

        for before in [1, claude.len() - 1, claude.len() + 1] {
            assert!(refused(before), "{before}");
        }

        let none = claude.part(Reading::Before(0)).expect("a part");

        assert_eq!(
            (none.entries, none.first, none.next, none.more),
            (vec![], 0, 0, true)
        );
    }
}
