//! A readable text view of any JSON value, for the token-gated CV routes.
//!
//! The shape of those answers may change, so nothing here depends on field
//! names: objects become labelled lines, lists become bullets. Every piece of
//! server text goes through `terminal_safe`.

use std::fmt::Write as _;

use serde_json::Value;

use crate::summary::terminal_safe;

/// `start_date` -> `Start date`.
fn label(key: &str) -> String {
    let words = terminal_safe(&key.replace('_', " "));
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn is_scalar(value: &Value) -> bool {
    !matches!(value, Value::Object(_) | Value::Array(_))
}

/// A scalar on one line.
fn scalar(value: &Value) -> String {
    match value {
        Value::String(s) => terminal_safe(s),
        Value::Null => "-".into(),
        other => terminal_safe(&other.to_string()),
    }
}

fn write_value(out: &mut String, value: &Value, indent: usize) {
    let pad = " ".repeat(indent);
    match value {
        Value::Object(map) => {
            // JSON-LD markers are for machines, not for this view.
            for (key, val) in map.iter().filter(|(k, _)| !k.starts_with('@')) {
                match val {
                    v if is_scalar(v) => {
                        let _ = writeln!(out, "{pad}{}: {}", label(key), scalar(v));
                    }
                    Value::Array(items) if items.iter().all(is_scalar) => {
                        let list: Vec<String> = items.iter().map(scalar).collect();
                        let _ = writeln!(out, "{pad}{}: {}", label(key), list.join(", "));
                    }
                    nested => {
                        let _ = writeln!(out, "{pad}{}", label(key));
                        write_value(out, nested, indent + 2);
                    }
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                if is_scalar(item) {
                    let _ = writeln!(out, "{pad}- {}", scalar(item));
                } else {
                    // The item's lines, with its first line marked as a bullet.
                    let mut inner = String::new();
                    write_value(&mut inner, item, indent + 2);
                    let marked = inner.replacen(&format!("{pad}  "), &format!("{pad}- "), 1);
                    out.push_str(&marked);
                }
            }
        }
        scalar_value => {
            let _ = writeln!(out, "{pad}{}", scalar(scalar_value));
        }
    }
}

pub fn render(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summary::is_unsafe_char;

    #[test]
    fn renders_nested_shapes_without_knowing_them() {
        let value: Value = serde_json::from_str(
            r#"{
                "@context": "https://schema.org",
                "title": "Engineer",
                "years": 10,
                "languages": ["Go", "Rust"],
                "experience": [
                    {"company": "Acme", "start_date": "2020", "stack": ["Go"]},
                    {"company": "Initech", "remote": true}
                ],
                "contact": null
            }"#,
        )
        .unwrap();
        let text = render(&value);
        let expected = [
            "Title: Engineer",
            "Years: 10",
            "Languages: Go, Rust",
            "Experience",
            "  - Company: Acme",
            "    Start date: 2020",
            "    Stack: Go",
            "  - Company: Initech",
            "    Remote: true",
            "Contact: -",
            "",
        ]
        .join("\n");
        assert_eq!(text, expected);
    }

    #[test]
    fn renders_a_top_level_list() {
        let value: Value = serde_json::from_str(r#"[{"name": "flo"}, "plain"]"#).unwrap();
        assert_eq!(render(&value), "- Name: flo\n- plain\n");
    }

    #[test]
    fn server_text_is_made_inert_in_keys_and_values() {
        let value: Value =
            serde_json::from_str(r#"{"k\u001b[2J": ["a\u009bb", {"x": "line\nbreak\u202e"}]}"#)
                .unwrap();
        let text = render(&value);
        let bad: Vec<char> = text
            .chars()
            .filter(|&c| c != '\n' && is_unsafe_char(c))
            .collect();
        assert!(bad.is_empty(), "unsafe characters left: {bad:?}");
        assert!(text.contains("line\u{FFFD}break\u{FFFD}"));
    }
}
