//! HTTP access to the portfolio API.

use std::time::Duration;

use ureq::Agent;
use ureq::http::Uri;

pub const DEFAULT_BASE_URL: &str = "https://florianlebrenn.fr";

/// Largest body accepted, far above the few kilobytes the API sends.
const MAX_BODY: u64 = 1024 * 1024;

/// Hosts that may be reached over plain HTTP, for local testing.
const LOCAL_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

#[derive(Debug)]
pub enum ApiError {
    /// The base URL is refused before any request is sent.
    BadBaseUrl(String),
    /// The server answered with an error status.
    Status(u16),
    /// DNS, TLS, timeout, or a body that is too large or not text.
    Transport(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::BadBaseUrl(url) => write!(
                f,
                "refusing base URL {url:?}: use https://host, or http:// only for localhost, \
                 with no user, query or fragment"
            ),
            ApiError::Status(429) => write!(
                f,
                "the API is rate limiting requests (HTTP 429): retry later"
            ),
            ApiError::Status(code) => write!(f, "the API answered HTTP {code}"),
            ApiError::Transport(why) => write!(f, "could not reach the API: {why}"),
        }
    }
}

/// A base URL that passed [`check_base_url`].
#[derive(Debug, PartialEq)]
pub struct BaseUrl {
    /// Without a trailing slash, ready for a path to be appended.
    pub url: String,
    /// Plain HTTP to this machine: the only case allowed without TLS.
    pub local: bool,
    /// `scheme://host[:port]`: the site a stored token belongs to.
    pub origin: String,
}

/// HTTPS only, except plain HTTP to this machine for local testing.
///
/// The decision is made on the URL as ureq's own parser reads it, so the
/// host checked here is the host ureq connects to.
pub fn check_base_url(url: &str) -> Result<BaseUrl, ApiError> {
    let url = url.trim_end_matches('/');
    let bad = || ApiError::BadBaseUrl(url.to_string());
    // `#` never reaches the parser's authority check, so refuse it first.
    if url.contains('#') {
        return Err(bad());
    }
    let uri: Uri = url.parse().map_err(|_| bad())?;
    let authority = uri.authority().ok_or_else(bad)?;
    // A user part (`http://localhost:1@remote`) would hide the real host.
    if authority.as_str().contains('@') || uri.query().is_some() {
        return Err(bad());
    }
    let host = authority.host();
    let local = match uri.scheme_str() {
        Some("https") if !host.is_empty() => false,
        Some("http") if LOCAL_HOSTS.contains(&host) => true,
        _ => return Err(bad()),
    };
    let origin = format!(
        "{}://{}",
        uri.scheme_str().unwrap_or_default(),
        authority.as_str()
    );
    Ok(BaseUrl {
        url: url.to_string(),
        local,
        origin,
    })
}

pub struct Client {
    agent: Agent,
    base: BaseUrl,
}

impl Client {
    pub fn new(base_url: &str) -> Result<Self, ApiError> {
        let base = check_base_url(base_url)?;
        let mut config = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .user_agent(concat!("flo/", env!("CARGO_PKG_VERSION")))
            // A redirect must not leave HTTPS either.
            .https_only(!base.local)
            // The API never redirects. Following one would also drop the token
            // (ureq strips Authorization on redirects), so a token check could
            // "pass" on a page that never saw it (security audit run-3).
            .max_redirects(0);
        if base.local {
            // A local test request stays on this machine, whatever HTTP_PROXY says.
            config = config.proxy(None);
        }
        let agent: Agent = config.build().into();
        Ok(Client { agent, base })
    }

    pub fn base(&self) -> &BaseUrl {
        &self.base
    }

    /// GET a path and return the body as text.
    pub fn get(&self, path: &str) -> Result<String, ApiError> {
        self.get_with_token(path, None)
    }

    /// GET a path, sending the token as a Bearer credential when given.
    pub fn get_with_token(&self, path: &str, token: Option<&str>) -> Result<String, ApiError> {
        let url = format!("{}{}", self.base.url, path);
        let mut request = self.agent.get(&url).header("Accept", "application/json");
        if let Some(token) = token {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
        let mut response = request.call().map_err(map_error)?;
        // A redirect that wasn't followed (local base): say so, don't parse it.
        if response.status().is_redirection() {
            return Err(ApiError::Status(response.status().as_u16()));
        }
        response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_string()
            .map_err(|e| ApiError::Transport(e.to_string()))
    }

    /// POST with no body and a Bearer token; the answer's body is ignored.
    pub fn post_with_token(&self, path: &str, token: &str) -> Result<(), ApiError> {
        let url = format!("{}{}", self.base.url, path);
        self.agent
            .post(&url)
            .header("Authorization", &format!("Bearer {token}"))
            .send_empty()
            .map_err(map_error)?;
        Ok(())
    }

    /// POST a JSON body (already serialized); the answer's body is ignored.
    pub fn post_json(&self, path: &str, body: &str) -> Result<(), ApiError> {
        let url = format!("{}{}", self.base.url, path);
        self.agent
            .post(&url)
            .header("Content-Type", "application/json")
            .send(body)
            .map_err(map_error)?;
        Ok(())
    }
}

fn map_error(e: ureq::Error) -> ApiError {
    match e {
        ureq::Error::StatusCode(code) => ApiError::Status(code),
        other => ApiError::Transport(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{BaseUrl, check_base_url};

    fn ok(url: &str, local: bool) -> BaseUrl {
        let origin = url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
        BaseUrl {
            url: url.to_string(),
            local,
            origin,
        }
    }

    #[test]
    fn accepts_https_and_local_http() {
        assert_eq!(
            check_base_url("https://florianlebrenn.fr/").unwrap(),
            ok("https://florianlebrenn.fr", false)
        );
        assert_eq!(
            check_base_url("https://example.org:8443/api").unwrap(),
            ok("https://example.org:8443/api", false)
        );
        assert_eq!(
            check_base_url("http://localhost:8000").unwrap(),
            ok("http://localhost:8000", true)
        );
        assert_eq!(
            check_base_url("http://127.0.0.1").unwrap(),
            ok("http://127.0.0.1", true)
        );
        assert_eq!(
            check_base_url("http://[::1]:8000").unwrap(),
            ok("http://[::1]:8000", true)
        );
    }

    #[test]
    fn refuses_plain_http_and_lookalikes() {
        assert!(check_base_url("http://florianlebrenn.fr").is_err());
        assert!(check_base_url("http://localhost.evil.example").is_err());
        assert!(check_base_url("http://127.0.0.1.evil.example").is_err());
        assert!(check_base_url("ftp://localhost").is_err());
        assert!(check_base_url("https://").is_err());
        assert!(check_base_url("https://:443").is_err());
        assert!(check_base_url("").is_err());
    }

    /// Security audit run-1: the text before `@` is a user name, so the
    /// host of `http://localhost:8000@evil.example` is `evil.example`.
    #[test]
    fn refuses_a_user_part_that_hides_the_host() {
        assert!(check_base_url("http://localhost:8000@evil.example").is_err());
        assert!(check_base_url("http://127.0.0.1:1@evil.example").is_err());
        assert!(check_base_url("http://[::1]:1@evil.example").is_err());
        assert!(check_base_url("https://user@florianlebrenn.fr").is_err());
    }

    #[test]
    fn refuses_query_and_fragment() {
        assert!(check_base_url("https://florianlebrenn.fr/?x=").is_err());
        assert!(check_base_url("https://florianlebrenn.fr#").is_err());
        assert!(check_base_url("http://localhost:8000/#x").is_err());
    }
}
