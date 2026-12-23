//! The API token: where it is kept, and which site it may be sent to.
//!
//! A stored token belongs to one origin (`scheme://host[:port]`) and is only
//! ever sent there. `FLO_TOKEN` belongs to the default site, or to a local
//! test server; with any other base URL it is not sent.

use crate::api::{BaseUrl, DEFAULT_BASE_URL};

/// Keyring service name; the entry's user name is the origin.
#[cfg(any(target_os = "macos", target_os = "windows"))]
const SERVICE: &str = "flo";

/// Longest token accepted; the API's are far shorter.
const MAX_LEN: usize = 512;

/// Where the token in use came from, for `flo status` (never the token itself).
#[derive(Debug, PartialEq)]
pub enum Source {
    Env,
    Keyring,
}

/// A credential store keyed by origin.
pub trait Store {
    fn get(&self, origin: &str) -> Result<Option<String>, String>;
    fn set(&self, origin: &str, token: &str) -> Result<(), String>;
    /// Returns whether there was something to delete.
    fn delete(&self, origin: &str) -> Result<bool, String>;
}

/// The system keyring: Keychain on macOS, Credential Manager on Windows.
/// Elsewhere (Linux) there is none: `FLO_TOKEN` is the way.
pub struct Keyring;

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn keyring_error(e: keyring::Error) -> String {
    format!("no usable system keyring ({e}); set FLO_TOKEN instead (see `flo login --help`)")
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl Store for Keyring {
    fn get(&self, origin: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new(SERVICE, origin).map_err(keyring_error)?;
        match entry.get_password() {
            Ok(token) => Ok(Some(token)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(keyring_error(e)),
        }
    }

    fn set(&self, origin: &str, token: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(SERVICE, origin).map_err(keyring_error)?;
        entry.set_password(token).map_err(keyring_error)
    }

    fn delete(&self, origin: &str) -> Result<bool, String> {
        let entry = keyring::Entry::new(SERVICE, origin).map_err(keyring_error)?;
        match entry.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(keyring_error(e)),
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn no_keyring() -> String {
    format!(
        "flo has no system keyring support on this system: set FLO_TOKEN instead, for example \
         from a password manager (see `flo login --help`). Get a token at {REQUEST_URL}"
    )
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl Store for Keyring {
    fn get(&self, _origin: &str) -> Result<Option<String>, String> {
        Err(no_keyring())
    }
    fn set(&self, _origin: &str, _token: &str) -> Result<(), String> {
        Err(no_keyring())
    }
    fn delete(&self, _origin: &str) -> Result<bool, String> {
        Err(no_keyring())
    }
}

/// Checks the shape of a pasted token, without ever echoing it.
pub fn validate(raw: &str) -> Result<String, &'static str> {
    let token = raw.trim();
    if token.is_empty() {
        return Err("the token is empty");
    }
    if token.len() > MAX_LEN {
        return Err("the token is too long");
    }
    if !token.chars().all(|c| c.is_ascii_graphic()) {
        return Err("the token contains spaces or characters a token never has");
    }
    Ok(token.to_string())
}

/// The form to ask for a token. `src` and `utm_*` tell the site that the
/// visitor comes from flo: nothing about the user.
pub const REQUEST_URL: &str =
    "https://florianlebrenn.fr/token.html?src=flo&utm_campaign=flo-cli&utm_term=cli";

/// The origin of the default site.
pub fn default_origin() -> &'static str {
    DEFAULT_BASE_URL
}

/// May `FLO_TOKEN` be sent to this base URL?
pub fn env_token_allowed(base: &BaseUrl) -> bool {
    base.local || base.origin == default_origin()
}

/// The token to send to `base`, and where it came from.
pub fn resolve(
    base: &BaseUrl,
    env_token: Option<String>,
    store: &dyn Store,
) -> Result<Option<(String, Source)>, String> {
    if let Some(raw) = env_token.filter(|t| !t.trim().is_empty()) {
        if !env_token_allowed(base) {
            return Err(format!(
                "FLO_TOKEN is only sent to {} or to localhost, not to {}",
                default_origin(),
                base.origin
            ));
        }
        let token = validate(&raw).map_err(|why| format!("FLO_TOKEN: {why}"))?;
        return Ok(Some((token, Source::Env)));
    }
    Ok(store.get(&base.origin)?.map(|t| (t, Source::Keyring)))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::api::check_base_url;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// An in-memory store for tests.
    #[derive(Default)]
    pub struct Memory(pub RefCell<HashMap<String, String>>);

    impl Store for Memory {
        fn get(&self, origin: &str) -> Result<Option<String>, String> {
            Ok(self.0.borrow().get(origin).cloned())
        }
        fn set(&self, origin: &str, token: &str) -> Result<(), String> {
            self.0.borrow_mut().insert(origin.into(), token.into());
            Ok(())
        }
        fn delete(&self, origin: &str) -> Result<bool, String> {
            Ok(self.0.borrow_mut().remove(origin).is_some())
        }
    }

    #[test]
    fn validates_token_shape() {
        assert_eq!(validate("  abc_DEF-123.x \n").unwrap(), "abc_DEF-123.x");
        assert!(validate("").is_err());
        assert!(validate("   ").is_err());
        assert!(validate("two words").is_err());
        assert!(validate("tab\there").is_err());
        assert!(validate("esc\u{1b}[0m").is_err());
        assert!(validate("é").is_err());
        assert!(validate(&"a".repeat(MAX_LEN + 1)).is_err());
    }

    #[test]
    fn origin_ignores_path_and_trailing_slash() {
        assert_eq!(
            check_base_url("https://florianlebrenn.fr/").unwrap().origin,
            "https://florianlebrenn.fr"
        );
        assert_eq!(
            check_base_url("https://example.org:8443/api/")
                .unwrap()
                .origin,
            "https://example.org:8443"
        );
        assert_eq!(
            check_base_url("http://127.0.0.1:8000").unwrap().origin,
            "http://127.0.0.1:8000"
        );
    }

    #[test]
    fn stored_token_is_only_used_for_its_origin() {
        let store = Memory::default();
        store.set("https://florianlebrenn.fr", "tok-real").unwrap();
        let home = check_base_url("https://florianlebrenn.fr").unwrap();
        let other = check_base_url("https://evil.example").unwrap();
        assert_eq!(
            resolve(&home, None, &store).unwrap(),
            Some(("tok-real".into(), Source::Keyring))
        );
        assert_eq!(resolve(&other, None, &store).unwrap(), None);
    }

    #[test]
    fn env_token_wins_but_never_leaves_the_default_site() {
        let store = Memory::default();
        store
            .set("https://florianlebrenn.fr", "tok-stored")
            .unwrap();
        let home = check_base_url("https://florianlebrenn.fr").unwrap();
        let local = check_base_url("http://localhost:8000").unwrap();
        let other = check_base_url("https://evil.example").unwrap();
        assert_eq!(
            resolve(&home, Some("tok-env".into()), &store).unwrap(),
            Some(("tok-env".into(), Source::Env))
        );
        assert_eq!(
            resolve(&local, Some("tok-env".into()), &store).unwrap(),
            Some(("tok-env".into(), Source::Env))
        );
        let refused = resolve(&other, Some("tok-env".into()), &store).unwrap_err();
        assert!(refused.contains("only sent to"));
        assert!(!refused.contains("tok-env"), "the token is never echoed");
        // An empty FLO_TOKEN counts as unset.
        assert_eq!(
            resolve(&home, Some("  ".into()), &store).unwrap(),
            Some(("tok-stored".into(), Source::Keyring))
        );
    }
}
