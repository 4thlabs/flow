//! The folders of the workflows that the tests of the workflows read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// The folder of each workflow, by name: those of `FLOW_WORKFLOWS`, else of `workflows/`, or only the one of
/// `FLOW_WORKFLOW`. A workflow is a folder with a `workflow.toml`.
pub fn folders() -> BTreeMap<String, PathBuf> {
    let all = match env::var_os("FLOW_WORKFLOWS") {
        Some(all) => PathBuf::from(all),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../workflows"),
    };
    let only = env::var("FLOW_WORKFLOW").ok();
    let entries = fs::read_dir(&all).unwrap_or_else(|error| panic!("{}: {error}", all.display()));
    let folders: BTreeMap<_, _> = entries
        .map(|entry| entry.expect("an entry").path())
        .filter(|folder| folder.join("workflow.toml").is_file())
        .map(|folder| {
            let name = folder.file_name().expect("a name").to_string_lossy();

            (name.into_owned(), folder)
        })
        .filter(|(name, _)| only.as_ref().is_none_or(|only| only == name))
        .collect();

    assert!(
        !folders.is_empty(),
        "no workflow {only:?} in {}",
        all.display()
    );
    folders
}
