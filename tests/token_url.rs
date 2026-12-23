//! Every message that tells the user to get a token links to the request form.

use std::process::{Command, Output};

const FORM: &str = "https://florianlebrenn.fr/token.html?src=flo&utm_campaign=flo-cli&utm_term=cli";

fn flo(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_flo"))
        .args(args)
        .env_remove("FLO_TOKEN")
        .env_remove("FLO_BASE_URL")
        .output()
        .unwrap()
}

#[test]
fn login_help_links_to_the_form() {
    let out = flo(&["login", "--help"]);
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains(FORM));
}

/// A local base URL nobody logs in to: no token, whatever the machine's keyring holds.
#[test]
fn missing_token_links_to_the_form() {
    let out = flo(&["--base-url", "http://127.0.0.1:9", "cv", "full"]);
    assert_eq!(out.status.code(), Some(4));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains(FORM), "{err}");
}
