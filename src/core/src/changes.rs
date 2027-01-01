//! What the branch of a run changes against main, read from git in its worktree.

use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fmt;
use std::iter;
use std::path::{Path, PathBuf};

use flow_api::{ChangedFile, Changes, FileChange};

use crate::git::{self, GitError, Read};

/// The most entries of each list of an answer. Past it, the UI could not show them all, and the answer would grow with
/// the size of the change: `left_out` counts the rest.
const ENTRIES: usize = 500;

/// The most bytes of the patch of one file. A larger one is no longer read on a screen: it is folded, with its counts.
const PATCH: usize = 64 * 1024;

/// The most lines added and removed in the patch of one file, for the same reason as [`PATCH`].
const LINES: u32 = 2_000;

/// The most bytes of all the patches of one answer, which travels whole as JSON and which the UI parses whole. The read of
/// the patch itself stops there: a minified line can be many MiB, so the counts of lines do not bound the bytes. A file
/// folded by its lines is left out of that read, but one over [`PATCH`] in fewer lines still spends its bytes, and
/// folds the files after it once they are spent.
const PATCHES: usize = 1024 * 1024;

/// The most bytes of the pathspecs that leave the files folded by their lines out of the read of the patch: the command
/// line of git stays bounded, under what any system takes. Windows takes the least, 32,767 characters for the whole
/// line, which holds the worktree and the options too.
const ARGUMENTS: usize = 16 * 1024;

/// The most bytes read of the list of the files and of the paths in no commit: far more than [`ENTRIES`] of them take,
/// while git still cannot fill the memory with a change of a million files.
const LISTS: usize = 4 * 1024 * 1024;

/// Why the changes of a run cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangesError {
    /// The run has no worktree yet, or no longer.
    NoWorktree,
    /// The worktree of the run is no longer a folder.
    Gone(PathBuf),
    /// The repository of the worktree has neither `origin/HEAD` nor `origin/main`.
    NoMain(PathBuf),
    /// Git did not tell them.
    Git(GitError),
}

impl fmt::Display for ChangesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoWorktree => f.write_str("the run has no worktree"),
            Self::Gone(worktree) => write!(f, "the worktree {} is gone", worktree.display()),
            Self::NoMain(worktree) => write!(
                f,
                "the repository of {} has neither origin/HEAD nor origin/main",
                worktree.display()
            ),
            Self::Git(error) => write!(f, "git does not tell the changes: {error}"),
        }
    }
}

impl Error for ChangesError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for ChangesError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

/// What the branch of `worktree` changes against main. It only reads, with no lock of git, so it never waits for an
/// agent that works there.
pub(crate) async fn read(worktree: &Path) -> Result<Changes, ChangesError> {
    let is_folder = tokio::fs::metadata(worktree)
        .await
        .is_ok_and(|metadata| metadata.is_dir());

    if !is_folder {
        return Err(ChangesError::Gone(worktree.to_owned()));
    }

    let main = git::main(worktree)
        .await?
        .ok_or_else(|| ChangesError::NoMain(worktree.to_owned()))?;
    let head = git::head(worktree).await?;
    let base = git::merge_base(worktree, &head, main).await?;
    let (listed, uncommitted) = tokio::try_join!(
        git::diff_files(worktree, &base, &head, LISTS),
        git::uncommitted(worktree, LISTS),
    )?;
    let (mut listed, mut left_out) = listed_files(&listed.bytes);
    let without = without_patch(&mut listed);
    let patch = git::diff_patch(worktree, &base, &head, &without, PATCHES).await?;

    // Past the rename limit of git, a read that leaves out some files may pair others as renames where the listing
    // does not: their pieces then match no entry. A read of every file sees what the listing saw.
    if take_pieces(&mut listed, &patch) && !without.is_empty() {
        let patch = git::diff_patch(worktree, &base, &head, &[], PATCHES).await?;

        take_pieces(&mut listed, &patch);
    }

    let mut files = listed.into_iter().map(Listed::into_file).collect();
    let mut uncommitted = paths(&uncommitted);

    left_out += cut(&mut files) + cut(&mut uncommitted);

    Ok(Changes {
        base,
        head,
        files,
        uncommitted,
        left_out: u32::try_from(left_out).unwrap_or(u32::MAX),
    })
}

/// Keeps the first [`ENTRIES`] of `list`, and gives how many it left out.
fn cut<T>(list: &mut Vec<T>) -> usize {
    let left_out = list.len().saturating_sub(ENTRIES);

    list.truncate(ENTRIES);
    left_out
}

/// A file of the listing of git, whose patch is still to take.
#[derive(Debug)]
struct Listed {
    /// The file, with no patch yet.
    file: ChangedFile,
    /// How many pieces of the patch are its own, in order: two for a change of type, such as a file that becomes a
    /// link, which git gives as a removal then an addition; none once it is left out of the patch.
    pieces: usize,
    /// Whether its paths are git's, byte for byte: one that is not UTF-8 cannot be named to git again.
    exact: bool,
    /// The line that starts each of its pieces, `diff --git a/<old> b/<new>`, with its paths as git writes them.
    header: Vec<u8>,
    /// Its pieces, joined, once a read of the patch gave them all.
    patch: Option<Vec<u8>>,
}

impl Listed {
    /// Its path, then its old one when it was renamed.
    fn paths(&self) -> impl Iterator<Item = &String> {
        iter::once(&self.file.path).chain(&self.file.old_path)
    }

    /// The file, with its patch unless it is folded.
    fn into_file(self) -> ChangedFile {
        let Self {
            mut file, patch, ..
        } = self;
        let shown = !file.binary && !too_long(&file);

        file.patch = patch
            .filter(|patch| shown && !patch.is_empty() && patch.len() <= PATCH)
            .map(|patch| text(&patch));
        file
    }
}

/// Whether `file` adds and removes too many lines for its patch to be read on a screen.
fn too_long(file: &ChangedFile) -> bool {
    file.added.saturating_add(file.removed) > LINES
}

/// Leaves out of the patch the files that are folded by their lines, and gives their paths, the old one of a rename too:
/// their patch would spend the bytes of [`PATCHES`], and no answer holds it. None is left out when their pathspecs would
/// be over [`ARGUMENTS`], so that the command line stays bounded. Nor is a file whose path is not git's byte for byte,
/// which git would not find, nor one whose path is a folder of another path, such as a file that became a folder: its
/// pathspec would leave out what is under it too. Each keeps its piece.
fn without_patch(listed: &mut [Listed]) -> Vec<String> {
    let known: BTreeSet<String> = listed.iter().flat_map(Listed::paths).cloned().collect();
    let is_folder = |path: &String| {
        let under = format!("{path}/");

        known
            .range(under.clone()..)
            .next()
            .is_some_and(|next| next.starts_with(&under))
    };
    let mut folded: Vec<&mut Listed> = listed
        .iter_mut()
        .filter(|entry| entry.exact && too_long(&entry.file) && !entry.paths().any(is_folder))
        .collect();
    let paths: Vec<String> = folded
        .iter()
        .flat_map(|entry| entry.paths())
        .cloned()
        .collect();
    let size: usize = paths
        .iter()
        .map(|path| git::EXCLUDE.len() + path.len())
        .sum();

    if size > ARGUMENTS {
        return Vec::new();
    }

    for entry in &mut folded {
        entry.pieces = 0;
    }

    paths
}

/// Gives each entry of `listed` that has no patch yet its pieces of `patch`, as [`git::diff_patch`] gives it: those
/// whose header is its own, all of them. A piece that matches no entry is dropped. Says whether the read paired the
/// files otherwise than the listing: a complete piece matched no entry, or an entry that expected pieces before the
/// point where the read was cut got none.
fn take_pieces(listed: &mut [Listed], patch: &Read) -> bool {
    let mut pieces = pieces(&patch.bytes);

    // The last piece of a cut read is cut too, or may be: the patches from it on are folded.
    if patch.cut {
        pieces.pop();
    }

    let mut by_header: HashMap<&[u8], Vec<&[u8]>> = HashMap::new();

    for piece in pieces {
        let header = piece
            .split(|&byte| byte == b'\n')
            .next()
            .unwrap_or_default();

        by_header.entry(header).or_default().push(piece);
    }

    // Wherever the read was cut: a piece of a rename that the listing does not pair may come before any piece that
    // matches, or be the only one.
    let is_stray = by_header
        .keys()
        .any(|header| !listed.iter().any(|entry| entry.header == *header));
    let mut missed = Vec::new();

    for (at, entry) in listed.iter_mut().enumerate() {
        if entry.pieces == 0 || entry.patch.is_some() {
            continue;
        }

        match by_header.get(entry.header.as_slice()) {
            Some(own) if own.len() == entry.pieces => {
                entry.patch = Some(own.concat());
            }
            _ => missed.push(at),
        }
    }

    // A cut read gives the pieces in the order of the listing up to its cut: an entry after the last one that it gave
    // may only be past the cut.
    let before = match patch.cut {
        true => listed
            .iter()
            .rposition(|entry| entry.patch.is_some())
            .unwrap_or(0),
        false => listed.len(),
    };

    is_stray || missed.first().is_some_and(|&first| first < before)
}

/// The line `diff --git a/<old> b/<new>` that git writes before each piece of the patch of the file at `path`, once at
/// `old`, with no quoting of the bytes that are not ASCII, as with `core.quotePath=false`.
fn header(old: &[u8], path: &[u8]) -> Vec<u8> {
    let mut header = b"diff --git ".to_vec();

    header.extend(quoted(b"a/", old));
    header.push(b' ');
    header.extend(quoted(b"b/", path));
    header
}

/// `prefix` then `path`, as git writes a path in the header of a patch: whole in `"` when it holds a `"`, a `\` or a
/// control character, each of them written in the style of C.
fn quoted(prefix: &[u8], path: &[u8]) -> Vec<u8> {
    let is_plain = |byte: u8| !(byte < 0x20 || byte == 0x7f || byte == b'"' || byte == b'\\');

    if path.iter().all(|&byte| is_plain(byte)) {
        return [prefix, path].concat();
    }

    let mut quoted = vec![b'"'];

    quoted.extend(prefix);

    for &byte in path {
        let escape = match byte {
            0x07 => Some(b'a'),
            0x08 => Some(b'b'),
            b'\t' => Some(b't'),
            b'\n' => Some(b'n'),
            0x0b => Some(b'v'),
            0x0c => Some(b'f'),
            b'\r' => Some(b'r'),
            b'"' | b'\\' => Some(byte),
            _ => None,
        };

        match escape {
            Some(letter) => quoted.extend([b'\\', letter]),
            None if is_plain(byte) => quoted.push(byte),
            None => quoted.extend(format!("\\{byte:03o}").bytes()),
        }
    }

    quoted.push(b'"');
    quoted
}

/// The files of `--raw --numstat -z`: first a record of `--raw` for each file, then one of `--numstat`, in the same
/// order. Gives too how many files the listing names with no counts, which a cut read left out. What a cut read left at
/// its end is not taken.
fn listed_files(bytes: &[u8]) -> (Vec<Listed>, usize) {
    let mut fields = complete_fields(bytes);
    let (mut listed, mut counted) = (Vec::new(), 0);

    while let Some(field) = fields.next() {
        if let Some(meta) = field.strip_prefix(b":") {
            // `:<mode> <mode> <hash> <hash> <status>`, then a path, or two for a rename or a copy.
            let status = meta.rsplit(|&byte| byte == b' ').next().unwrap_or_default();
            let change = match status.first() {
                Some(b'A') => FileChange::Added,
                Some(b'D') => FileChange::Removed,
                Some(b'R') => FileChange::Renamed,
                _ => FileChange::Changed,
            };
            let Some(first) = fields.next() else { break };
            let (path, source) = match status.first() {
                Some(b'R' | b'C') => {
                    let Some(second) = fields.next() else { break };

                    (second, Some(first))
                }
                _ => (first, None),
            };
            let old = source.filter(|_| change == FileChange::Renamed);
            let exact = [Some(path), old]
                .into_iter()
                .flatten()
                .all(|path| std::str::from_utf8(path).is_ok());

            listed.push(Listed {
                file: ChangedFile {
                    path: text(path),
                    old_path: old.map(text),
                    change,
                    added: 0,
                    removed: 0,
                    binary: false,
                    patch: None,
                },
                pieces: if status.first() == Some(&b'T') { 2 } else { 1 },
                exact,
                header: header(source.unwrap_or(path), path),
                patch: None,
            });

            continue;
        }

        // `<added>\t<removed>\t<path>`, or with no path and then two for a rename or a copy; `-` for a binary file.
        let mut parts = field.splitn(3, |&byte| byte == b'\t');
        let (added, removed, path) = (parts.next(), parts.next(), parts.next());
        let number = |part: Option<&[u8]>| std::str::from_utf8(part?).ok()?.parse().ok();

        if path == Some(b"") && (fields.next().is_none() || fields.next().is_none()) {
            break;
        }

        if let Some(entry) = listed.get_mut(counted) {
            let (added, removed) = (number(added), number(removed));

            entry.file.binary = added.is_none() && removed.is_none();
            (entry.file.added, entry.file.removed) = (added.unwrap_or(0), removed.unwrap_or(0));
        }

        counted += 1;
    }

    let left_out = listed.len().saturating_sub(counted);

    listed.truncate(counted);
    (listed, left_out)
}

/// The fields of `bytes`, each ended by a NUL: what is after the last one is cut, and left out.
fn complete_fields(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut fields: Vec<_> = bytes.split(|&byte| byte == 0).collect();

    // After the last NUL: nothing, or what a cut read left.
    fields.pop();
    fields.into_iter()
}

/// The paths of `status --porcelain=v1 -z`, each after its two letters of status and a space.
fn paths(read: &Read) -> Vec<String> {
    complete_fields(&read.bytes)
        .filter_map(|field| field.get(3..))
        .filter(|path| !path.is_empty())
        .map(text)
        .collect()
}

/// The piece of each file in a patch: from a line that starts with `diff --git ` to the next one. No line of content
/// starts so, as each starts with ` `, `+`, `-`, `\` or `@`.
fn pieces(patch: &[u8]) -> Vec<&[u8]> {
    const HEADER: &[u8] = b"diff --git ";

    let mut starts: Vec<usize> = (0..patch.len())
        .filter(|&at| at == 0 || patch[at - 1] == b'\n')
        .filter(|&at| patch[at..].starts_with(HEADER))
        .collect();

    starts.push(patch.len());
    starts.windows(2).map(|at| &patch[at[0]..at[1]]).collect()
}

/// A path or a patch as text: git gives bytes, and a name that is not UTF-8 is shown with replacement characters.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files of `listed`, with their pieces of `patch`.
    fn with_pieces(mut listed: Vec<Listed>, patch: &Read) -> Vec<ChangedFile> {
        take_pieces(&mut listed, patch);
        listed.into_iter().map(Listed::into_file).collect()
    }

    #[test]
    fn a_path_is_quoted_as_git_quotes_it() {
        assert_eq!(quoted(b"a/", b"3 space"), b"a/3 space");
        assert_eq!(
            quoted(b"a/", "\u{e9}t\u{e9}".as_bytes()),
            "a/\u{e9}t\u{e9}".as_bytes()
        );
        assert_eq!(quoted(b"b/", b"4\nline"), br#""b/4\nline""#);
        assert_eq!(quoted(b"a/", b"say \"hi\""), br#""a/say \"hi\"""#);
        assert_eq!(quoted(b"a/", b"back\\slash"), br#""a/back\\slash""#);
        assert_eq!(quoted(b"a/", b"\x01\x07\x7f"), br#""a/\001\a\177""#);
        assert_eq!(header(b"old", b"new"), b"diff --git a/old b/new");
    }

    #[test]
    fn a_piece_goes_to_the_entry_of_its_paths_only() {
        // The listing saw `old` removed and `new` added; a read that left out `big` paired them as a rename.
        let (mut listed, _) = listed_files(
            b":100644 000000 a b D\0old\0:000000 100644 a b A\0new\0:100644 100644 a b M\0z\x000\t20\told\x0021\t0\tnew\x001\t1\tz\0",
        );
        let patch = Read {
            bytes: b"diff --git a/old b/new\n+new\ndiff --git a/z b/z\n+z\n".to_vec(),
            cut: false,
        };

        assert!(take_pieces(&mut listed, &patch));

        let again = Read {
            bytes: b"diff --git a/old b/old\n-old\ndiff --git a/new b/new\n+new\ndiff --git a/z b/z\n-\n"
                .to_vec(),
            cut: false,
        };

        assert!(!take_pieces(&mut listed, &again));

        let patches: Vec<_> = listed
            .into_iter()
            .map(|entry| entry.into_file().patch)
            .collect();

        assert_eq!(
            patches,
            [
                Some("diff --git a/old b/old\n-old\n".to_owned()),
                Some("diff --git a/new b/new\n+new\n".to_owned()),
                Some("diff --git a/z b/z\n+z\n".to_owned()),
            ]
        );
    }

    #[test]
    fn the_last_entry_of_a_whole_read_is_missed() {
        let (mut listed, _) = listed_files(
            b":100644 100644 a b M\0x\0:100644 100644 a b M\0y\x001\t1\tx\x001\t1\ty\0",
        );
        let patch = Read {
            bytes: b"diff --git a/x b/x\n+x\ndiff --git a/w b/y\n+y\n".to_vec(),
            cut: false,
        };

        assert!(take_pieces(&mut listed, &patch));
    }

    #[test]
    fn a_piece_of_no_entry_before_the_cut_is_missed() {
        let (mut listed, _) = listed_files(
            b":100644 000000 a b D\0old\0:000000 100644 a b A\0new\0:000000 100644 a b A\0z\x000\t20\told\x0021\t0\tnew\x001\t0\tz\0",
        );
        let patch = Read {
            bytes: b"diff --git a/old b/new\n+new\ndiff --git a/z b/z\n+".to_vec(),
            cut: true,
        };

        assert!(take_pieces(&mut listed, &patch));
    }

    #[test]
    fn an_entry_past_the_cut_is_not_missed() {
        let (mut listed, _) = listed_files(
            b":100644 100644 a b M\0x\0:100644 100644 a b M\0y\x001\t1\tx\x001\t1\ty\0",
        );
        let patch = Read {
            bytes: b"diff --git a/x b/x\n+x\ndiff --git a/y b/y\n+".to_vec(),
            cut: true,
        };

        assert!(!take_pieces(&mut listed, &patch));
    }

    #[test]
    fn a_patch_is_split_at_each_header() {
        let patch = b"diff --git a/x b/x\n@@ -1 +1 @@\n-diff --git no\n+ diff --git no\ndiff --git a/y b/y\n+y\n";

        assert_eq!(
            pieces(patch),
            [
                b"diff --git a/x b/x\n@@ -1 +1 @@\n-diff --git no\n+ diff --git no\n".as_slice(),
                b"diff --git a/y b/y\n+y\n",
            ]
        );
    }

    #[test]
    fn an_empty_patch_has_no_piece() {
        assert!(pieces(b"").is_empty());
    }

    #[test]
    fn the_last_piece_of_a_cut_patch_is_folded() {
        let (listed, left_out) = listed_files(
            b":100644 100644 a b M\0x\0:100644 100644 a b M\0y\x001\t1\tx\x001\t1\ty\0",
        );
        let patch = Read {
            bytes: b"diff --git a/x b/x\n+x\ndiff --git a/y b/y\n+".to_vec(),
            cut: true,
        };
        let files = with_pieces(listed, &patch);
        let patches: Vec<_> = files.iter().map(|file| file.patch.as_deref()).collect();

        assert_eq!(patches, [Some("diff --git a/x b/x\n+x\n"), None]);
        assert_eq!(left_out, 0);
    }

    #[test]
    fn a_change_of_type_takes_two_pieces() {
        let (listed, _) = listed_files(
            b":100644 120000 a b T\0x\0:100644 100644 a b M\0y\x001\t1\tx\x001\t1\ty\0",
        );
        let patch = Read {
            bytes: b"diff --git a/x b/x\n-x\ndiff --git a/x b/x\n+x\ndiff --git a/y b/y\n+y\n"
                .to_vec(),
            cut: false,
        };
        let files = with_pieces(listed, &patch);
        let patches: Vec<_> = files.iter().map(|file| file.patch.as_deref()).collect();

        assert_eq!(
            patches,
            [
                Some("diff --git a/x b/x\n-x\ndiff --git a/x b/x\n+x\n"),
                Some("diff --git a/y b/y\n+y\n"),
            ]
        );
    }

    #[test]
    fn a_file_folded_by_its_lines_is_left_out_of_the_patch() {
        let (mut listed, _) = listed_files(
            b":100644 100644 a b R090\0old\0new\0:100644 100644 a b M\0y\x002001\t0\t\0old\0new\x001\t1\ty\0",
        );

        assert_eq!(without_patch(&mut listed), ["new", "old"]);

        let patch = Read {
            bytes: b"diff --git a/y b/y\n+y\n".to_vec(),
            cut: false,
        };
        let patches: Vec<_> = with_pieces(listed, &patch)
            .into_iter()
            .map(|file| file.patch)
            .collect();

        assert_eq!(patches, [None, Some("diff --git a/y b/y\n+y\n".to_owned())]);
    }

    #[test]
    fn a_cut_list_counts_the_files_with_no_counts() {
        let (listed, left_out) = listed_files(
            b":100644 100644 a b M\0x\0:000000 100644 a b A\0y\0:100644 100644 a b R100\0z\0w\x001\t0\tx\x001\t0",
        );

        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].file.path.as_str(), listed[0].file.added),
            ("x", 1)
        );
        assert_eq!(left_out, 2);
    }

    #[test]
    fn a_record_cut_in_its_paths_is_left_out() {
        let (listed, left_out) = listed_files(b":100644 100644 a b R100\0old\0ne");

        assert!(listed.is_empty());
        assert_eq!(left_out, 0);
    }
}
