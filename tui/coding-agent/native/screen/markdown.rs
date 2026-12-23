//! Inline and fenced content from a model. Links remain text. A fence
//! still open at the end of a streaming reply already gets code styling.
use super::{Ink, Ink::*, Line, line};

pub(super) enum Paragraph<'a> {
    Fence,
    Code(&'a str),
    Heading,
    Bullet,
    Quote,
    Text,
}

/// Keep semantic blocks intact until the renderer measures them.
pub(super) fn paragraphs(text: &str) -> impl Iterator<Item = (Paragraph<'_>, &str)> {
    let mut fence = None;
    text.split('\n').filter_map(move |raw| {
        let marker = raw.trim_start();
        if let Some(info) = marker
            .strip_prefix("~~~")
            .or_else(|| marker.strip_prefix("```"))
        {
            if fence.take().is_some() {
                return None;
            }
            let language = info.trim();
            fence = Some(language);
            Some((
                Paragraph::Fence,
                if language.is_empty() {
                    "code"
                } else {
                    language
                },
            ))
        } else if let Some(language) = fence {
            Some((Paragraph::Code(language), raw))
        } else {
            let hashes = marker.bytes().take_while(|b| *b == b'#').count();
            Some(
                if (1..=6).contains(&hashes) && marker[hashes..].starts_with(' ') {
                    (Paragraph::Heading, marker[hashes + 1..].trim())
                } else if let Some(item) = marker
                    .strip_prefix("- ")
                    .or_else(|| marker.strip_prefix("* "))
                {
                    (Paragraph::Bullet, item)
                } else if let Some(quote) = marker.strip_prefix("> ") {
                    (Paragraph::Quote, quote)
                } else {
                    (Paragraph::Text, raw)
                },
            )
        }
    })
}

pub(super) fn render(text: &str, width: usize, out: &mut Vec<Line>) {
    for (n, (kind, body)) in paragraphs(text).enumerate() {
        let mut prefix = line(if n == 0 { "● " } else { "  " }, Accent);
        match kind {
            Paragraph::Fence => {
                prefix.add("╭─ ", Quiet);
                prefix.add(body, Muted);
                out.push(prefix.clipped(width));
            }
            Paragraph::Code(language) => {
                let rail = line("  │ ", Quiet);
                cells(highlight(&body.replace('\t', "    "), language)).wrap(
                    out,
                    width,
                    rail.clone(),
                    rail,
                    false,
                );
            }
            _ => {
                let ink = match kind {
                    Paragraph::Heading => Strong,
                    Paragraph::Bullet => {
                        prefix.add("• ", Muted);
                        Body
                    }
                    Paragraph::Quote => {
                        prefix.add("│ ", Quiet);
                        Quiet
                    }
                    _ => Body,
                };
                let next = line(&" ".repeat(prefix.width()), Body);
                inline(body, ink).wrap(out, width, prefix, next, true);
            }
        }
    }
}

pub(super) fn inline(text: &str, ink: Ink) -> Line {
    cells(spans(text, ink))
}

fn cells(spans: Vec<(&str, Ink)>) -> Line {
    let mut row = Line::default();
    for (text, ink) in spans {
        row.add(text, ink);
    }
    row
}

pub(super) fn spans(mut text: &str, ink: Ink) -> Vec<(&str, Ink)> {
    let mut row = Vec::new();
    while !text.is_empty() {
        let delim = if text.starts_with("**") { "**" } else { "`" };
        if let Some(rest) = text.strip_prefix(delim)
            && let Some((inside, after)) = rest.split_once(delim)
            && !inside.is_empty()
        {
            row.push((inside, if delim == "**" { Strong } else { Muted }));
            text = after;
        } else {
            let first = text.chars().next().unwrap().len_utf8();
            let next = text[first..]
                .find(['*', '`'])
                .map_or(text.len(), |i| i + first);
            row.push((&text[..next], ink));
            text = &text[next..];
        }
    }
    row
}

pub(super) fn highlight<'a>(code: &'a str, language: &str) -> Vec<(&'a str, Ink)> {
    if language == "diff" || language == "patch" {
        return vec![(
            code,
            match code.as_bytes().first() {
                Some(b'+') => Literal,
                Some(b'-') => Error,
                Some(b'@') => Muted,
                _ => Body,
            },
        )];
    }
    let mut row = Vec::new();
    let mut rest = code;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("//") || (c == '#' && !rest.starts_with("#[")) {
            row.push((rest, Quiet));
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
        row.push((&rest[..size], ink));
        rest = &rest[size..];
    }
    row
}
