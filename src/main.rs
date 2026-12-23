//! flo: command-line client for https://florianlebrenn.fr.

mod api;
mod render;
mod summary;
mod token;

use std::io::{IsTerminal, Read};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use api::{ApiError, Client};
use token::{Source, Store};

/// Exit status when the API can't be reached or answers with an error.
const EXIT_API: u8 = 1;
/// Exit status for a bad invocation, as clap uses for its own errors.
const EXIT_USAGE: u8 = 2;
/// Exit status when the API answers with something this version can't read.
const EXIT_RESPONSE: u8 = 3;
/// Exit status when a token is needed and missing, or refused by the API.
const EXIT_AUTH: u8 = 4;

/// A token-gated route used to check that a token works; small, and it
/// changes nothing on the server.
const CHECK_PATH: &str = "/cv/skills";

#[derive(Parser)]
#[command(
    name = "flo",
    version,
    about = "Query Florian LE BRENN's portfolio API",
    after_help = "Token: `flo login` stores it in the system keyring. FLO_TOKEN, when set, \
                  is used instead, and is only sent to https://florianlebrenn.fr or localhost."
)]
struct Cli {
    /// API base URL (https://, or http:// for localhost only)
    #[arg(long, global = true, env = "FLO_BASE_URL", default_value = api::DEFAULT_BASE_URL)]
    base_url: String,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// The CV
    Cv {
        #[command(subcommand)]
        command: CvCommand,
    },
    /// Store an API token in the system keyring, after checking it works
    ///
    /// Get a token (e-mail link, then "Afficher mon token") at
    /// https://florianlebrenn.fr/token.html?src=flo&utm_campaign=flo-cli&utm_term=cli
    ///
    /// The keyring is the Keychain on macOS and the Credential
    /// Manager on Windows. On Linux, set FLO_TOKEN instead, for example from a
    /// password manager:
    /// FLO_TOKEN="$(op read 'op://Private/flo/token')" flo cv full
    Login {
        /// Read the token from standard input instead of a hidden prompt
        #[arg(long)]
        with_token: bool,
    },
    /// Remove the stored token from the system keyring
    Logout {
        /// Also revoke the token on the server, so it stops working everywhere
        #[arg(long)]
        revoke: bool,
    },
    /// Show whether a token is set and still accepted (never shows the token)
    Status,
    /// Token tools
    Token {
        #[command(subcommand)]
        command: TokenCommand,
    },
}

#[derive(Subcommand)]
enum TokenCommand {
    /// Get a new token link by e-mail, for an address that already had a token
    ///
    /// Use it when your token expired or was lost: no form to fill again. The
    /// e-mail is only sent if this address already completed a token request,
    /// at most once every 15 minutes and 3 times a day. Then open the link,
    /// click "Afficher mon token",
    /// and run `flo login`.
    Renew {
        /// The address of your first token request
        #[arg(long)]
        email: String,
    },
}

#[derive(Subcommand)]
enum CvCommand {
    /// Public summary: title, domains, skills, experience, availability
    Summary {
        /// Print the API's JSON unchanged
        #[arg(long)]
        json: bool,
    },
    /// The full CV (needs a token)
    Full {
        /// Print the API's JSON unchanged
        #[arg(long)]
        json: bool,
    },
    /// Work experience (needs a token)
    Experience {
        /// Print the API's JSON unchanged
        #[arg(long)]
        json: bool,
    },
    /// Detailed skills (needs a token)
    Skills {
        /// Print the API's JSON unchanged
        #[arg(long)]
        json: bool,
    },
    /// Projects (needs a token)
    Projects {
        /// Print the API's JSON unchanged
        #[arg(long)]
        json: bool,
    },
}

type Outcome = Result<(), (u8, String)>;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            // Error text can quote the server (a URL, a header): keep it inert too.
            eprintln!("flo: {}", summary::terminal_safe(&message));
            ExitCode::from(code)
        }
    }
}

fn env_token() -> Option<String> {
    std::env::var("FLO_TOKEN").ok()
}

fn run(cli: Cli) -> Outcome {
    let client = Client::new(&cli.base_url).map_err(|e| (EXIT_USAGE, e.to_string()))?;
    let store = token::Keyring;
    match cli.command {
        Command::Cv { command } => cv(&client, &store, command),
        Command::Login { with_token } => login(&client, &store, with_token),
        Command::Logout { revoke } => logout(&client, &store, revoke),
        Command::Status => status(&client, &store),
        Command::Token {
            command: TokenCommand::Renew { email },
        } => renew(&client, &email),
    }
}

/// API errors on a token-gated route: a refused token gets its own status.
fn auth_error(e: ApiError) -> (u8, String) {
    match e {
        ApiError::Status(401) => (
            EXIT_AUTH,
            "the API refused the token (invalid, expired or revoked): run `flo login` with a new one"
                .into(),
        ),
        other => (EXIT_API, other.to_string()),
    }
}

/// The token for this base URL, or an error telling how to get one.
fn require_token(client: &Client, store: &dyn Store) -> Result<String, (u8, String)> {
    let base = client.base();
    match token::resolve(base, env_token(), store) {
        Ok(Some((token, _))) => Ok(token),
        Ok(None) => Err((
            EXIT_AUTH,
            format!(
                "no token for {}: run `flo login`, or set FLO_TOKEN. Get a token at {}",
                base.origin,
                token::REQUEST_URL
            ),
        )),
        Err(why) => Err((EXIT_AUTH, why)),
    }
}

fn cv(client: &Client, store: &dyn Store, command: CvCommand) -> Outcome {
    let (path, json) = match command {
        CvCommand::Summary { json } => return cv_summary(client, json),
        CvCommand::Full { json } => ("/cv", json),
        CvCommand::Experience { json } => ("/cv/experience", json),
        CvCommand::Skills { json } => ("/cv/skills", json),
        CvCommand::Projects { json } => ("/cv/projects", json),
    };
    let token = require_token(client, store)?;
    let body = client
        .get_with_token(path, Some(&token))
        .map_err(auth_error)?;
    let value: serde_json::Value = serde_json::from_str(&body).map_err(|e| {
        (
            EXIT_RESPONSE,
            format!("unexpected response from the API: {e}"),
        )
    })?;
    if json {
        print_json(&body)
    } else {
        print!("{}", render::render(&value));
        Ok(())
    }
}

fn cv_summary(client: &Client, json: bool) -> Outcome {
    let body = client
        .get("/cv/summary")
        .map_err(|e| (EXIT_API, e.to_string()))?;
    // Parse even for --json, so a proxy's HTML page never passes for an answer.
    let parsed = summary::parse(&body).map_err(|e| (EXIT_RESPONSE, e.to_string()))?;
    if json {
        print_json(&body)
    } else {
        print!("{}", summary::render(&parsed));
        Ok(())
    }
}

/// Unsafe text in a decoded JSON value: a string or key that, once decoded
/// (`jq -r`, an agent's JSON parser), would hold a control, bidi or invisible
/// character. Line breaks and tabs inside a string are ordinary text.
fn has_unsafe_text(value: &serde_json::Value) -> bool {
    let bad = |s: &str| {
        s.chars()
            .any(|c| summary::is_unsafe_char(c) && !matches!(c, '\n' | '\t'))
    };
    match value {
        serde_json::Value::String(s) => bad(s),
        serde_json::Value::Array(items) => items.iter().any(has_unsafe_text),
        serde_json::Value::Object(map) => map.iter().any(|(k, v)| bad(k) || has_unsafe_text(v)),
        _ => false,
    }
}

/// Prints the API's JSON unchanged, so it must not carry characters that drive
/// a terminal (DEL, C1, CR, bidi overrides: JSON allows them raw), nor strings
/// that would hold such characters once decoded (`"\u001b"`).
fn print_json(body: &str) -> Outcome {
    let refused = || {
        (
            EXIT_RESPONSE,
            "unexpected response from the API: control or invisible characters in the JSON"
                .to_string(),
        )
    };
    if body
        .chars()
        .any(|c| summary::is_unsafe_char(c) && !matches!(c, '\n' | '\t'))
    {
        return Err(refused());
    }
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| refused())?;
    if has_unsafe_text(&value) {
        return Err(refused());
    }
    println!("{}", body.trim_end());
    Ok(())
}

/// Asks the API with the token; only a JSON answer counts as accepted.
fn check_token(client: &Client, token: &str) -> Result<(), ApiError> {
    let body = client.get_with_token(CHECK_PATH, Some(token))?;
    serde_json::from_str::<serde_json::Value>(&body)
        .map(|_| ())
        .map_err(|_| ApiError::Transport("the answer is not the API's JSON".into()))
}

/// Reads the token without echoing it, saying which site it is for.
fn read_token(with_token: bool, origin: &str) -> Result<String, (u8, String)> {
    let raw = if with_token {
        let mut input = String::new();
        std::io::stdin()
            .take(4096)
            .read_to_string(&mut input)
            .map_err(|e| (EXIT_USAGE, format!("could not read the token: {e}")))?;
        input
    } else {
        if !std::io::stdin().is_terminal() {
            return Err((
                EXIT_USAGE,
                "no terminal to type the token in: pipe it with `flo login --with-token`".into(),
            ));
        }
        rpassword::prompt_password(format!("Paste your token for {origin} (hidden): "))
            .map_err(|e| (EXIT_USAGE, format!("could not read the token: {e}")))?
    };
    token::validate(&raw).map_err(|why| (EXIT_USAGE, why.to_string()))
}

fn login(client: &Client, store: &dyn Store, with_token: bool) -> Outcome {
    let origin = &client.base().origin;
    // Fail before asking for the token if there is nowhere to keep it.
    store.get(origin).map_err(|why| (EXIT_API, why))?;
    if origin != token::default_origin() {
        // A leftover FLO_BASE_URL (test or preprod server) would otherwise
        // receive the token silently (security audit run-3).
        eprintln!(
            "flo: note: this token is for {origin}, not {}",
            token::default_origin()
        );
    }
    let token = read_token(with_token, origin)?;
    // Store only a token the API accepts.
    check_token(client, &token).map_err(|e| match e {
        ApiError::Status(401) => (
            EXIT_AUTH,
            "the API refused this token (invalid, expired or revoked); nothing was stored".into(),
        ),
        other => (EXIT_API, other.to_string()),
    })?;
    store.set(origin, &token).map_err(|why| (EXIT_API, why))?;
    println!("Logged in to {origin}: token checked and stored in the system keyring.");
    if env_token().is_some_and(|t| !t.trim().is_empty()) {
        eprintln!("flo: note: FLO_TOKEN is set, and is used instead of the stored token");
    }
    Ok(())
}

fn logout(client: &Client, store: &dyn Store, revoke: bool) -> Outcome {
    let origin = client.base().origin.clone();
    let stored = store.get(&origin).map_err(|why| (EXIT_API, why))?;
    match (&stored, revoke) {
        (Some(token), true) => match client.post_with_token("/token/revoke", token) {
            Ok(()) => println!("Token revoked on the server."),
            // Already unusable: nothing left to revoke.
            Err(ApiError::Status(401)) => println!("The server no longer accepted this token."),
            Err(e) => {
                return Err((
                    EXIT_API,
                    format!("could not revoke the token ({e}); it is still stored"),
                ));
            }
        },
        (None, true) => println!("No stored token to revoke for {origin}."),
        _ => {}
    }
    if store.delete(&origin).map_err(|why| (EXIT_API, why))? {
        println!("Logged out of {origin}: token removed from the system keyring.");
    } else if stored.is_none() && !revoke {
        println!("No stored token for {origin}.");
    }
    if env_token().is_some_and(|t| !t.trim().is_empty()) {
        eprintln!("flo: note: FLO_TOKEN is still set in your environment");
    }
    Ok(())
}

fn status(client: &Client, store: &dyn Store) -> Outcome {
    let base = client.base();
    println!("API:    {}", base.url);
    let (token, source) = match token::resolve(base, env_token(), store) {
        Ok(Some(found)) => found,
        Ok(None) => {
            println!("Token:  none (run `flo login`)");
            return Err((EXIT_AUTH, "not logged in".into()));
        }
        Err(why) => return Err((EXIT_AUTH, why)),
    };
    let from = match source {
        Source::Env => "FLO_TOKEN",
        Source::Keyring => "system keyring",
    };
    match check_token(client, &token) {
        Ok(()) => {
            println!("Token:  accepted (from {from})");
            Ok(())
        }
        Err(e) => {
            println!("Token:  not accepted (from {from})");
            Err(auth_error(e))
        }
    }
}

/// A plausible e-mail address: the server does the real check.
fn plausible_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    email.len() <= 254
        && !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && email.chars().all(|c| c.is_ascii_graphic() || !c.is_ascii())
        && !email.chars().any(|c| c.is_control() || c.is_whitespace())
        && domain.chars().all(|c| c != '@')
}

fn renew(client: &Client, email: &str) -> Outcome {
    let email = email.trim();
    if !plausible_email(email) {
        return Err((
            EXIT_USAGE,
            "that doesn't look like an e-mail address".into(),
        ));
    }
    let body = serde_json::json!({ "email": email }).to_string();
    client
        .post_json("/token/renew", &body)
        .map_err(|e| match e {
            ApiError::Status(429) => (
                EXIT_API,
                "too many requests from this network: retry in an hour".into(),
            ),
            other => (EXIT_API, other.to_string()),
        })?;
    // Same answer whatever the address: the API never says whether it is known.
    println!(
        "If this address already had a token, a new link is on its way (at most one e-mail every 15 minutes, 3 a day)."
    );
    println!("Open it, click \"Afficher mon token\", then run `flo login`.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{has_unsafe_text, plausible_email};

    #[test]
    fn json_refused_when_a_decoded_string_hides_control_or_invisible_text() {
        let parse = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        assert!(!has_unsafe_text(&parse(
            r#"{"a": "line\nbreak\ttab", "b": [1, "x"]}"#
        )));
        assert!(has_unsafe_text(&parse(r#"{"a": "esc\u001b[2J"}"#)));
        assert!(has_unsafe_text(&parse(
            r#"{"a": ["ok", "zero\u200bwidth"]}"#
        )));
        assert!(has_unsafe_text(&parse(r#"{"key\u202e": "v"}"#)));
        assert!(has_unsafe_text(&parse(
            r#"{"a": {"b": "tag\udb40\udc41"}}"#
        )));
    }

    #[test]
    fn email_shape() {
        assert!(plausible_email("grace@example.com"));
        assert!(plausible_email("g.hopper+cv@sub.example.org"));
        assert!(!plausible_email("grace"));
        assert!(!plausible_email("@example.com"));
        assert!(!plausible_email("grace@localhost"));
        assert!(!plausible_email("grace@example.com."));
        assert!(!plausible_email("grace @example.com"));
        assert!(!plausible_email("a@b@example.com"));
        assert!(!plausible_email("grace@exa\u{1b}mple.com"));
        assert!(!plausible_email(&format!(
            "{}@example.com",
            "a".repeat(250)
        )));
    }
}
