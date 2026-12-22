//! HTTP access to the portfolio API.

use std::time::Duration;

use ureq::Agent;

pub const DEFAULT_BASE_URL: &str = "https://florianlebrenn.fr";

/// Largest body accepted, far above the few kilobytes the API sends.
const MAX_BODY: u64 = 1024 * 1024;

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
                "refusing base URL {url:?}: use https://, or http:// only for localhost"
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

/// HTTPS only, except plain HTTP to this machine for local testing.
pub fn check_base_url(url: &str) -> Result<String, ApiError> {
    let url = url.trim_end_matches('/');
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"]
        .iter()
        .any(|p| {
            url == *p || url.starts_with(&format!("{p}:")) || url.starts_with(&format!("{p}/"))
        });
    if url.starts_with("https://") && url.len() > "https://".len() || local {
        Ok(url.to_string())
    } else {
        Err(ApiError::BadBaseUrl(url.to_string()))
    }
}

pub struct Client {
    agent: Agent,
    base_url: String,
}

impl Client {
    pub fn new(base_url: &str) -> Result<Self, ApiError> {
        let base_url = check_base_url(base_url)?;
        let agent: Agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .user_agent(concat!("flo/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Ok(Client { agent, base_url })
    }

    /// GET a path and return the body as text.
    pub fn get(&self, path: &str) -> Result<String, ApiError> {
        let url = format!("{}{}", self.base_url, path);
        let mut response = self
            .agent
            .get(&url)
            .header("Accept", "application/json")
            .call()
            .map_err(|e| match e {
                ureq::Error::StatusCode(code) => ApiError::Status(code),
                other => ApiError::Transport(other.to_string()),
            })?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_string()
            .map_err(|e| ApiError::Transport(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::check_base_url;

    #[test]
    fn accepts_https_and_local_http() {
        assert_eq!(
            check_base_url("https://florianlebrenn.fr/").unwrap(),
            "https://florianlebrenn.fr"
        );
        assert!(check_base_url("http://localhost:8000").is_ok());
        assert!(check_base_url("http://127.0.0.1").is_ok());
        assert!(check_base_url("http://[::1]:8000").is_ok());
    }

    #[test]
    fn refuses_plain_http_and_lookalikes() {
        assert!(check_base_url("http://florianlebrenn.fr").is_err());
        assert!(check_base_url("http://localhost.evil.example").is_err());
        assert!(check_base_url("ftp://localhost").is_err());
        assert!(check_base_url("https://").is_err());
        assert!(check_base_url("").is_err());
    }
}
