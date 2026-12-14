use crate::ast::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: Option<String>,
    pub span: Option<Span>,
    pub severity: Severity,
    pub message: String,
    pub note: Option<String>,
}

impl Diagnostic {
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            file: None,
            span: None,
            severity: Severity::Error,
            message: message.into(),
            note: None,
        }
    }

    pub fn from_compiler_message(raw: &str, default_file: Option<&str>) -> Self {
        if let Some((file, span, msg)) = parse_file_line_col_prefix(raw) {
            return Self {
                file: Some(file),
                span: Some(span),
                severity: Severity::Error,
                message: msg,
                note: None,
            };
        }
        if let Some((span, msg)) = parse_line_col_prefix(raw) {
            return Self {
                file: default_file.map(|s| s.to_string()),
                span: Some(span),
                severity: Severity::Error,
                message: msg,
                note: None,
            };
        }
        Self {
            file: default_file.map(|s| s.to_string()),
            span: None,
            severity: Severity::Error,
            message: raw.to_string(),
            note: None,
        }
    }

    pub fn warning_from_message(raw: &str, default_file: Option<&str>) -> Self {
        let mut d = Self::from_compiler_message(raw, default_file);
        d.severity = Severity::Warning;
        d
    }

    pub fn render(&self, source: Option<&str>) -> String {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let loc = match (&self.file, self.span) {
            (Some(f), Some(sp)) => format!("{f}:{}:{}", sp.line, sp.col),
            (None, Some(sp)) => format!("line {}, col {}", sp.line, sp.col),
            (Some(f), None) => f.clone(),
            (None, None) => String::new(),
        };

        let mut out = if loc.is_empty() {
            format!("{sev}: {}", self.message)
        } else {
            format!("{sev}[{loc}]: {}", self.message)
        };

        if let (Some(sp), Some(src)) = (self.span, source) {
            if sp.line > 0 {
                if let Some(src_line) = src.lines().nth(sp.line - 1) {
                    let line_str = sp.line.to_string();
                    let pad = " ".repeat(line_str.len());
                    let caret_pad = " ".repeat(sp.col.saturating_sub(1));
                    out.push_str(&format!(
                        "\n {pad} |\n {line_str} | {src_line}\n {pad} | {caret_pad}^"
                    ));
                }
            }
        }

        if let Some(note) = &self.note {
            out.push_str(&format!("\n  note: {note}"));
        }
        out
    }

    pub fn render_json(&self) -> String {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let file_json = match &self.file {
            Some(f) => format!("\"{}\"", escape_json(f)),
            None => "null".to_string(),
        };
        let (line_json, col_json) = match self.span {
            Some(sp) => (sp.line.to_string(), sp.col.to_string()),
            None => ("null".to_string(), "null".to_string()),
        };
        let note_json = match &self.note {
            Some(n) => format!("\"{}\"", escape_json(n)),
            None => "null".to_string(),
        };
        format!(
            "{{\"severity\":\"{sev}\",\"file\":{file_json},\"line\":{line_json},\"col\":{col_json},\"message\":\"{}\",\"note\":{note_json}}}",
            escape_json(&self.message)
        )
    }
}

fn parse_line_col_prefix(raw: &str) -> Option<(Span, String)> {
    let rest = raw.strip_prefix("line ")?;
    let (line_str, after_line) = rest.split_once(", col ")?;
    let (col_str, msg) = after_line.split_once(": ")?;
    let line = line_str.trim().parse::<usize>().ok()?;
    let col = col_str.trim().parse::<usize>().ok()?;
    Some((Span { line, col }, msg.to_string()))
}

fn parse_file_line_col_prefix(raw: &str) -> Option<(String, Span, String)> {
    let (head, msg) = raw.split_once(": ")?;
    let (file_and_line, col_str) = head.rsplit_once(':')?;
    let (file, line_str) = file_and_line.rsplit_once(':')?;
    let line = line_str.parse::<usize>().ok()?;
    let col = col_str.parse::<usize>().ok()?;
    if file.is_empty() {
        return None;
    }
    Some((file.to_string(), Span { line, col }, msg.to_string()))
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}
