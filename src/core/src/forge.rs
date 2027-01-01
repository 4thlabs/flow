//! Where the work of a run is proposed, checked and merged: the trait [`Forge`], and [`Forges`], the ones that flow
//! knows.

mod github;

use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fmt;

use crate::source_control::UpToDate;
use github::GitHub;

/// Opens the pull request of a branch, and says where it is.
pub trait Forge: Clone + Send + Sync + 'static {
    /// Opens the pull request of `branch`, or gives `title` and `description` to the one that is open. Gives its link.
    ///
    /// # Errors
    ///
    /// A [`ForgeError::Refused`] when the forge, or the settings, do not let it. A [`ForgeError::NoAnswer`] when the forge
    /// did not answer: the pull request may be open, and the same call finds it then.
    fn publish(
        &self,
        branch: &UpToDate,
        title: &str,
        description: &str,
    ) -> impl Future<Output = Result<String, ForgeError>> + Send;

    /// Where the pull request at `link` is.
    ///
    /// # Errors
    ///
    /// A [`ForgeError::Refused`] when the forge, or the settings, do not let it. A [`ForgeError::NoAnswer`] when the forge
    /// did not answer.
    fn status(&self, link: &str) -> impl Future<Output = Result<PullStatus, ForgeError>> + Send;
}

/// Where a pull request is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullStatus {
    /// A check is not over, or the forge does not know yet whether the branch can be merged.
    Waiting,
    /// It can be merged, and no check has reported: one may still come, or the repository has none.
    NoCheck,
    /// It cannot be merged as it is, with why, for the agent: a conflict, or the checks that failed.
    Red(String),
    /// Every check is green, and nothing keeps it from its merge.
    Ready,
    /// It is merged.
    Merged,
    /// It was closed with no merge.
    Closed,
}

/// Why a forge did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForgeError {
    /// It was refused, with why, for the user: the same call fails again until they act.
    Refused(String),
    /// The forge did not answer: it may later.
    NoAnswer(String),
}

impl fmt::Display for ForgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(why) | Self::NoAnswer(why) => f.write_str(why),
        }
    }
}

impl Error for ForgeError {}

/// The forges that flow knows, each with its token. The host of a remote, or of a link, says which one it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Forges {
    /// The name of the environment variable that holds the token of each host, never the token.
    variables: BTreeMap<String, String>,
}

impl Forges {
    /// The forges whose token is in the environment variable that `variables` names, by host, such as `github.com`.
    pub fn new(variables: BTreeMap<String, String>) -> Self {
        let variables = variables
            .into_iter()
            .map(|(host, variable)| (host.to_ascii_lowercase(), variable))
            .collect();

        Self { variables }
    }

    /// The client of the forge at `host`. Its token is read each time.
    fn client(&self, host: &str) -> Result<GitHub, ForgeError> {
        if host != github::HOST {
            return Err(ForgeError::Refused(format!(
                "flow knows no forge at `{host}`: it knows `{}` alone",
                github::HOST
            )));
        }

        let Some(variable) = self.variables.get(host) else {
            return Err(ForgeError::Refused(format!(
                "flow has no token for `{host}`: its settings need `token_env = \"...\"` under `[forges.\"{host}\"]`, \
                 the name of the environment variable that holds it"
            )));
        };

        let token = env::var(variable).ok().filter(|token| !token.is_empty());
        let Some(token) = token else {
            return Err(ForgeError::Refused(format!(
                "the environment variable `{variable}` is not set, or is empty: flow needs the token of `{host}` in it, \
                 as `token_env` says under `[forges.\"{host}\"]`"
            )));
        };

        GitHub::new(github::API, variable, &token)
    }
}

impl Forge for Forges {
    async fn publish(
        &self,
        branch: &UpToDate,
        title: &str,
        description: &str,
    ) -> Result<String, ForgeError> {
        let (host, path) = address(&branch.remote)?;
        let client = self.client(&host)?;

        client.publish(path, branch, title, description).await
    }

    async fn status(&self, link: &str) -> Result<PullStatus, ForgeError> {
        let (host, path) = address(link)?;

        self.client(&host)?.status(path).await
    }
}

/// The host of `url`, in lower case, and the path after it, with no `.git`: of `https://github.com/o/r.git`,
/// `ssh://git@github.com/o/r.git` or `git@github.com:o/r.git`.
fn address(url: &str) -> Result<(String, &str), ForgeError> {
    let with_scheme = ["https://", "ssh://"]
        .iter()
        .find_map(|scheme| url.strip_prefix(scheme));
    let parts = match with_scheme {
        Some(rest) => rest.split_once('/'),
        None => url
            .split_once(':')
            .filter(|(authority, _)| authority.contains('@')),
    };

    // The URL is not in the message: it may hold a password.
    let (authority, path) = parts.ok_or_else(|| {
        ForgeError::Refused(
            "flow does not read the URL of the remote `origin`: it reads `https://<host>/<owner>/<repository>`, \
             `ssh://git@<host>/<owner>/<repository>` and `git@<host>:<owner>/<repository>`"
                .to_owned(),
        )
    })?;
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);

    Ok((
        host.to_ascii_lowercase(),
        path.strip_suffix(".git").unwrap_or(path),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(forges: &Forges, host: &str) -> String {
        match forges.client(host) {
            Err(ForgeError::Refused(why)) => why,
            other => panic!("{other:?}"),
        }
    }

    fn with_variable(variable: &str) -> Forges {
        Forges::new(BTreeMap::from([(
            "GitHub.com".to_owned(),
            variable.to_owned(),
        )]))
    }

    #[test]
    fn a_remote_has_a_host_and_a_path_in_each_of_its_forms() {
        for url in [
            "https://github.com/o/r.git",
            "https://github.com/o/r",
            "https://me@github.com/o/r.git",
            "https://me:secret@GitHub.com/o/r",
            "ssh://git@github.com/o/r.git",
            "git@github.com:o/r.git",
            "git@GITHUB.COM:o/r",
        ] {
            assert_eq!(address(url), Ok(("github.com".to_owned(), "o/r")), "{url}");
        }
    }

    #[test]
    fn a_remote_of_another_form_is_refused_without_its_password() {
        for url in ["/srv/r.git", "http://me:secret@github.com/o/r", "C:\\r", ""] {
            let Err(ForgeError::Refused(why)) = address(url) else {
                panic!("{url} is read");
            };

            assert!(!why.contains("secret"), "{why}");
        }
    }

    #[test]
    fn a_host_says_what_it_lacks() {
        let unknown = refusal(&with_variable("PATH"), "example.com");
        let no_entry = refusal(&Forges::default(), "github.com");
        let not_set = refusal(&with_variable("FLOW_TEST_NOT_SET"), "github.com");

        assert!(unknown.contains("`example.com`"), "{unknown}");
        assert!(
            no_entry.contains("[forges.\"github.com\"]") && no_entry.contains("token_env"),
            "{no_entry}"
        );
        assert!(
            not_set.contains("`FLOW_TEST_NOT_SET`") && not_set.contains("`github.com`"),
            "{not_set}"
        );
    }

    #[test]
    fn a_host_is_compared_with_no_case() {
        // A variable that is set wherever the tests run.
        let forges = with_variable("PATH");

        forges.client("github.com").expect("it has a token");
    }
}
