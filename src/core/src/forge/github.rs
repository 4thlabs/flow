//! The client of GitHub, with the routes of its REST API that flow uses.

use std::fmt;
use std::time::Duration;

use quoll::{Bytes, Created, ErrorKind, client};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ForgeError, PullStatus};
use crate::source_control::UpToDate;
use crate::tail::tail;

/// The host of its remotes and of its links.
pub(super) const HOST: &str = "github.com";

/// Where its API is.
pub(super) const API: &str = "https://api.github.com";

/// The version of the API that the contract follows.
const VERSION: &str = "2022-11-28";

/// The longest that a call takes.
const TIMEOUT: Duration = Duration::from_secs(20);

/// The most that GitHub gives in a page.
const PAGE: u8 = 100;

/// The most red jobs whose log is given: the others have their link.
const LOGS: usize = 5;

/// The app whose check runs are jobs, with a log.
const ACTIONS: &str = "github-actions";

/// What begins the line of a log that says why a step failed.
const ERROR: &str = "##[error]";

/// A pull request. The list of them says neither `merged` nor `mergeable`.
#[derive(Debug, Deserialize)]
struct Pull {
    number: u64,
    html_url: String,
    state: String,
    #[serde(default)]
    merged: bool,
    /// `None` until GitHub has worked it out.
    mergeable: Option<bool>,
    head: Tip,
    base: Tip,
}

/// One end of a pull request.
#[derive(Debug, Deserialize)]
struct Tip {
    #[serde(rename = "ref")]
    branch: String,
    sha: String,
}

/// A pull request to open.
#[derive(Debug, Serialize)]
struct NewPull {
    title: String,
    body: String,
    head: String,
    base: String,
}

/// What a pull request says.
#[derive(Debug, Serialize)]
struct Words {
    title: String,
    body: String,
}

/// A page of the check runs of a commit.
#[derive(Debug, Deserialize)]
struct CheckRuns {
    total_count: usize,
    check_runs: Vec<CheckRun>,
}

/// A check run: the one of a job of GitHub Actions has its id.
#[derive(Debug, Deserialize)]
struct CheckRun {
    id: u64,
    name: String,
    status: String,
    conclusion: Option<String>,
    html_url: Option<String>,
    app: Option<App>,
}

#[derive(Debug, Deserialize)]
struct App {
    slug: Option<String>,
}

impl CheckRun {
    fn is_over(&self) -> bool {
        self.status == "completed"
    }

    fn is_red(&self) -> bool {
        !matches!(
            self.conclusion.as_deref(),
            Some("success" | "neutral" | "skipped")
        )
    }

    fn has_log(&self) -> bool {
        self.app.as_ref().and_then(|app| app.slug.as_deref()) == Some(ACTIONS)
    }
}

/// A page of the statuses of a commit, the last one of each context.
#[derive(Debug, Deserialize)]
struct CombinedStatus {
    total_count: usize,
    statuses: Vec<CommitStatus>,
}

/// What another service than a check says of a commit.
#[derive(Debug, Deserialize)]
struct CommitStatus {
    context: String,
    state: String,
    target_url: Option<String>,
}

impl CommitStatus {
    fn is_red(&self) -> bool {
        matches!(self.state.as_str(), "failure" | "error")
    }
}

/// What GitHub answers on an error.
#[derive(Debug, Deserialize)]
struct GitHubError {
    message: String,
    /// What is wrong, one by one: the message alone may be `Validation Failed`.
    #[serde(default)]
    errors: Value,
}

impl fmt::Display for GitHubError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;

        for error in self.errors.as_array().into_iter().flatten() {
            if let Some(message) = error["message"].as_str() {
                write!(f, ": {message}")?;
            }
        }

        Ok(())
    }
}

quoll::api! {
    /// The routes of GitHub's REST API that flow uses.
    #[server(none)]
    #[header("Accept" = "application/vnd.github+json")]
    #[header("X-GitHub-Api-Version" = VERSION)]
    #[error(GitHubError)]
    api Rest = "";

    #[auth(Bearer)]
    group Pulls {
        GET "/repos/{owner}/{repo}/pulls?head={head}&state={state}"
            => list(owner: &str, repo: &str, head: &str, state: &str) -> Vec<Pull>;
        POST "/repos/{owner}/{repo}/pulls" => open(owner: &str, repo: &str, pull: NewPull) -> Created<Pull>;
        PATCH "/repos/{owner}/{repo}/pulls/{number}"
            => update(owner: &str, repo: &str, number: u64, words: Words) -> Pull;
        GET "/repos/{owner}/{repo}/pulls/{number}" => get(owner: &str, repo: &str, number: u64) -> Pull;
    }

    #[auth(Bearer)]
    group Checks {
        GET "/repos/{owner}/{repo}/commits/{sha}/check-runs?per_page={per_page}&page={page}"
            => runs(owner: &str, repo: &str, sha: &str, per_page: u8, page: u32) -> CheckRuns;
        GET "/repos/{owner}/{repo}/commits/{sha}/status?per_page={per_page}&page={page}"
            => status(owner: &str, repo: &str, sha: &str, per_page: u8, page: u32) -> CombinedStatus;
        /// It redirects to another host, which the token must not reach.
        GET "/repos/{owner}/{repo}/actions/jobs/{id}/logs" => log(owner: &str, repo: &str, id: u64) -> Bytes;
    }
}

/// GitHub, with a token.
#[derive(Debug)]
pub(super) struct GitHub {
    /// Its `Debug` shows its URL alone.
    api: RestClient,
    /// The name of the environment variable of the token, for the error of one that is refused.
    variable: String,
}

impl GitHub {
    /// The client of the API at `url`, with `token`, which the environment variable `variable` holds.
    pub(super) fn new(url: &str, variable: &str, token: &str) -> Result<Self, ForgeError> {
        let api = client::builder()
            .with(client::user_agent("flow"))
            .with(client::retry(2))
            .with(client::timeout(TIMEOUT))
            .with(client::bearer(token))
            .build::<Rest>(url)
            .map_err(|error| {
                ForgeError::Refused(format!("flow has no client of {HOST}: {error}"))
            })?;

        Ok(Self {
            api,
            variable: variable.to_owned(),
        })
    }

    /// Opens the pull request of `branch` in the repository at `path`, `<owner>/<repository>`, or updates the open one.
    pub(super) async fn publish(
        &self,
        path: &str,
        branch: &UpToDate,
        title: &str,
        description: &str,
    ) -> Result<String, ForgeError> {
        let &[owner, repo] = parts(path).as_slice() else {
            return Err(unread(path, "repository"));
        };
        let pulls = self.api.pulls();
        let head = format!("{owner}:{}", branch.branch);
        let (title, body) = (title.to_owned(), description.to_owned());
        let open = pulls
            .list(owner, repo, &head, "open")
            .await
            .map_err(|error| self.failure(&error))?;

        let pull = match open.first() {
            Some(pull) => {
                let words = Words { title, body };

                pulls.update(owner, repo, pull.number, words).await
            }
            None => {
                let pull = NewPull {
                    title,
                    body,
                    head: branch.branch.clone(),
                    base: branch.base.clone(),
                };

                pulls.open(owner, repo, pull).await
            }
        };

        pull.map(|pull| pull.html_url)
            .map_err(|error| self.failure(&error))
    }

    /// Where the pull request at `path`, `<owner>/<repository>/pull/<number>`, is.
    pub(super) async fn status(&self, path: &str) -> Result<PullStatus, ForgeError> {
        let &[owner, repo, "pull", number] = parts(path).as_slice() else {
            return Err(unread(path, "pull request"));
        };
        let number = number.parse().map_err(|_| unread(path, "pull request"))?;
        let pull = self
            .api
            .pulls()
            .get(owner, repo, number)
            .await
            .map_err(|error| self.failure(&error))?;

        if pull.merged {
            return Ok(PullStatus::Merged);
        }

        if pull.state == "closed" {
            return Ok(PullStatus::Closed);
        }

        if pull.mergeable == Some(false) {
            return Ok(PullStatus::Red(format!(
                "`{}` conflicts with `{}`: {}",
                pull.head.branch, pull.base.branch, pull.html_url
            )));
        }

        let runs = self.check_runs(owner, repo, &pull.head.sha).await?;
        let statuses = self.statuses(owner, repo, &pull.head.sha).await?;
        let is_over = runs.iter().all(CheckRun::is_over)
            && statuses.iter().all(|status| status.state != "pending");

        if !is_over {
            return Ok(PullStatus::Waiting);
        }

        if runs.iter().any(CheckRun::is_red) || statuses.iter().any(CommitStatus::is_red) {
            return Ok(PullStatus::Red(
                self.red(owner, repo, &runs, &statuses).await,
            ));
        }

        Ok(match pull.mergeable {
            None => PullStatus::Waiting,
            Some(_) if runs.is_empty() && statuses.is_empty() => PullStatus::NoCheck,
            Some(_) => PullStatus::Ready,
        })
    }

    /// Every check run of the commit `sha`, page by page.
    async fn check_runs(
        &self,
        owner: &str,
        repo: &str,
        sha: &str,
    ) -> Result<Vec<CheckRun>, ForgeError> {
        let checks = self.api.checks();
        let mut runs = Vec::new();

        for page in 1.. {
            let CheckRuns {
                total_count,
                check_runs,
            } = checks
                .runs(owner, repo, sha, PAGE, page)
                .await
                .map_err(|error| self.failure(&error))?;
            let is_empty = check_runs.is_empty();

            runs.extend(check_runs);

            if is_empty || runs.len() >= total_count {
                break;
            }
        }

        Ok(runs)
    }

    /// Every status of the commit `sha`, page by page.
    async fn statuses(
        &self,
        owner: &str,
        repo: &str,
        sha: &str,
    ) -> Result<Vec<CommitStatus>, ForgeError> {
        let checks = self.api.checks();
        let mut all = Vec::new();

        for page in 1.. {
            let CombinedStatus {
                total_count,
                statuses,
            } = checks
                .status(owner, repo, sha, PAGE, page)
                .await
                .map_err(|error| self.failure(&error))?;
            let is_empty = statuses.is_empty();

            all.extend(statuses);

            if is_empty || all.len() >= total_count {
                break;
            }
        }

        Ok(all)
    }

    /// The red ones of `runs` and `statuses`, each with its link, and the end of the log of the first jobs.
    async fn red(
        &self,
        owner: &str,
        repo: &str,
        runs: &[CheckRun],
        statuses: &[CommitStatus],
    ) -> String {
        let mut text = "These checks are red:\n".to_owned();
        let mut logs = 0;

        for run in runs.iter().filter(|run| run.is_red()) {
            text.push_str(&line(&run.name, run.html_url.as_deref()));

            if !run.has_log() || logs == LOGS {
                continue;
            }

            logs += 1;

            // One that cannot be read is left out: the link is there.
            if let Ok(log) = self.api.checks().log(owner, repo, run.id).await {
                let log = log.into_vec();
                let log = String::from_utf8_lossy(&log);

                text.push_str(&format!("\n~~~\n{}\n~~~\n\n", end_of_log(&log)));
            }
        }

        for status in statuses.iter().filter(|status| status.is_red()) {
            text.push_str(&line(&status.context, status.target_url.as_deref()));
        }

        text.trim_end().to_owned()
    }

    /// What a call that failed means for flow.
    fn failure(&self, error: &quoll::Error<GitHubError>) -> ForgeError {
        let said = error.detail().map(ToString::to_string).unwrap_or_default();

        let ErrorKind::Status(status) = error.kind() else {
            let why = format!("{HOST} gave no answer that flow can read: {error}");

            return match error.kind() {
                ErrorKind::Connect | ErrorKind::Timeout | ErrorKind::Closed | ErrorKind::Body => {
                    ForgeError::NoAnswer(why)
                }
                _ => ForgeError::Refused(why),
            };
        };

        let why = match said.is_empty() {
            true => format!("{HOST} answered {status}"),
            false => format!("{HOST} answered {}: {said}", status.as_u16()),
        };
        let is_limited = said.to_lowercase().contains("rate limit");

        match status.as_u16() {
            401 => ForgeError::Refused(format!(
                "{why}: it refuses the token of the environment variable `{}`",
                self.variable
            )),
            403 if is_limited => ForgeError::NoAnswer(why),
            429 | 500.. => ForgeError::NoAnswer(why),
            _ => ForgeError::Refused(why),
        }
    }
}

/// The parts of a path, none for one with an empty part.
fn parts(path: &str) -> Vec<&str> {
    let parts: Vec<_> = path.split('/').collect();

    match parts.contains(&"") {
        true => Vec::new(),
        false => parts,
    }
}

fn unread(path: &str, what: &str) -> ForgeError {
    ForgeError::Refused(format!("`{path}` is no {what} of {HOST}"))
}

/// The line of a red check.
fn line(name: &str, link: Option<&str>) -> String {
    match link {
        Some(link) => format!("- {name}: {link}\n"),
        None => format!("- {name}\n"),
    }
}

/// The end of `log`, up to its last error: the steps that clean up after it say nothing of why the job failed, and are
/// longer than what is kept.
fn end_of_log(log: &str) -> &str {
    let end = log.rfind(ERROR).map_or(log.len(), |start| {
        log[start..]
            .find('\n')
            .map_or(log.len(), |line| start + line)
    });

    tail(log[..end].trim_end())
}

#[cfg(test)]
mod tests {
    use std::future::pending;
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::body::Bytes as Body;
    use axum::http::header::{AUTHORIZATION, LOCATION, USER_AGENT};
    use axum::http::{HeaderMap, Method, StatusCode, Uri};
    use axum::response::{IntoResponse, Response};
    use serde_json::json;
    use tokio::net::TcpListener;

    use super::*;

    const TOKEN: &str = "ghp_secret";

    /// A call that a made-up server got.
    #[derive(Debug, Clone)]
    struct Call {
        /// Such as `GET /repos/o/r/pulls?state=open`.
        what: String,
        token: Option<String>,
        agent: Option<String>,
        body: String,
    }

    /// A server that answers in the shape of GitHub.
    struct Server {
        url: String,
        calls: Arc<Mutex<Vec<Call>>>,
    }

    /// What is asked, with its query or not, the status, and the body: JSON, a text as it is, or where a 302 leads.
    type Answer = (String, u16, Value);

    impl Server {
        async fn new(answers: Vec<Answer>) -> Self {
            let calls = Arc::new(Mutex::new(Vec::new()));
            let kept = Arc::clone(&calls);
            let answer =
                async move |method: Method, uri: Uri, headers: HeaderMap, body: Body| -> Response {
                    let header = |name| {
                        let value = headers.get(name)?;

                        value.to_str().ok().map(str::to_owned)
                    };
                    let call = Call {
                        what: format!("{method} {uri}"),
                        token: header(AUTHORIZATION),
                        agent: header(USER_AGENT),
                        body: String::from_utf8_lossy(&body).into_owned(),
                    };
                    let bare = format!("{method} {}", uri.path());
                    let found = answers
                        .iter()
                        .find(|(what, ..)| *what == call.what || *what == bare);

                    kept.lock().expect("no test panics with it").push(call);

                    let Some((_, status, body)) = found else {
                        let body = axum::Json(json!({ "message": "Not Found" }));

                        return (StatusCode::NOT_FOUND, body).into_response();
                    };
                    let status = StatusCode::from_u16(*status).expect("a status");

                    match body {
                        Value::String(to) if status == StatusCode::FOUND => {
                            (status, [(LOCATION, to.clone())]).into_response()
                        }
                        Value::String(text) => (status, text.clone()).into_response(),
                        body => (status, axum::Json(body.clone())).into_response(),
                    }
                };

            let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
            let url = format!("http://{}", listener.local_addr().expect("an address"));

            tokio::spawn(async move {
                axum::serve(listener, Router::new().fallback(answer))
                    .await
                    .expect("it serves until the test ends");
            });

            Self { url, calls }
        }

        fn client(&self) -> GitHub {
            GitHub::new(&self.url, "GITHUB_TOKEN", TOKEN).expect("a client")
        }

        fn calls(&self) -> Vec<Call> {
            self.calls.lock().expect("no test panics with it").clone()
        }

        fn asked(&self) -> Vec<String> {
            self.calls().into_iter().map(|call| call.what).collect()
        }

        async fn status(&self) -> Result<PullStatus, ForgeError> {
            self.client().status("o/r/pull/7").await
        }
    }

    fn branch() -> UpToDate {
        UpToDate {
            remote: "git@github.com:o/r.git".to_owned(),
            branch: "work/one".to_owned(),
            base: "main".to_owned(),
            pushed: true,
        }
    }

    fn pull(state: &str, merged: bool, mergeable: Option<bool>) -> Value {
        json!({
            "number": 7,
            "html_url": "https://github.com/o/r/pull/7",
            "state": state,
            "merged": merged,
            "mergeable": mergeable,
            "head": { "ref": "work/one", "sha": "abc" },
            "base": { "ref": "main", "sha": "def" },
        })
    }

    fn run(id: u64, status: &str, conclusion: Option<&str>, app: &str) -> Value {
        json!({
            "id": id,
            "name": format!("job {id}"),
            "status": status,
            "conclusion": conclusion,
            "html_url": format!("https://github.com/o/r/job/{id}"),
            "app": { "slug": app },
        })
    }

    fn commit_status(state: &str) -> Value {
        json!({ "context": "deploy", "state": state, "target_url": "https://example.com/deploy" })
    }

    /// An open pull request, with its checks.
    fn answers(pull: Value, runs: &[Value], statuses: &[Value]) -> Vec<Answer> {
        let runs = json!({ "total_count": runs.len(), "check_runs": runs });

        vec![
            ("GET /repos/o/r/pulls/7".to_owned(), 200, pull),
            (
                "GET /repos/o/r/commits/abc/check-runs".to_owned(),
                200,
                runs,
            ),
            (
                "GET /repos/o/r/commits/abc/status".to_owned(),
                200,
                json!({ "state": "pending", "total_count": statuses.len(), "statuses": statuses }),
            ),
        ]
    }

    fn red(status: Result<PullStatus, ForgeError>) -> String {
        match status {
            Ok(PullStatus::Red(why)) => why,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_branch_with_no_pull_request_gets_one() {
        let server = Server::new(vec![
            ("GET /repos/o/r/pulls".to_owned(), 200, json!([])),
            (
                "POST /repos/o/r/pulls".to_owned(),
                201,
                pull("open", false, None),
            ),
        ])
        .await;
        let link = server
            .client()
            .publish("o/r", &branch(), "A title", "Its words.")
            .await;
        let calls = server.calls();

        assert_eq!(link.as_deref(), Ok("https://github.com/o/r/pull/7"));
        assert_eq!(
            server.asked(),
            [
                "GET /repos/o/r/pulls?head=o%3Awork%2Fone&state=open",
                "POST /repos/o/r/pulls"
            ]
        );
        assert_eq!(
            serde_json::from_str::<Value>(&calls[1].body).expect("JSON"),
            json!({ "title": "A title", "body": "Its words.", "head": "work/one", "base": "main" })
        );

        for call in calls {
            assert_eq!(call.token, Some(format!("Bearer {TOKEN}")));
            assert_eq!(call.agent.as_deref(), Some("flow"));
        }
    }

    #[tokio::test]
    async fn the_open_pull_request_of_a_branch_is_updated() {
        let open = pull("open", false, None);
        let server = Server::new(vec![
            ("GET /repos/o/r/pulls".to_owned(), 200, json!([open])),
            ("PATCH /repos/o/r/pulls/7".to_owned(), 200, open),
        ])
        .await;
        let link = server
            .client()
            .publish("o/r", &branch(), "A title", "Its words.")
            .await;

        assert_eq!(link.as_deref(), Ok("https://github.com/o/r/pull/7"));
        assert_eq!(server.asked()[1..], ["PATCH /repos/o/r/pulls/7"]);
        assert_eq!(
            serde_json::from_str::<Value>(&server.calls()[1].body).expect("JSON"),
            json!({ "title": "A title", "body": "Its words." })
        );
    }

    #[tokio::test]
    async fn a_pull_request_is_where_github_says() {
        let open = |mergeable| pull("open", false, mergeable);
        let job = |status, conclusion| run(1, status, conclusion, ACTIONS);
        let green = job("completed", Some("success"));
        let cases = [
            (
                pull("closed", true, None),
                vec![],
                vec![],
                PullStatus::Merged,
            ),
            (
                pull("closed", false, None),
                vec![],
                vec![],
                PullStatus::Closed,
            ),
            (open(Some(true)), vec![], vec![], PullStatus::NoCheck),
            (
                open(Some(true)),
                vec![job("in_progress", None)],
                vec![],
                PullStatus::Waiting,
            ),
            (
                open(Some(true)),
                vec![green.clone()],
                vec![commit_status("pending")],
                PullStatus::Waiting,
            ),
            // A red one is told once all are over, with the others.
            (
                open(Some(true)),
                vec![
                    job("completed", Some("failure")),
                    run(2, "queued", None, ACTIONS),
                ],
                vec![],
                PullStatus::Waiting,
            ),
            // GitHub has not worked out yet whether it can be merged.
            (open(None), vec![green.clone()], vec![], PullStatus::Waiting),
            (open(None), vec![], vec![], PullStatus::Waiting),
            (
                open(Some(true)),
                vec![
                    green,
                    run(2, "completed", Some("skipped"), ACTIONS),
                    run(3, "completed", Some("neutral"), "other"),
                ],
                vec![commit_status("success")],
                PullStatus::Ready,
            ),
        ];

        for (pull, runs, statuses, status) in cases {
            let server = Server::new(answers(pull, &runs, &statuses)).await;

            assert_eq!(server.status().await, Ok(status), "{runs:?} {statuses:?}");
        }
    }

    #[tokio::test]
    async fn a_conflict_is_red_at_once() {
        let running = run(1, "in_progress", None, ACTIONS);
        let server = Server::new(answers(pull("open", false, Some(false)), &[running], &[])).await;
        let why = red(server.status().await);

        assert!(
            why.contains("`work/one` conflicts with `main`") && why.contains("/pull/7"),
            "{why}"
        );
        assert_eq!(server.asked(), ["GET /repos/o/r/pulls/7"]);
    }

    #[tokio::test]
    async fn the_red_checks_are_all_named_and_the_first_jobs_have_their_log() {
        let mut runs: Vec<_> = (1..=6)
            .map(|id| run(id, "completed", Some("failure"), ACTIONS))
            .collect();

        runs.push(run(7, "completed", Some("timed_out"), "other"));
        runs.push(run(8, "completed", Some("success"), ACTIONS));

        // Where the logs are, on another origin than the API.
        let store = Server::new(vec![(
            "GET /log".to_owned(),
            200,
            json!("it builds\n##[error]Process completed with exit code 101.\nPost job cleanup.\n"),
        )])
        .await;
        let statuses = [commit_status("failure")];
        let mut answers = answers(pull("open", false, Some(true)), &runs, &statuses);

        // The log of job 2 cannot be read.
        for id in [1, 3, 4, 5, 6, 8] {
            let to = json!(format!("{}/log", store.url));

            answers.push((format!("GET /repos/o/r/actions/jobs/{id}/logs"), 302, to));
        }

        let server = Server::new(answers).await;
        let why = red(server.status().await);

        for id in 1..=7 {
            let line = format!("- job {id}: https://github.com/o/r/job/{id}\n");

            assert!(why.contains(&line), "{why}");
        }

        assert!(!why.contains("job 8"), "{why}");
        assert!(
            why.ends_with("- deploy: https://example.com/deploy"),
            "{why}"
        );
        assert!(!why.contains("Post job cleanup"), "{why}");
        // Jobs 1, 3, 4 and 5: 2 has none, and 6 comes after the fifth.
        assert_eq!(why.matches("exit code 101").count(), 4, "{why}");
        assert!(
            !server.asked().iter().any(|what| what.contains("jobs/6/")),
            "{:?}",
            server.asked()
        );

        // The token stays with GitHub.
        let calls = store.calls();

        assert_eq!(calls.len(), 4);
        assert!(calls.iter().all(|call| call.token.is_none()), "{calls:?}");
    }

    #[tokio::test]
    async fn the_check_runs_are_read_on_every_page() {
        let green: Vec<_> = (1..=100)
            .map(|id| run(id, "completed", Some("success"), ACTIONS))
            .collect();
        let last = run(101, "completed", Some("failure"), "other");
        let page = |runs: &[Value]| json!({ "total_count": 101, "check_runs": runs });
        let path = "GET /repos/o/r/commits/abc/check-runs?per_page=100&page=";
        let mut answers = answers(pull("open", false, Some(true)), &[], &[]);

        answers.insert(0, (format!("{path}1"), 200, page(&green)));
        answers.insert(1, (format!("{path}2"), 200, page(&[last])));

        let server = Server::new(answers).await;
        let why = red(server.status().await);

        assert!(why.contains("- job 101:"), "{why}");
    }

    #[tokio::test]
    async fn the_statuses_are_read_on_every_page() {
        let green = vec![commit_status("success"); 100];
        let page = |statuses: &[Value]| json!({ "total_count": 101, "statuses": statuses });
        let path = "GET /repos/o/r/commits/abc/status?per_page=100&page=";
        let status = async |last: &str| {
            let mut answers = answers(pull("open", false, Some(true)), &[], &[]);

            answers.insert(0, (format!("{path}1"), 200, page(&green)));
            answers.insert(1, (format!("{path}2"), 200, page(&[commit_status(last)])));

            Server::new(answers).await.status().await
        };

        assert!(red(status("failure").await).contains("- deploy:"));
        assert_eq!(status("pending").await, Ok(PullStatus::Waiting));
        assert_eq!(status("success").await, Ok(PullStatus::Ready));
    }

    #[tokio::test]
    async fn an_error_is_told_apart_from_no_answer() {
        let said = |message: &str| json!({ "message": message });
        let invalid = json!({
            "message": "Validation Failed",
            "errors": [{ "message": "No commits between main and work" }],
        });
        let cases = [
            (429, said("Slow down"), false, "429: Slow down"),
            (
                403,
                said("API rate limit exceeded for user"),
                false,
                "403: API rate",
            ),
            (500, said("Server Error"), false, "500: Server Error"),
            (503, json!("<html>"), false, "503 Service Unavailable"),
            (
                403,
                said("Resource not accessible"),
                true,
                "403: Resource not accessible",
            ),
            (404, said("Not Found"), true, "404: Not Found"),
            (
                422,
                invalid,
                true,
                "422: Validation Failed: No commits between",
            ),
            (401, said("Bad credentials"), true, "`GITHUB_TOKEN`"),
            (200, json!({}), true, "no answer that flow can read"),
        ];

        for (status, body, is_refused, part) in cases {
            let what = "GET /repos/o/r/pulls/7".to_owned();
            let server = Server::new(vec![(what, status, body)]).await;
            let error = server.status().await.expect_err("it is an error");

            assert_eq!(
                matches!(error, ForgeError::Refused(_)),
                is_refused,
                "{error:?}"
            );
            assert!(
                error.to_string().contains(part) && error.to_string().contains(HOST),
                "{error}"
            );
            assert!(!format!("{error:?}").contains(TOKEN), "{error:?}");
        }
    }

    #[tokio::test]
    async fn a_connection_that_fails_is_no_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let url = format!("http://{}", listener.local_addr().expect("an address"));

        // Nothing listens there any more.
        drop(listener);

        let client = GitHub::new(&url, "GITHUB_TOKEN", TOKEN).expect("a client");
        let status = client.status("o/r/pull/7").await;

        assert!(matches!(status, Err(ForgeError::NoAnswer(_))), "{status:?}");
    }

    /// The time is the test's: it goes to the next deadline once nothing else is left to do.
    #[tokio::test(start_paused = true)]
    async fn a_call_that_is_too_long_is_no_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let url = format!("http://{}", listener.local_addr().expect("an address"));

        tokio::spawn(async move {
            let silent = Router::new().fallback(async || pending::<()>().await);

            axum::serve(listener, silent)
                .await
                .expect("it serves until the test ends");
        });

        let client = GitHub::new(&url, "GITHUB_TOKEN", TOKEN).expect("a client");
        let status = client.status("o/r/pull/7").await;

        assert!(matches!(status, Err(ForgeError::NoAnswer(_))), "{status:?}");
    }

    #[tokio::test]
    async fn the_token_is_never_shown() {
        let server = Server::new(Vec::new()).await;
        // A line break, which no header takes: the call fails before it is sent.
        let token = format!("{TOKEN}\n");
        let client = GitHub::new(&server.url, "GITHUB_TOKEN", &token).expect("a client");
        let error = client.status("o/r/pull/7").await.expect_err("it fails");

        assert!(matches!(error, ForgeError::Refused(_)), "{error:?}");
        assert!(!format!("{error:?} {error}").contains(TOKEN), "{error:?}");
        assert!(!format!("{client:?}").contains(TOKEN), "{client:?}");
        assert!(server.calls().is_empty());
    }

    #[tokio::test]
    async fn a_link_to_no_pull_request_is_refused() {
        let server = Server::new(Vec::new()).await;

        for path in ["o/r", "o/r/pull/x", "o/r/issues/7", "o//pull/7", ""] {
            let status = server.client().status(path).await;

            assert!(matches!(status, Err(ForgeError::Refused(_))), "{path}");
        }

        assert!(server.calls().is_empty());
    }

    #[test]
    fn a_log_ends_at_its_last_error() {
        let log = "one\n##[error]first\ntwo\n##[error]last\nclean up\n";

        assert_eq!(end_of_log(log), "one\n##[error]first\ntwo\n##[error]last");
        assert_eq!(end_of_log("one\ntwo\n"), "one\ntwo");
    }
}
