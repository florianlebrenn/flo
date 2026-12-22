//! The public CV summary: parsing and text rendering.
//!
//! No network or file access here, so this module can be tested alone.
//! Every field is optional and unknown fields are kept, so the API can add
//! fields without breaking older versions of the CLI.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub struct Summary {
    pub title: Option<String>,
    #[serde(default)]
    pub domains: Vec<String>,
    /// Skills by category, in the order the API sends them.
    #[serde(default)]
    pub skills: serde_json::Map<String, Value>,
    pub years_experience: Option<u32>,
    #[serde(default)]
    pub highlights: Vec<String>,
    pub availability: Option<String>,
    /// Fields this version doesn't know, shown as is at the end.
    #[serde(flatten)]
    pub other: BTreeMap<String, Value>,
}

#[derive(Debug)]
pub enum ParseError {
    /// The body is not JSON, or not an object with the expected types.
    Invalid(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::Invalid(why) => write!(f, "unexpected response from the API: {why}"),
        }
    }
}

pub fn parse(body: &str) -> Result<Summary, ParseError> {
    serde_json::from_str(body).map_err(|e| ParseError::Invalid(e.to_string()))
}

/// Server text made inert for a terminal: every control character (C0 with
/// newlines, DEL, C1) and every bidi override or isolate becomes U+FFFD.
/// One character in, one character out, so widths stay right.
pub fn terminal_safe(text: &str) -> String {
    text.chars()
        .map(|c| if is_unsafe_char(c) { '\u{FFFD}' } else { c })
        .collect()
}

/// Characters that can drive a terminal or reorder what it shows.
///
/// Besides controls and bidi overrides, this covers invisible format characters
/// (zero-width, direction marks, line/paragraph separators, BOM, Unicode tags):
/// a person reading the terminal doesn't see them, an AI agent reading the
/// output does, so they could carry hidden text ("ASCII smuggling").
pub fn is_unsafe_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
                | '\u{FFF9}'..='\u{FFFB}'
                | '\u{E0000}'..='\u{E007F}'
        )
}

/// Category keys as the API sends them, with a readable label.
fn category_label(key: &str) -> String {
    match key {
        "languages" => "Languages".into(),
        "backend" => "Backend".into(),
        "frontend" => "Frontend".into(),
        "ia" => "AI".into(),
        "web" => "Web".into(),
        "ops" => "Ops".into(),
        "cloud" => "Cloud".into(),
        other => {
            let other = terminal_safe(other);
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        }
    }
}

/// A JSON value on one line: strings without quotes, lists joined by commas.
fn inline(value: &Value) -> String {
    match value {
        Value::String(s) => terminal_safe(s),
        Value::Array(items) => items.iter().map(inline).collect::<Vec<_>>().join(", "),
        Value::Null => String::new(),
        other => terminal_safe(&other.to_string()),
    }
}

pub fn render(summary: &Summary) -> String {
    let mut out = String::new();

    if let Some(title) = &summary.title {
        let title = terminal_safe(title);
        let _ = writeln!(out, "{title}");
        let _ = writeln!(out, "{}", "=".repeat(title.chars().count()));
    }
    if let Some(years) = summary.years_experience {
        let _ = writeln!(out, "Experience:   {years}+ years");
    }
    if let Some(availability) = &summary.availability {
        let _ = writeln!(out, "Availability: {}", terminal_safe(availability));
    }

    if !summary.domains.is_empty() {
        let _ = writeln!(out, "\nDomains");
        for domain in &summary.domains {
            let _ = writeln!(out, "  - {}", terminal_safe(domain));
        }
    }

    if !summary.skills.is_empty() {
        let _ = writeln!(out, "\nSkills");
        let labels: Vec<String> = summary.skills.keys().map(|k| category_label(k)).collect();
        let width = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        for (label, value) in labels.iter().zip(summary.skills.values()) {
            let _ = writeln!(out, "  {label:<width$}  {}", inline(value));
        }
    }

    if !summary.highlights.is_empty() {
        let _ = writeln!(out, "\nHighlights");
        for highlight in &summary.highlights {
            let _ = writeln!(out, "  - {}", terminal_safe(highlight));
        }
    }

    // JSON-LD markers are for machines, not for this view.
    let extra: Vec<_> = summary
        .other
        .iter()
        .filter(|(key, _)| !key.starts_with('@'))
        .collect();
    if !extra.is_empty() {
        let _ = writeln!(out, "\nOther");
        for (key, value) in extra {
            let _ = writeln!(out, "  {}: {}", category_label(key), inline(value));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../tests/fixtures/cv_summary.json");

    #[test]
    fn parses_the_live_shape() {
        let s = parse(SAMPLE).unwrap();
        assert_eq!(
            s.title.as_deref(),
            Some("Consultant ingénieur IA — Go / TypeScript / React")
        );
        assert_eq!(s.years_experience, Some(10));
        assert_eq!(s.domains.len(), 4);
        assert_eq!(s.skills.len(), 7);
        assert!(s.other.contains_key("@context"));
    }

    #[test]
    fn renders_every_section_in_api_order() {
        let text = render(&parse(SAMPLE).unwrap());
        assert!(text.starts_with("Consultant ingénieur IA — Go / TypeScript / React\n=="));
        assert!(text.contains("Experience:   10+ years"));
        assert!(text.contains("  - MLOps & Intelligence Artificielle"));
        assert!(text.contains("Ops        Docker, Kubernetes / Helm"));
        let languages = text.find("Languages").unwrap();
        let cloud = text.find("Cloud    ").unwrap();
        assert!(languages < cloud, "categories keep the API's order");
        assert!(!text.contains("schema.org"), "JSON-LD markers are hidden");
        assert!(!text.contains("Other"));
    }

    #[test]
    fn tolerates_missing_and_new_fields() {
        let s = parse(r#"{"title": "T", "training": {"hours": 150}, "remote": true}"#).unwrap();
        let text = render(&s);
        assert!(text.contains("Other"));
        assert!(text.contains("  Training: {\"hours\":150}"));
        assert!(text.contains("  Remote: true"));
        assert!(!text.contains("Skills"));
    }

    /// Security audit run-1: escape sequences sent by the server must not
    /// reach the terminal, in values, keys or unknown fields.
    #[test]
    fn neutralizes_terminal_control_sequences() {
        let body = r#"{
            "title": "T\u001b]0;spoofed\u0007",
            "availability": "now\rlater",
            "domains": ["a\u009b2J"],
            "skills": {"k\u001b[31m": ["x\u202ey"]},
            "highlights": ["\u001b[2J\u001b[Hfake", "line\nbreak"],
            "new\u001b": {"nested": "\u007f"}
        }"#;
        let text = render(&parse(body).unwrap());
        let bad: Vec<char> = text
            .chars()
            .filter(|&c| c != '\n' && is_unsafe_char(c))
            .collect();
        assert!(bad.is_empty(), "unsafe characters left: {bad:?}");
        assert!(text.contains("T\u{FFFD}]0;spoofed\u{FFFD}"));
        assert!(
            text.contains("  - line\u{FFFD}break\n"),
            "a field can't add lines"
        );
        // Same length in, same length out: the underline still fits the title.
        assert!(text.contains(&format!("\n{}\n", "=".repeat(13))));
    }

    /// Security audit run-2: invisible characters are made visible too.
    #[test]
    fn neutralizes_invisible_characters() {
        for c in [
            '\u{200B}',
            '\u{200E}',
            '\u{2028}',
            '\u{2060}',
            '\u{FEFF}',
            '\u{E0041}',
            '\u{061C}',
        ] {
            assert!(is_unsafe_char(c), "{:?}", c);
            assert_eq!(terminal_safe(&format!("a{c}b")), "a\u{FFFD}b");
        }
        for c in ['a', 'é', '€', '中', '🙂', ' '] {
            assert!(!is_unsafe_char(c), "{:?}", c);
        }
    }

    #[test]
    fn rejects_non_objects_and_wrong_types() {
        assert!(parse("[]").is_err());
        assert!(parse("<html>").is_err());
        assert!(parse(r#"{"years_experience": "ten"}"#).is_err());
    }
}
