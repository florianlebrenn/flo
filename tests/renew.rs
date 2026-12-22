//! `flo token renew` against a local HTTP server started by the test: checks the
//! request flo sends and how it reports each answer. No network beyond 127.0.0.1.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// What the fake server received.
struct Seen {
    request_line: String,
    content_type: Option<String>,
    authorization: Option<String>,
    body: String,
}

/// Serves one request with `status`, sends back what it received.
fn serve_once(status: u16) -> (String, mpsc::Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut request_line = String::new();
        reader.read_line(&mut request_line).unwrap();
        let (mut length, mut content_type, mut authorization) = (0usize, None, None);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            let (name, value) = line.split_once(':').unwrap();
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap(),
                "content-type" => content_type = Some(value.trim().to_string()),
                "authorization" => authorization = Some(value.trim().to_string()),
                _ => {}
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let answer = r#"{"message":"ok"}"#;
        let mut stream = stream;
        write!(
            stream,
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        )
        .unwrap();
        tx.send(Seen {
            request_line: request_line.trim_end().to_string(),
            content_type,
            authorization,
            body: String::from_utf8(body).unwrap(),
        })
        .unwrap();
    });
    (base, rx)
}

fn flo(base: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_flo"))
        .args(["--base-url", base])
        .args(args)
        .env_remove("FLO_TOKEN")
        .env_remove("FLO_BASE_URL")
        .output()
        .unwrap()
}

#[test]
fn renew_posts_only_the_address() {
    let (base, seen) = serve_once(202);
    let out = flo(&base, &["token", "renew", "--email", " grace@example.com "]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let seen = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(seen.request_line, "POST /token/renew HTTP/1.1");
    assert_eq!(seen.content_type.as_deref(), Some("application/json"));
    let body: serde_json::Value = serde_json::from_str(&seen.body).unwrap();
    assert_eq!(body, serde_json::json!({"email": "grace@example.com"}));
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("If this address already had a token"));
    assert!(stdout.contains("flo login"));
}

#[test]
fn renew_refuses_a_bad_address_without_any_request() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let out = flo(&base, &["token", "renew", "--email", "not-an-address"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("e-mail address")
    );
    assert!(listener.accept().is_err(), "no connection was made");
}

#[test]
fn renew_reports_rate_limiting() {
    let (base, seen) = serve_once(429);
    let out = flo(&base, &["token", "renew", "--email", "grace@example.com"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("too many requests")
    );
    seen.recv_timeout(Duration::from_secs(5)).unwrap();
}

#[test]
fn renew_never_sends_the_token() {
    // A stored or FLO_TOKEN token has nothing to do with renewal.
    let (base, seen) = serve_once(202);
    let out = Command::new(env!("CARGO_BIN_EXE_flo"))
        .args([
            "--base-url",
            &base,
            "token",
            "renew",
            "--email",
            "grace@example.com",
        ])
        .env("FLO_TOKEN", "secret-token-value")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!all.contains("secret-token-value"));
    let seen = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        seen.authorization, None,
        "no Authorization header on renewal"
    );
}
