//! Inline and fenced content from a model. Links remain text. A fence
//! still open at the end of a streaming reply already gets code styling.
use super::{Ink, Ink::*, Line, line, printable};

pub(super) fn render(text: &str, width: usize, out: &mut Vec<Line>) {
    let mut fence = None;
    for (n, raw) in text.split('\n').enumerate() {
        let marker = raw.trim_start();
        let symbol = if n == 0 { "● " } else { "  " };
        let mut prefix = line(symbol, Accent);
        if let Some(info) = marker
            .strip_prefix("~~~")
            .or_else(|| marker.strip_prefix("```"))
        {
            if fence.is_some() {
                fence = None;
                continue;
            }
            let language = info.trim();
            fence = Some(language);
            prefix.add("╭─ ", Quiet);
            prefix.add(
                if language.is_empty() {
                    "code"
                } else {
                    language
                },
                Muted,
            );
            out.push(prefix.clipped(width));
        } else if let Some(language) = fence {
            let code = raw.replace('\t', "    ");
            let row = highlight(&code, language);
            let rail = line("  │ ", Quiet);
            row.wrap(out, width, rail.clone(), rail, false);
        } else {
            let hashes = marker.bytes().take_while(|b| *b == b'#').count();
            let (body, ink) = if (1..=6).contains(&hashes) && marker[hashes..].starts_with(' ') {
                (marker[hashes + 1..].trim(), Strong)
            } else if let Some(item) = marker
                .strip_prefix("- ")
                .or_else(|| marker.strip_prefix("* "))
            {
                prefix.add("• ", Muted);
                (item, Body)
            } else if let Some(quote) = marker.strip_prefix("> ") {
                prefix.add("│ ", Quiet);
                (quote, Quiet)
            } else {
                (raw, Body)
            };
            let next = line(&" ".repeat(prefix.width()), Body);
            inline(body, ink).wrap(out, width, prefix, next, true);
        }
    }
}

pub(super) fn inline(mut text: &str, ink: Ink) -> Line {
    let mut row = Line::default();
    while !text.is_empty() {
        let delim = if text.starts_with("**") { "**" } else { "`" };
        if let Some(rest) = text.strip_prefix(delim)
            && let Some((inside, after)) = rest.split_once(delim)
            && !inside.is_empty()
        {
            row.add(inside, if delim == "**" { Strong } else { Muted });
            text = after;
        } else {
            let ch = text.chars().next().unwrap();
            row.0.push((printable(ch), ink));
            text = &text[ch.len_utf8()..];
        }
    }
    row
}

fn highlight(code: &str, language: &str) -> Line {
    if language == "diff" || language == "patch" {
        return line(
            code,
            match code.as_bytes().first() {
                Some(b'+') => Literal,
                Some(b'-') => Error,
                Some(b'@') => Muted,
                _ => Body,
            },
        );
    }
    let mut row = Line::default();
    let mut rest = code;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("//") || (c == '#' && !rest.starts_with("#[")) {
            row.add(rest, Quiet);
            break;
        }
        let (size, ink) = if matches!(c, '"' | '\'' | '`') {
            let mut escaped = false;
            let mut length = rest.len();
            for (at, ch) in rest.char_indices().skip(1) {
                if ch == c && !escaped {
                    length = at + ch.len_utf8();
                    break;
                }
                escaped = ch == '\\' && !escaped;
            }
            (length, Literal)
        } else if c.is_alphanumeric() || c == '_' {
            let n = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let tone = match &rest[..n] {
                "const" | "let" | "var" | "mut" | "if" | "else" | "return" | "match" | "use"
                | "import" | "fn" | "async" | "function" | "struct" | "enum" | "pub" | "def"
                | "class" | "for" | "while" | "impl" | "in" | "package" | "system" | "query"
                | "operation" | "require" | "from" | "func" | "export" | "await" | "type" => {
                    Keyword
                }
                "true" | "false" | "null" | "None" | "True" | "False" => Number,
                _ if c.is_ascii_digit() => Number,
                _ if rest[n..].starts_with('(') => Muted,
                _ => Body,
            };
            (n, tone)
        } else {
            (c.len_utf8(), Body)
        };
        row.add(&rest[..size], ink);
        rest = &rest[size..];
    }
    row
}
