//! What flow asks git.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::time::timeout;

/// The longest that a call of git runs. One that fetches may be long.
const TIMEOUT: Duration = Duration::from_secs(120);

/// The most that flow reads of what git prints for a hash, a branch or a fetch: they print a line, and git is stopped
/// past it.
const SMALL: usize = 64 * 1024;

/// The most that flow reads of what git says on its error: enough for any message, and git cannot fill the memory with
/// it.
const ERRORS: usize = 64 * 1024;

/// Why git did not do what it was asked, or does not tell the state of a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitError(pub(crate) String);

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for GitError {}

/// What makes git answer for another repository than the one of the folder, as in a hook, or read a pathspec otherwise
/// than with its magic: [`EXCLUDE`] would then name no file.
const CALLER: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_LITERAL_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
];

/// What comes before a path, in a pathspec that leaves out that path, as it is, and every path under it when it is a
/// folder. The path is from the top of the repository, as git lists it, also when the worktree is a folder below it.
pub(crate) const EXCLUDE: &str = ":(top,exclude,literal)";

/// The refs that say the main branch of a repository, the first one first: `origin/HEAD` is the branch that the remote
/// says, and a clone without it still has `origin/main`.
const MAINS: [&str; 2] = ["refs/remotes/origin/HEAD", "refs/remotes/origin/main"];

/// What git printed, up to the bytes that its caller reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Read {
    /// What it printed, whole when it is not `cut`.
    pub(crate) bytes: Vec<u8>,
    /// Whether it printed more than its caller reads: git was then stopped.
    pub(crate) cut: bool,
}

/// The full hash of the `HEAD` of `worktree`.
pub(crate) async fn head(worktree: &Path) -> Result<String, GitError> {
    git(worktree, &["rev-parse", "HEAD"]).await
}

/// Gets the last state of the branches of `origin` in the repository at `path`.
pub(crate) async fn fetch(path: &Path) -> Result<(), GitError> {
    git(path, &["fetch", "--quiet", "origin"]).await.map(drop)
}

/// The branch of `worktree`.
pub(crate) async fn branch(worktree: &Path) -> Result<String, GitError> {
    let branch = git(worktree, &["branch", "--show-current"]).await?;

    match branch.is_empty() {
        true => Err(GitError(format!("{} is on no branch", worktree.display()))),
        false => Ok(branch),
    }
}

/// The first ref of [`MAINS`] that the repository of `worktree` has, `None` when it has neither. It does not fetch: a read
/// never waits for the network.
pub(crate) async fn main(worktree: &Path) -> Result<Option<&'static str>, GitError> {
    for main in MAINS {
        let args = ["rev-parse", "--verify", "--quiet", main];
        let ran = run(worktree, &args, SMALL).await?;

        match ran.status.code() {
            Some(0) if !ran.read.cut => return Ok(Some(main)),
            // What `--quiet` gives for a ref that is not there, and nothing else, whatever git says on its errors: a
            // ref that names a ref that is gone, as when the remote renamed its default branch, comes with a warning.
            Some(1) if ran.read.bytes.is_empty() => {}
            _ => return Err(failed(worktree, &args, &ran.why)),
        }
    }

    Ok(None)
}

/// The full hash of the last commit that `head` and `main`, a ref of [`MAINS`], share.
pub(crate) async fn merge_base(
    worktree: &Path,
    head: &str,
    main: &str,
) -> Result<String, GitError> {
    git(worktree, &["merge-base", head, main]).await
}

/// What each file changes from the commit `base` to the commit `head`: `--raw` then `--numstat`, each entry ended by a
/// NUL, up to `limit` bytes. Its paths are from the top of the repository, as those of [`uncommitted`], whatever the
/// settings say. It lists each submodule too, by the option: a `submodule.<name>.ignore`, which a repository can commit
/// in its `.gitmodules`, would beat a `-c diff.ignoreSubmodules`.
pub(crate) async fn diff_files(
    worktree: &Path,
    base: &str,
    head: &str,
    limit: usize,
) -> Result<Read, GitError> {
    let args = [
        "diff",
        "--raw",
        "--numstat",
        "-z",
        "-M",
        "--no-relative",
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=none",
        base,
        head,
    ];

    read(worktree, &args, limit).await
}

/// The patch from the commit `base` to the commit `head`, with a line `diff --git ` at the start of each file, in the
/// order of [`diff_files`], without the paths of `without`, up to `limit` bytes. Each setting that would change its form
/// is set back: no program of the user, no colour, the usual prefixes, a submodule as a file of its own, with its
/// header, never ignored, as in [`diff_files`], and the bytes of a path that are not ASCII as they are, so that a
/// header names its paths as the listing does.
pub(crate) async fn diff_patch(
    worktree: &Path,
    base: &str,
    head: &str,
    without: &[String],
    limit: usize,
) -> Result<Read, GitError> {
    let without: Vec<String> = without
        .iter()
        .map(|path| format!("{EXCLUDE}{path}"))
        .collect();
    let mut args = vec![
        "-c",
        "core.quotePath=false",
        "diff",
        "-M",
        "--no-relative",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--submodule=short",
        "--ignore-submodules=none",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        base,
        head,
        "--",
    ];

    args.extend(without.iter().map(String::as_str));
    read(worktree, &args, limit).await
}

/// The paths that `worktree` changes and holds in no commit, tracked or not, each after its two letters of status and a
/// space, and ended by a NUL, up to `limit` bytes. A changed submodule is one, never ignored, as in [`diff_files`].
pub(crate) async fn uncommitted(worktree: &Path, limit: usize) -> Result<Read, GitError> {
    let args = [
        "status",
        "--porcelain=v1",
        "-z",
        "--untracked-files=normal",
        "--no-renames",
        "--ignore-submodules=none",
    ];

    read(worktree, &args, limit).await
}

/// What git prints, when it succeeds, as a line.
async fn git(worktree: &Path, args: &[&str]) -> Result<String, GitError> {
    let read = read(worktree, args, SMALL).await?;

    if read.cut {
        return Err(failed(
            worktree,
            args,
            &format!("it printed more than {SMALL} bytes"),
        ));
    }

    Ok(String::from_utf8_lossy(&read.bytes).trim().to_owned())
}

/// What git prints, up to `limit` bytes, when it succeeds or is cut. A failure tells what git said on its errors.
async fn read(worktree: &Path, args: &[&str], limit: usize) -> Result<Read, GitError> {
    let ran = run(worktree, args, limit).await?;

    if !ran.read.cut && !ran.status.success() {
        return Err(failed(worktree, args, &ran.why));
    }

    Ok(ran.read)
}

/// What a call of git gave.
#[derive(Debug)]
pub(crate) struct Ran {
    /// What it printed, up to the bytes that its caller reads.
    pub(crate) read: Read,
    /// How it ended.
    pub(crate) status: ExitStatus,
    /// Why it failed, when it did: what it said on its errors, or how it ended when it said nothing.
    pub(crate) why: String,
}

/// What git gives, whether it succeeds or not: what it prints, up to `limit` bytes, how it ended, and what it said on
/// its errors. Past `limit`, it is stopped. It fails only when git cannot run, or does not end in time.
pub(crate) async fn run(worktree: &Path, args: &[&str], limit: usize) -> Result<Ran, GitError> {
    let mut git = Command::new("git");

    // No call takes a lock that git may skip, such as the one of the index that `status` takes to refresh it: an agent
    // that commits in the same worktree would find it taken.
    git.arg("--no-optional-locks")
        .arg("-C")
        .arg(worktree)
        .args(args)
        // Nobody is there to give a password: git fails at once, rather than wait for one.
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    for name in CALLER {
        git.env_remove(name);
    }

    let mut child = git
        .spawn()
        .map_err(|error| failed(worktree, args, &error.to_string()))?;
    let stdout = child.stdout.take().expect("its output is piped");
    let stderr = child.stderr.take().expect("its errors are piped");
    let ran = async {
        let out = async {
            let out = up_to(stdout, limit).await?;

            if out.cut {
                child.start_kill()?;
            }

            Ok(out)
        };
        let (out, err) = tokio::try_join!(out, first(stderr, ERRORS))?;

        Ok::<_, io::Error>((out, err, child.wait().await?))
    };
    let (out, err, status) = timeout(TIMEOUT, ran)
        .await
        .map_err(|_| failed(worktree, args, &format!("it did not end in {TIMEOUT:?}")))?
        .map_err(|error| failed(worktree, args, &error.to_string()))?;

    let said = String::from_utf8_lossy(&err).trim().to_owned();
    let why = match said.is_empty() {
        true => format!("it ended with {status}"),
        false => said,
    };

    Ok(Ran {
        read: out,
        status,
        why,
    })
}

/// What `pipe` gives, up to `limit` bytes. Past it, the pipe is closed, so the program that writes to it stops.
async fn up_to(pipe: impl AsyncRead + Unpin, limit: usize) -> io::Result<Read> {
    let mut bytes = Vec::new();

    pipe.take(limit as u64 + 1).read_to_end(&mut bytes).await?;

    let cut = bytes.len() > limit;

    bytes.truncate(limit);
    Ok(Read { bytes, cut })
}

/// The first `limit` bytes that `pipe` gives. The rest is read to its end too: a program whose pipe was closed would
/// die of it before it ends.
async fn first(mut pipe: impl AsyncRead + Unpin, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();

    (&mut pipe)
        .take(limit as u64)
        .read_to_end(&mut bytes)
        .await?;
    tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await?;
    Ok(bytes)
}

/// The error of a call of git in `worktree`, with what was asked of it.
pub(crate) fn failed(worktree: &Path, args: &[&str], why: &str) -> GitError {
    let args = args.join(" ");

    GitError(format!("git {args} in {}: {why}", worktree.display()))
}
