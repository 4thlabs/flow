//! The app: its runs, its tools and the server's layers.

use std::net::IpAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use flow_api::{
    Agents, AgentsServices, Api, ApiServices, CONVERSATION, Hooks, HooksServices, JournalPart, RUN,
    Theme,
};
use flow_core::channel::OrcaMail;
use flow_core::journal;
use flow_core::runner::{Orca, Pair, Process};
use flow_core::{Channel, Held, News, Runs};
use http::header::{HOST, ORIGIN};
use http::request::Parts;
use http::uri::Authority;
use http::{HeaderMap, StatusCode};
use quoll::tools::Tools;
use quoll::{Bearer, ServerScheme, server};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::TokenHash;
use crate::token::send_the_token;
use crate::utils::{kinds_of_points, no_run, refused};

/// The path where an agent finds its tools.
pub(crate) const AGENTS: &str = "/agent/mcp";

/// The path where the program of an agent tells the end of its turns, before the name of its conversation.
pub(crate) const TURNS: &str = "/hooks/turns";

/// The path where the maintainer finds theirs.
pub(crate) const MAINTAINER: &str = "/mcp";

/// The runners of the agents: Orca, first, as it has the runs kept before flow had two, and the process runner.
pub type Runners = Pair<Orca, Process>;

/// What the handlers share.
#[derive(Debug, Clone)]
pub struct App {
    /// The runs, each with the runner that started it.
    pub runs: Arc<Runs<Runners>>,
    /// The session of the maintainer.
    pub mail: OrcaMail,
    /// The language of the maintainer.
    pub language: String,
    /// The hash of flow's token. With none, every route of the runs refuses.
    pub token: Option<TokenHash>,
    /// The theme of the window and of the page.
    pub theme: Theme,
}

impl App {
    /// The run `name`, for the caller alone until it drops it.
    pub(crate) async fn run(&self, name: &str) -> quoll::Result<Held<Runners>> {
        let run = self.runs.run(name).await;

        run.ok_or_else(|| no_run(name))
    }

    /// A part of the journal of the run `name`, as [`journal::part`] cuts it: of a run of the list, or with `cleaned`, of
    /// one put away in `cleaned/` too. Not with the lock of the run, which waits for the turn of its agent to end while it
    /// sends a prompt: an agent that reads its journal would wait for itself.
    pub(crate) async fn journal_part(
        &self,
        name: &str,
        cleaned: bool,
        from: Option<i64>,
        to: Option<i64>,
        points: &[String],
    ) -> quoll::Result<quoll::Response<JournalPart>> {
        kinds_of_points(points)?;

        let entries = match cleaned {
            true => self.runs.journal(name).await,
            false => self.runs.entries(name).await.map(Ok),
        };
        let entries = entries.ok_or_else(|| no_run(name))?.map_err(refused)?;

        Ok(quoll::Response::new(journal::part(
            entries, from, to, points,
        )))
    }
}

/// Brings each of `news` to the maintainer by `channel`, until flow stops. What does not reach them is told again when
/// they join, if it still waits.
pub(crate) async fn forward(mut news: UnboundedReceiver<News>, channel: impl Channel) {
    while let Some(last) = news.recv().await {
        if let Err(error) = channel.tell(&last).await {
            tracing::warn!("{} is {}, untold: {error}", last.run, last.status);
        }
    }
}

/// The tools, at [`AGENTS`] and [`MAINTAINER`], the hooks at [`TURNS`], and the routes of [`api`] under `/api`. An agent
/// does not see the tools of the user: it could answer its own question. Its own are no routes over HTTP. The
/// tools and the hooks refuse a page of a browser. The routes of `api` answer a `Host` of this machine, and a page of
/// its origin or of one of `origins`, with the headers of CORS for those.
///
/// # Errors
///
/// When the contract has no such group or route, or one of `origins` is no origin.
pub(crate) fn router(app: App, origins: Vec<String>) -> anyhow::Result<Router> {
    let api = api(app.clone());
    let agents = Agents::router(AgentsServices { task: app.clone() });
    let hooks = Hooks::router(HooksServices { turns: app }).layer(from_fn(no_browser));
    let browsers = Vec::<&str>::new;
    let user = Tools::new(Api::openapi(), api.clone())
        .only(["Runs", "Workflows"])?
        .without([
            "runs_events",
            "runs_conversations",
            "runs_conversation",
            "runs_back",
            "runs_follow",
        ])?
        .allowed_origins(browsers())?
        .mcp(MAINTAINER)?;
    let agents = Tools::new(Agents::openapi(), agents)
        .all()
        .allowed_origins(browsers())?
        .from_request([RUN, CONVERSATION])?
        .mcp(AGENTS)?;

    let guard = Guard {
        origins,
        ..Guard::default()
    };
    let mut api = api.layer(from_fn_with_state(guard.clone(), guarded));

    // Outside the guard, which would refuse the preflight of a page of another origin.
    if !guard.origins.is_empty() {
        api = api.layer(server::cors(&guard.origins)?);
    }

    Ok(agents.merge(user).merge(hooks).merge(api))
}

/// The routes of `Api` at the second address, which other machines may reach: to a `Host` of this machine or of `hosts`,
/// names in lowercase, compared with no case and no port, and a page of its origin only. No route answers there without
/// the token. Nothing else is served there: the tools, the routes of the agents and the hooks take no token.
pub(crate) fn remote(app: App, hosts: Vec<String>) -> Router {
    api(app)
        .layer(from_fn(needs_a_token))
        .layer(from_fn_with_state(
            Guard {
                hosts,
                ..Guard::default()
            },
            guarded,
        ))
}

/// Refuses a request under `/api` that carries no `Bearer` token, with the 401 of flow: on the second address, the
/// workflows too, which take an optional token for the page of this machine. It only looks whether there is one, as
/// quoll reads it: quoll checks its value. It goes once `Workflows` takes `#[auth(Bearer)]`, with the page of the UI
/// (#123).
async fn needs_a_token(request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();

    if sends_a_token(&parts) || !parts.uri.path().starts_with("/api") {
        return next.run(Request::from_parts(parts, body)).await;
    }

    // `[ui]` needs a hash in the settings.
    quoll::Error::unauthorized(send_the_token(true, None)).into_response()
}

/// The routes of `Api`, under `/api`, with no guard of `Host`: [`router`] serves them over HTTP, as tools too, and a
/// server in process to the window that holds it. A route of the runs that has no token says what to do.
pub fn api(app: App) -> Router {
    let has_hash = app.token.is_some();

    Api::router(ApiServices {
        runs: app.clone(),
        look: app.clone(),
        workflows: app,
    })
    .layer(from_fn_with_state(has_hash, says_the_token))
}

/// Says what to do in the 401 of a request that sends no token, or to a flow that has no hash of one, in place of the
/// answer of quoll, which says nothing of flow.
async fn says_the_token(State(has_hash): State<bool>, request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    let host = parts.headers.get(HOST).and_then(|host| host.to_str().ok());
    let host = host.map(str::to_owned);
    let sends = sends_a_token(&parts);
    let response = next.run(Request::from_parts(parts, body)).await;

    if response.status() != StatusCode::UNAUTHORIZED || (sends && has_hash) {
        return response;
    }

    quoll::Error::unauthorized(send_the_token(has_hash, host.as_deref())).into_response()
}

/// Whether a request of `parts` carries a `Bearer` token, as quoll reads it: an `Authorization` of another scheme, such
/// as `Basic`, is none. One that is not well formed is one: quoll refuses it with its own 401, which says what is wrong.
fn sends_a_token(parts: &Parts) -> bool {
    !matches!(Bearer::read(parts), Ok(None))
}

/// Who may call the routes of `Api` over HTTP: a `Host` of this machine, or one of `hosts`, and a page of that origin,
/// or of one of `origins`, only. A page of another site can make a browser send to flow, as can one of a site whose name
/// was made to lead to this machine, which would be of the same origin as flow.
#[derive(Debug, Clone, Default)]
struct Guard {
    /// The names of host that flow answers to besides those of this machine, in lowercase.
    hosts: Vec<String>,
    /// The origins of the pages of other origins that the user trusts, as a browser writes them.
    origins: Vec<String>,
}

impl Guard {
    /// Whether a request of `headers` may go on.
    fn admits(&self, headers: &HeaderMap) -> bool {
        let read = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        let Some(host) = read(HOST.as_str()) else {
            return false;
        };

        if !self.is_known(host) {
            return false;
        }

        let origin = read(ORIGIN.as_str());

        // Its browser says `same-site` or `cross-site` for it: the origin alone tells it.
        if origin.is_some_and(|origin| {
            self.origins
                .iter()
                .any(|own| own.eq_ignore_ascii_case(origin))
        }) {
            return true;
        }

        // As quoll checks the origin of a cookie: only a browser sends either, and one that sends `Sec-Fetch-Site` says
        // it there.
        if let Some(site) = read(SEC_FETCH_SITE) {
            return matches!(site, "same-origin" | "none");
        }

        origin.is_none_or(|origin| is_of(origin, host))
    }

    /// Whether `host`, the value of a header `Host`, names this machine or one of [`Guard::hosts`].
    fn is_known(&self, host: &str) -> bool {
        let Ok(authority) = host.parse::<Authority>() else {
            return false;
        };
        let name = authority.host().to_ascii_lowercase();

        is_this_machine(host) || self.hosts.contains(&name)
    }
}

/// The header by which a browser says where a request comes from.
const SEC_FETCH_SITE: &str = "sec-fetch-site";

/// Whether `origin`, the value of a header `Origin`, is the one of the `Host` `host`. `null` is no origin.
fn is_of(origin: &str, host: &str) -> bool {
    let Some((_, authority)) = origin.split_once("://") else {
        return false;
    };

    authority.eq_ignore_ascii_case(host)
}

/// Refuses a request that [`Guard`] does not admit.
async fn guarded(State(guard): State<Guard>, request: Request, next: Next) -> Response {
    match guard.admits(request.headers()) {
        true => next.run(request).await,
        false => StatusCode::FORBIDDEN.into_response(),
    }
}

/// Refuses a page of a browser, as the tools do: only a browser gives an `Origin`.
async fn no_browser(request: Request, next: Next) -> Response {
    match request.headers().contains_key(ORIGIN) {
        true => StatusCode::FORBIDDEN.into_response(),
        false => next.run(request).await,
    }
}

/// Whether `host`, the value of a header `Host`, names this machine: `localhost`, or an address of loopback.
fn is_this_machine(host: &str) -> bool {
    let Ok(authority) = host.parse::<Authority>() else {
        return false;
    };
    let name = authority.host();
    let address = name.trim_start_matches('[').trim_end_matches(']');

    name.eq_ignore_ascii_case("localhost")
        || address.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The layers. There is no time limit: an agent takes a while to start, and the calls of Orca and of git have their own.
pub(crate) fn server() -> server::Builder {
    server::builder()
        .with(server::request_id())
        .with(server::trace())
        .with(server::body_limit(1 << 20))
}

#[cfg(test)]
mod tests {
    use http::HeaderMap;

    use super::{Guard, is_this_machine};

    /// The headers of a request, from their names and values.
    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| (*name, value.parse().expect("a value")))
            .map(|(name, value)| (http::HeaderName::from_static(name), value))
            .collect()
    }

    #[test]
    fn the_routes_take_this_machine_and_its_own_pages_only() {
        let guard = Guard::default();
        let other = Guard {
            hosts: vec!["flow.example".to_owned()],
            ..Guard::default()
        };
        let host = ("host", "127.0.0.1:4170");

        for admitted in [
            vec![host],
            vec![host, ("sec-fetch-site", "same-origin")],
            vec![host, ("sec-fetch-site", "none")],
            vec![host, ("origin", "http://127.0.0.1:4170")],
            vec![
                ("host", "LocalHost:4170"),
                ("origin", "http://localhost:4170"),
            ],
        ] {
            assert!(guard.admits(&headers(&admitted)), "{admitted:?}");
        }

        for refused in [
            vec![],
            vec![("host", "evil.example")],
            vec![("host", "flow.example")],
            vec![host, ("sec-fetch-site", "cross-site")],
            vec![host, ("sec-fetch-site", "same-site")],
            vec![
                host,
                ("sec-fetch-site", "cross-site"),
                ("origin", "http://127.0.0.1:4170"),
            ],
            vec![host, ("origin", "https://example.com")],
            vec![host, ("origin", "http://127.0.0.1:4171")],
            vec![host, ("origin", "null")],
        ] {
            assert!(!guard.admits(&headers(&refused)), "{refused:?}");
        }

        // The names of host that it is given, besides this machine.
        assert!(other.admits(&headers(&[("host", "Flow.Example")])));
        assert!(other.admits(&headers(&[("host", "flow.example:443")])));
        assert!(!other.admits(&headers(&[
            ("host", "flow.example"),
            ("origin", "https://evil.example")
        ])));
        assert!(other.admits(&headers(&[host])));
        assert!(!other.admits(&headers(&[("host", "evil.example")])));
    }

    #[test]
    fn the_routes_take_the_pages_of_the_origins_given() {
        let guard = Guard {
            origins: vec!["http://127.0.0.1:8790".to_owned()],
            ..Guard::default()
        };
        let (host, page) = (
            ("host", "127.0.0.1:4170"),
            ("origin", "http://127.0.0.1:8790"),
        );

        for admitted in [
            vec![host, page],
            vec![host, page, ("sec-fetch-site", "same-site")],
            vec![
                host,
                ("origin", "HTTP://127.0.0.1:8790"),
                ("sec-fetch-site", "cross-site"),
            ],
            vec![host, ("origin", "http://127.0.0.1:4170")],
            vec![host],
        ] {
            assert!(guard.admits(&headers(&admitted)), "{admitted:?}");
        }

        for refused in [
            vec![
                host,
                ("origin", "http://127.0.0.1:8791"),
                ("sec-fetch-site", "same-site"),
            ],
            vec![host, ("origin", "http://127.0.0.1:8790/")],
            vec![("host", "evil.example"), page],
            vec![page],
        ] {
            assert!(!guard.admits(&headers(&refused)), "{refused:?}");
        }
    }

    #[test]
    fn only_a_host_of_this_machine_is_taken() {
        for host in [
            "127.0.0.1:4170",
            "127.1.2.3",
            "localhost:5173",
            "LocalHost",
            "[::1]:4170",
        ] {
            assert!(is_this_machine(host), "{host}");
        }

        for host in [
            "evil.example:4170",
            "localhost.evil.example",
            "10.0.0.1:4170",
            "[::2]",
            "",
            "a b",
        ] {
            assert!(!is_this_machine(host), "{host}");
        }
    }
}
