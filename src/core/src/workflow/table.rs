//! The reading of a TOML file key by key, which goes on after a problem.

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::problems::Finder;

/// A table of the file. Each of its keys is taken once.
pub(super) struct Table<'a> {
    /// The keys that lead to it, joined by dots. Empty for the whole file.
    path: String,
    /// Where it is in the file.
    at: usize,
    entries: DeTable<'a>,
}

/// A value of the file, with what leads to it.
pub(super) struct Entry<'a> {
    /// Its key, or its place in a list.
    pub(super) name: String,
    /// The keys that lead to it, joined by dots.
    pub(super) path: String,
    /// Where it is in the file.
    pub(super) at: usize,
    value: DeValue<'a>,
}

impl<'a> Table<'a> {
    /// The whole file.
    pub(super) fn root(entries: DeTable<'a>) -> Self {
        let path = String::new();

        Self {
            path,
            at: 0,
            entries,
        }
    }

    /// Takes `key`, when it is there.
    pub(super) fn take(&mut self, key: &str) -> Option<Entry<'a>> {
        let (key, value) = self.entries.remove_entry(key)?;

        Some(entry(&self.path, key.span().start, key.get_ref(), value))
    }

    /// Takes `key`, which must be there.
    pub(super) fn required(&mut self, key: &str, finder: &mut Finder<'_>) -> Option<Entry<'a>> {
        let entry = self.take(key);

        if entry.is_none() {
            finder.add(self.at, format!("{} is missing", path_of(&self.path, key)));
        }

        entry
    }

    /// Takes the keys that are left.
    pub(super) fn into_entries(self) -> impl Iterator<Item = Entry<'a>> {
        let path = self.path;

        self.entries
            .into_iter()
            .map(move |(key, value)| entry(&path, key.span().start, key.get_ref(), value))
    }

    /// Refuses the keys that are left.
    pub(super) fn refuse_rest(self, finder: &mut Finder<'_>) {
        for entry in self.into_entries() {
            finder.add(entry.at, format!("{} is not a key of flow", entry.path));
        }
    }
}

impl<'a> Entry<'a> {
    /// Its value, which must be a string that is not blank.
    pub(super) fn string(self, finder: &mut Finder<'_>) -> Option<String> {
        match self.value {
            DeValue::String(text) if !text.trim().is_empty() => Some(text.into_owned()),
            _ => must(self.at, &self.path, "be a string that is not blank", finder),
        }
    }

    /// Its value, which must be a table.
    pub(super) fn table(self, finder: &mut Finder<'_>) -> Option<Table<'a>> {
        match self.value {
            DeValue::Table(entries) => Some(Table {
                path: self.path,
                at: self.at,
                entries,
            }),
            _ => must(self.at, &self.path, "be a table", finder),
        }
    }

    /// Its values, which must be a list.
    pub(super) fn list(self, finder: &mut Finder<'_>) -> Option<Vec<Entry<'a>>> {
        let DeValue::Array(values) = self.value else {
            return must(self.at, &self.path, "be a list", finder);
        };

        let entries = values.into_iter().enumerate().map(|(i, value)| Entry {
            name: i.to_string(),
            path: format!("{}[{i}]", self.path),
            at: value.span().start,
            value: value.into_inner(),
        });

        Some(entries.collect())
    }
}

/// The value of the file at `at`, under `key` in the table `parent`.
fn entry<'a>(parent: &str, at: usize, key: &str, value: Spanned<DeValue<'a>>) -> Entry<'a> {
    Entry {
        name: key.to_owned(),
        path: path_of(parent, key),
        at,
        value: value.into_inner(),
    }
}

/// `key` after `parent` and a dot, or alone for a key of the whole file.
fn path_of(parent: &str, key: &str) -> String {
    let is_bare = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let key = match key.is_empty() || !key.chars().all(is_bare) {
        true => format!("{key:?}"),
        false => key.to_owned(),
    };

    match parent.is_empty() {
        true => key,
        false => format!("{parent}.{key}"),
    }
}

/// Says what the value at `path` must be.
fn must<T>(at: usize, path: &str, be: &str, finder: &mut Finder<'_>) -> Option<T> {
    finder.add(at, format!("{path} must {be}"));
    None
}
