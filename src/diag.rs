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
    pub code: Option<&'static str>,
    pub file: Option<String>,
    pub span: Option<Span>,
    pub severity: Severity,
    pub message: String,
    pub note: Option<String>,
}

impl Diagnostic {
    pub fn error(message: impl Into<String>) -> Self {
        let msg = message.into();
        let code = classify_code(Severity::Error, &msg);
        Self {
            code,
            file: None,
            span: None,
            severity: Severity::Error,
            message: msg,
            note: None,
        }
    }

    pub fn from_compiler_message(raw: &str, default_file: Option<&str>) -> Self {
        let cleaned = demangle_internal_names(raw);
        let raw = cleaned.as_str();
        if let Some((file, span, msg)) = parse_file_line_col_prefix(raw) {
            let code = classify_code(Severity::Error, &msg);
            return Self {
                code,
                file: Some(file),
                span: Some(span),
                severity: Severity::Error,
                message: msg,
                note: None,
            };
        }
        if let Some((span, msg)) = parse_line_col_prefix(raw) {
            let code = classify_code(Severity::Error, &msg);
            return Self {
                code,
                file: default_file.map(|s| s.to_string()),
                span: Some(span),
                severity: Severity::Error,
                message: msg,
                note: None,
            };
        }
        let code = classify_code(Severity::Error, raw);
        Self {
            code,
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
        d.code = classify_code(Severity::Warning, &d.message);
        d
    }

    pub fn render(&self, source: Option<&str>) -> String {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let code_tag = match &self.code {
            Some(c) => format!("[{c}]"),
            None => String::new(),
        };
        let loc = match (&self.file, self.span) {
            (Some(f), Some(sp)) => format!("{f}:{}:{}", sp.line, sp.col),
            (None, Some(sp)) => format!("line {}, col {}", sp.line, sp.col),
            (Some(f), None) => f.clone(),
            (None, None) => String::new(),
        };

        let mut out = if loc.is_empty() {
            format!("{sev}{code_tag}: {}", self.message)
        } else {
            format!("{sev}{code_tag}[{loc}]: {}", self.message)
        };

        if let (Some(sp), Some(src)) = (self.span, source)
            && sp.line > 0
            && let Some(src_line) = src.lines().nth(sp.line - 1)
        {
            let line_str = sp.line.to_string();
            let pad = " ".repeat(line_str.len());
            let start_col = sp.col.saturating_sub(1).min(src_line.len());
            let caret_pad = " ".repeat(start_col);
            let underline_len = token_underline_len(src_line, start_col);
            let carets = "^".repeat(underline_len);
            out.push_str(&format!(
                "\n {pad} |\n {line_str} | {src_line}\n {pad} | {caret_pad}{carets}"
            ));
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
        let code_json = match &self.code {
            Some(c) => format!("\"{}\"", escape_json(c)),
            None => "null".to_string(),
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
            "{{\"severity\":\"{sev}\",\"code\":{code_json},\"file\":{file_json},\"line\":{line_json},\"col\":{col_json},\"message\":\"{}\",\"note\":{note_json}}}",
            escape_json(&self.message)
        )
    }
}

/// Classify a compiler error/warning message into a stable Noor diagnostic code.
pub fn classify_code(severity: Severity, msg: &str) -> Option<&'static str> {
    if severity == Severity::Warning {
        if msg.contains("unused") {
            return Some("W0101");
        }
        return Some("W0100");
    }
    if msg.contains("type mismatch")
        || msg.contains("expected type")
        || msg.contains("cannot assign")
        || msg.contains("immutable")
        || msg.contains("argument for '")
        || msg.contains("argument(s), found ")
    {
        return Some("E0206");
    }
    if msg.contains("expected ") || msg.contains("unexpected token") || msg.contains("unterminated") {
        return Some("E0101");
    }
    if msg.contains("undefined variable") {
        return Some("E0201");
    }
    if msg.contains("undefined function") || msg.contains("has no function") {
        return Some("E0202");
    }
    if msg.contains("unknown type") || msg.contains("unknown struct") || msg.contains("unknown enum") {
        return Some("E0203");
    }
    if msg.contains("has no field") {
        return Some("E0204");
    }
    if msg.contains("has no method") {
        return Some("E0205");
    }
    if msg.contains("does not implement trait")
        || msg.contains("impl of trait")
        || msg.contains("unknown trait")
    {
        return Some("E0207");
    }
    if msg.contains("non-exhaustive") {
        return Some("E0208");
    }
    if msg.contains("type mismatch")
        || msg.contains("expected type")
        || msg.contains("cannot assign")
        || msg.contains("immutable")
    {
        return Some("E0206");
    }
    if msg.contains("moved")
        || msg.contains("cannot move")
        || msg.contains("is `move`")
        || msg.contains("is `mut`")
        || msg.contains("non-Send")
        || msg.contains("non-Sync")
        || msg.contains("borrow")
        || msg.contains("aliasing")
        || msg.contains("ownership")
    {
        return Some("E0301");
    }
    if msg.contains("failed to import") || msg.contains("Could not resolve module") {
        return Some("E0401");
    }
    if msg.contains("missing entry point") {
        return Some("E0501");
    }
    None
}

/// Compute Levenshtein edit distance between two strings.
pub fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
            curr[j] = (prev[j] + 1)
                .min(curr[j - 1] + 1)
                .min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

/// Find the closest identifier suggestion for a misspelled symbol, if within a tight edit threshold.
pub fn closest_match<'a>(
    needle: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    if needle.is_empty() {
        return None;
    }
    let needle_lower = needle.to_ascii_lowercase();
    let max_dist = match needle.len() {
        0..=2 => 1,
        3..=6 => 2,
        _ => 3,
    };

    let mut best: Option<(&'a str, usize, usize)> = None;
    for cand in candidates {
        if cand.is_empty() || cand == needle {
            continue;
        }
        // Quick length-difference filter.
        if needle.len().abs_diff(cand.len()) > max_dist {
            continue;
        }
        let cand_lower = cand.to_ascii_lowercase();
        let ci_dist = levenshtein(&needle_lower, &cand_lower);
        if ci_dist > max_dist {
            continue;
        }
        // Avoid noisy suggestions when the edit distance is as large as the whole short name.
        if ci_dist >= needle.len() && needle_lower != cand_lower {
            continue;
        }
        let exact_dist = levenshtein(needle, cand);
        let better = match best {
            None => true,
            Some((b_cand, b_ci, b_exact)) => {
                (ci_dist, exact_dist, cand) < (b_ci, b_exact, b_cand)
            }
        };
        if better {
            best = Some((cand, ci_dist, exact_dist));
        }
    }
    best.map(|(c, _, _)| c)
}

/// Append `; did you mean '...'?` when a close suggestion exists.
pub fn with_suggestion(base: String, suggestion: Option<&str>) -> String {
    match suggestion {
        Some(s) => format!("{base}; did you mean '{s}'?"),
        None => base,
    }
}

fn token_underline_len(line: &str, start_col: usize) -> usize {
    if start_col >= line.len() {
        return 1;
    }
    let rest = &line[start_col..];
    let ident_len = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .count();
    ident_len.max(1)
}

fn parse_line_col_prefix(raw: &str) -> Option<(Span, String)> {
    let rest = raw.strip_prefix("line ")?;
    let (line_str, after_line) = rest.split_once(", col ")?;
    let (col_str, msg) = after_line.split_once(": ")?;
    let line = line_str.trim().parse::<usize>().ok()?;
    let col = col_str.trim().parse::<usize>().ok()?;
    Some((Span { line, col }, msg.to_string()))
}

fn demangle_internal_names(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if s[i..].starts_with("__noor_m") {
            let mut j = i + "__noor_m".len();
            let digit_start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > digit_start && j < bytes.len() && bytes[j] == b'_' {
                i = j + 1;
                continue;
            }
        }
        let Some(ch) = s[i..].chars().next() else { break; };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn parse_file_line_col_prefix(raw: &str) -> Option<(String, Span, String)> {
    let (head, rest) = raw.split_once(": ")?;
    // Form 1: `<file>: line <L>, col <C>: <msg>`
    if let Some((span, msg)) = parse_line_col_prefix(rest)
        && !head.is_empty()
        && !head.contains(' ')
    {
        return Some((head.to_string(), span, msg));
    }
    // Form 2: `<file>:<L>:<C>: <msg>`
    let (file_and_line, col_str) = head.rsplit_once(':')?;
    let (file, line_str) = file_and_line.rsplit_once(':')?;
    let line = line_str.parse::<usize>().ok()?;
    let col = col_str.parse::<usize>().ok()?;
    if file.is_empty() {
        return None;
    }
    Some((file.to_string(), Span { line, col }, rest.to_string()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_match_finds_typos_and_case_mismatches() {
        assert_eq!(
            closest_match("countr", ["counter", "total", "limit"]),
            Some("counter")
        );
        assert_eq!(closest_match("int", ["Int", "Float", "Bool"]), Some("Int"));
        assert_eq!(closest_match("xyzzy", ["counter", "total"]), None);
    }

    #[test]
    fn diagnostic_renders_code_and_token_underline() {
        let diag = Diagnostic::from_compiler_message(
            "main.noor:2:12: undefined variable 'countr'; did you mean 'counter'?",
            None,
        );
        assert_eq!(diag.code, Some("E0201"));
        let rendered = diag.render(Some("fun main() {\n    return countr;\n}"));
        assert!(rendered.contains("error[E0201][main.noor:2:12]"));
        assert!(rendered.contains("^^^^^^"));
        let json = diag.render_json();
        assert!(json.contains("\"code\":\"E0201\""));
    }
}
