//! Comment-preserving, zero-config formatter for Noor (`noor fmt`).

use crate::{lexer, parser};

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokKind {
    Newline,
    LineComment,
    BlockComment,
    RawString,
    StringLit,
    Word,
    Number,
    Punct,
    GenericOpen,
    GenericClose,
}

#[derive(Debug, Clone)]
struct FmtTok {
    kind: TokKind,
    text: String,
}

/// Format a Noor source string according to canonical Noor style.
///
/// Validates that the source parses cleanly first so invalid syntax is never
/// silently mangled, preserves all comments and literals verbatim, and is
/// guaranteed idempotent (`format_source(&format_source(s)?)? == format_source(s)?`).
pub fn format_source(src: &str) -> Result<String, String> {
    // Ensure valid Noor syntax before formatting.
    let tokens = lexer::tokenize(src)?;
    let _ = parser::parse(tokens)?;

    let mut toks = scan_lossless(src);
    mark_generic_angles(&mut toks);

    // Split into logical lines (preserving RawString / BlockComment internal newlines).
    let mut lines: Vec<Vec<FmtTok>> = Vec::new();
    let mut cur: Vec<FmtTok> = Vec::new();
    for tok in toks {
        if tok.kind == TokKind::Newline {
            lines.push(cur);
            cur = Vec::new();
        } else {
            cur.push(tok);
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }

    // Trim leading and trailing blank lines.
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }

    let mut out = String::with_capacity(src.len() + 64);
    // Stack of open delimiters across lines: `true` means that opener added +1 visual indent.
    let mut delim_stack: Vec<bool> = Vec::new();
    let mut indent: usize = 0;
    let mut prev_blank = false;

    for line in &lines {
        if line.is_empty() {
            if !prev_blank {
                out.push('\n');
                prev_blank = true;
            }
            continue;
        }
        prev_blank = false;

        // Pop leading closing delimiters before emitting this line so `})` dedents once.
        let mut leading_count = 0usize;
        for t in line {
            if t.kind == TokKind::Punct && matches!(t.text.as_str(), "}" | ")" | "]") {
                leading_count += 1;
                if delim_stack.pop() == Some(true) {
                    indent = indent.saturating_sub(1);
                }
            } else {
                break;
            }
        }

        let is_continuation = line.first().is_some_and(|t| {
            t.kind == TokKind::Punct
                && matches!(t.text.as_str(), "." | "&&" | "||" | "??")
        });
        let eff_indent = if is_continuation { indent + 1 } else { indent };

        for _ in 0..eff_indent {
            out.push_str("    ");
        }
        emit_line(line, &mut out);
        out.push('\n');

        // Process remaining delimiters on this line, capping net indent increase to +1 per line.
        let mut opened_this_line: Vec<usize> = Vec::new();
        for t in &line[leading_count..] {
            if t.kind == TokKind::Punct {
                match t.text.as_str() {
                    "{" | "(" | "[" => {
                        opened_this_line.push(delim_stack.len());
                        delim_stack.push(false);
                    }
                    "}" | ")" | "]" => {
                        if opened_this_line.pop().is_some() {
                            delim_stack.pop();
                        } else if delim_stack.pop() == Some(true) {
                            indent = indent.saturating_sub(1);
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(&first_open_idx) = opened_this_line.first() {
            delim_stack[first_open_idx] = true;
            indent += 1;
        }
    }

    Ok(out)
}

fn scan_lossless(src: &str) -> Vec<FmtTok> {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    let mut out = Vec::new();

    while i < n {
        let b = bytes[i];
        match b {
            b'\r' => {
                if i + 1 < n && bytes[i + 1] == b'\n' {
                    i += 2;
                } else {
                    i += 1;
                }
                out.push(FmtTok {
                    kind: TokKind::Newline,
                    text: "\n".to_string(),
                });
            }
            b'\n' => {
                i += 1;
                out.push(FmtTok {
                    kind: TokKind::Newline,
                    text: "\n".to_string(),
                });
            }
            b' ' | b'\t' => {
                i += 1;
            }
            b'/' if i + 1 < n && bytes[i + 1] == b'/' => {
                let start = i;
                while i < n && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
                let text = src[start..i].trim_end().to_string();
                out.push(FmtTok {
                    kind: TokKind::LineComment,
                    text,
                });
            }
            b'/' if i + 1 < n && bytes[i + 1] == b'*' => {
                let start = i;
                i += 2;
                while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                if i + 1 < n {
                    i += 2;
                } else {
                    i = n;
                }
                out.push(FmtTok {
                    kind: TokKind::BlockComment,
                    text: src[start..i].to_string(),
                });
            }
            b'`' => {
                let start = i;
                i += 1;
                while i < n && bytes[i] != b'`' {
                    i += 1;
                }
                if i < n {
                    i += 1;
                }
                out.push(FmtTok {
                    kind: TokKind::RawString,
                    text: src[start..i].to_string(),
                });
            }
            b'"' => {
                let start = i;
                i = scan_string_literal(bytes, i);
                out.push(FmtTok {
                    kind: TokKind::StringLit,
                    text: src[start..i].to_string(),
                });
            }
            b'0'..=b'9' => {
                let start = i;
                if b == b'0'
                    && i + 1 < n
                    && matches!(bytes[i + 1], b'x' | b'X' | b'b' | b'B' | b'o' | b'O')
                {
                    i += 2;
                    while i < n && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
                        i += 1;
                    }
                } else {
                    while i < n && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                        i += 1;
                    }
                    if i + 1 < n && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                        i += 1;
                        while i < n && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                            i += 1;
                        }
                    }
                    if i < n && matches!(bytes[i], b'e' | b'E') {
                        i += 1;
                        if i < n && matches!(bytes[i], b'+' | b'-') {
                            i += 1;
                        }
                        while i < n && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                            i += 1;
                        }
                    }
                }
                out.push(FmtTok {
                    kind: TokKind::Number,
                    text: src[start..i].to_string(),
                });
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                out.push(FmtTok {
                    kind: TokKind::Word,
                    text: src[start..i].to_string(),
                });
            }
            _ => {
                let start = i;
                let rest = &src[i..];
                let len = if rest.starts_with("<<=") || rest.starts_with(">>=") {
                    3
                } else if rest.starts_with("==")
                    || rest.starts_with("!=")
                    || rest.starts_with("<=")
                    || rest.starts_with(">=")
                    || rest.starts_with("&&")
                    || rest.starts_with("||")
                    || rest.starts_with("??")
                    || rest.starts_with("..")
                    || rest.starts_with("<<")
                    || rest.starts_with(">>")
                    || rest.starts_with("+=")
                    || rest.starts_with("-=")
                    || rest.starts_with("*=")
                    || rest.starts_with("/=")
                    || rest.starts_with("%=")
                    || rest.starts_with("&=")
                    || rest.starts_with("|=")
                    || rest.starts_with("^=")
                    || rest.starts_with("=>")
                    || rest.starts_with("->")
                {
                    2
                } else {
                    1
                };
                i += len;
                out.push(FmtTok {
                    kind: TokKind::Punct,
                    text: src[start..i].to_string(),
                });
            }
        }
    }

    out
}

/// Scans a double-quoted string literal including nested `{ ... }` interpolation
/// expressions that may themselves contain inner `"..."` strings or braces.
fn scan_string_literal(bytes: &[u8], start: usize) -> usize {
    let n = bytes.len();
    let mut i = start + 1;
    while i < n {
        match bytes[i] {
            b'\\' => {
                i = (i + 2).min(n);
            }
            b'"' => {
                return i + 1;
            }
            b'{' => {
                if i + 1 < n && bytes[i + 1] == b'{' {
                    i += 2; // escaped `{{`
                } else {
                    i += 1;
                    let mut depth = 1usize;
                    while i < n && depth > 0 {
                        match bytes[i] {
                            b'"' => i = scan_string_literal(bytes, i),
                            b'`' => {
                                i += 1;
                                while i < n && bytes[i] != b'`' {
                                    i += 1;
                                }
                                if i < n {
                                    i += 1;
                                }
                            }
                            b'{' => {
                                depth += 1;
                                i += 1;
                            }
                            b'}' => {
                                depth -= 1;
                                i += 1;
                            }
                            _ => i += 1,
                        }
                    }
                }
            }
            _ => i += 1,
        }
    }
    n
}

/// Marks `<` and `>` that form generic parameter/argument lists (`List<Int>`,
/// `Result<Option<Int>, String>`, `fun foo<T: Copy>(...)`) as `GenericOpen` /
/// `GenericClose` (splitting `>>` when closing nested generics).
fn mark_generic_angles(toks: &mut Vec<FmtTok>) {
    let mut i = 0;
    while i < toks.len() {
        if toks[i].kind == TokKind::Punct
            && toks[i].text == "<"
            && i > 0
            && toks[i - 1].kind == TokKind::Word
            && !is_non_generic_prev_keyword(&toks[i - 1].text)
            && let Some(close_idx) = find_matching_generic_close(toks, i)
        {
            toks[i].kind = TokKind::GenericOpen;
            if toks[close_idx].text == ">>" {
                toks[close_idx].text = ">".to_string();
                toks[close_idx].kind = TokKind::GenericClose;
                toks.insert(
                    close_idx + 1,
                    FmtTok {
                        kind: TokKind::GenericClose,
                        text: ">".to_string(),
                    },
                );
            } else {
                toks[close_idx].kind = TokKind::GenericClose;
            }
            // Also mark any nested `<` inside the range by letting the outer loop continue at i + 1.
        }
        i += 1;
    }
}

fn is_non_generic_prev_keyword(w: &str) -> bool {
    matches!(
        w,
        "if" | "else"
            | "while"
            | "for"
            | "match"
            | "case"
            | "return"
            | "let"
            | "mut"
            | "const"
            | "in"
            | "move"
            | "as"
            | "wait"
            | "true"
            | "false"
    )
}

fn find_matching_generic_close(toks: &[FmtTok], open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut j = open_idx;
    while j < toks.len() {
        let t = &toks[j];
        match t.kind {
            TokKind::Word => {
                if matches!(
                    t.text.as_str(),
                    "let" | "mut" | "return" | "if" | "while" | "for" | "match" | "case"
                ) {
                    return None;
                }
            }
            TokKind::Punct => match t.text.as_str() {
                "<" => depth += 1,
                ">" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(j);
                    }
                }
                ">>" => {
                    if depth <= 2 {
                        return Some(j);
                    }
                    depth -= 2;
                }
                "," | ":" | "+" | "(" | ")" | "." => {}
                _ => return None,
            },
            TokKind::GenericOpen => depth += 1,
            TokKind::GenericClose => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(j);
                }
            }
            TokKind::Newline => {}
            _ => return None,
        }
        j += 1;
    }
    None
}

fn emit_line(line: &[FmtTok], out: &mut String) {
    for (idx, tok) in line.iter().enumerate() {
        if idx > 0 {
            let prev = &line[idx - 1];
            let prev_prev = if idx >= 2 { Some(&line[idx - 2]) } else { None };
            if needs_space(prev_prev, prev, tok) {
                out.push(' ');
            }
        }
        out.push_str(&tok.text);
    }
}

fn is_unary_minus_context(prev: Option<&FmtTok>) -> bool {
    let Some(p) = prev else {
        return true;
    };
    match p.kind {
        TokKind::Punct => matches!(
            p.text.as_str(),
            "(" | "["
                | "{"
                | ","
                | ":"
                | ";"
                | "="
                | "+="
                | "-="
                | "*="
                | "/="
                | "%="
                | "&="
                | "|="
                | "^="
                | "<<="
                | ">>="
                | "=="
                | "!="
                | "<"
                | "<="
                | ">"
                | ">="
                | "&&"
                | "||"
                | "??"
                | "+"
                | "-"
                | "*"
                | "/"
                | "%"
                | "&"
                | "|"
                | "^"
                | "<<"
                | ">>"
                | ".."
                | "=>"
                | "->"
        ),
        TokKind::Word => matches!(
            p.text.as_str(),
            "return" | "if" | "while" | "case" | "in" | "move" | "as" | "wait"
        ),
        _ => false,
    }
}

fn needs_space(prev_prev: Option<&FmtTok>, prev: &FmtTok, cur: &FmtTok) -> bool {
    // Always separate inline comments with a single space.
    if matches!(cur.kind, TokKind::LineComment | TokKind::BlockComment)
        || matches!(prev.kind, TokKind::BlockComment)
    {
        return true;
    }

    // Never put spaces around `.`, `..`, generic `<`/`>`, or before `,`, `;`, `:`, `?`, `)`, `]`.
    if cur.kind == TokKind::GenericOpen || cur.kind == TokKind::GenericClose {
        return false;
    }
    if prev.kind == TokKind::GenericOpen {
        return false;
    }
    if prev.kind == TokKind::GenericClose {
        if cur.kind == TokKind::Punct
            && matches!(cur.text.as_str(), "(" | "[" | "." | "," | ";" | ":" | ")" | "]" | "?")
        {
            return false;
        }
        return true;
    }

    if prev.kind == TokKind::Punct && matches!(prev.text.as_str(), "." | ".." | "(" | "[" | "!" | "~") {
        return false;
    }
    if cur.kind == TokKind::Punct
        && matches!(cur.text.as_str(), "." | ".." | "," | ";" | ":" | "?" | ")" | "]")
    {
        return false;
    }

    // Unary `-`: no space between `-` and its operand.
    if prev.kind == TokKind::Punct && prev.text == "-" && is_unary_minus_context(prev_prev) {
        return false;
    }

    // Empty `{}` has no space inside.
    if prev.kind == TokKind::Punct && prev.text == "{" && cur.kind == TokKind::Punct && cur.text == "}" {
        return false;
    }

    // `(` after function/variant names or `fun(...)` has no space; after control-flow keywords has a space.
    if cur.kind == TokKind::Punct && cur.text == "(" {
        if prev.kind == TokKind::Word {
            return matches!(
                prev.text.as_str(),
                "if" | "while" | "for" | "match" | "case" | "return" | "in" | "move" | "as" | "wait"
            );
        }
        if prev.kind == TokKind::Punct && matches!(prev.text.as_str(), "(" | "[" | "!" | "~") {
            return false;
        }
        if prev.kind == TokKind::Punct && prev.text == "-" && is_unary_minus_context(prev_prev) {
            return false;
        }
        return true;
    }

    // `[` for indexing (`a[i]`) has no space; `[` as list literal after `=`, `,`, `return`, etc. has a space.
    if cur.kind == TokKind::Punct && cur.text == "[" {
        if prev.kind == TokKind::Word {
            return matches!(
                prev.text.as_str(),
                "return" | "if" | "while" | "for" | "match" | "case" | "in" | "move" | "let" | "mut"
            );
        }
        if prev.kind == TokKind::Punct && matches!(prev.text.as_str(), ")" | "]" | "(" | "[") {
            return false;
        }
        return true;
    }

    // `{` has a space before it except after `(`, `[`, `{`.
    if cur.kind == TokKind::Punct && cur.text == "{" {
        if prev.kind == TokKind::Punct && matches!(prev.text.as_str(), "(" | "[" | "{") {
            return false;
        }
        return true;
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_preserves_comments_raw_strings_and_is_idempotent() {
        let ugly = r#"
// Top comment
import "std/json";

const  MAX  =  0xFF;

struct User{
id:Int,
name:String, // inline comment
}

fun demo(in u:User,n:Int) Result<Option<Int>,String>{
let raw = `{"keep":   true,
  "indent":  123}`;
let msg = "hi {u.name}";
if n<0||n>=10{
return Err("bad");
}
let x = -n + 1;
for i in 0..n{
let _ = i;
}
return Ok(Some(x));
}
"#;
        let formatted = format_source(ugly).expect("format_source");
        let expected = r#"// Top comment
import "std/json";

const MAX = 0xFF;

struct User {
    id: Int,
    name: String, // inline comment
}

fun demo(in u: User, n: Int) Result<Option<Int>, String> {
    let raw = `{"keep":   true,
  "indent":  123}`;
    let msg = "hi {u.name}";
    if n < 0 || n >= 10 {
        return Err("bad");
    }
    let x = -n + 1;
    for i in 0..n {
        let _ = i;
    }
    return Ok(Some(x));
}
"#;
        assert_eq!(formatted, expected);
        // Must be strictly idempotent.
        let formatted_again = format_source(&formatted).expect("second format");
        assert_eq!(formatted_again, formatted);
    }

    #[test]
    fn formats_all_std_and_example_files_idempotently() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut count = 0usize;
        for dir in ["std", "examples"] {
            for entry in std::fs::read_dir(root.join(dir)).expect("read_dir") {
                let path = entry.expect("dir entry").path();
                if path.extension().and_then(|e| e.to_str()) == Some("noor") {
                    let src = std::fs::read_to_string(&path).expect("read .noor");
                    let once = format_source(&src)
                        .unwrap_or_else(|e| panic!("format_source failed on {}: {e}", path.display()));
                    let twice = format_source(&once)
                        .unwrap_or_else(|e| panic!("second format failed on {}: {e}", path.display()));
                    assert_eq!(once, twice, "formatter not idempotent on {}", path.display());
                    count += 1;
                }
            }
        }
        assert!(count >= 25, "expected at least 25 .noor files, checked {count}");
    }
}
