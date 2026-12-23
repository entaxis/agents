//! The structure of a text file, one row per item. No parser runs here: a file
//! may be half written, and its outline has to hold all the same. The scanner
//! first blanks out comments and strings. Then it looks for declarations at the
//! start of a statement and pairs brackets. In a file whose brackets do not
//! match, the indentation says where an item ends.
use super::{MAX_OUTPUT, Result, list};
use agents_runtime::native::protocol::{READ_LINES, outlined};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Markdown,
    Spec,
    /// The forms of `spec 0.1`: a line ends a member, `#` starts a comment.
    Page,
    Rust,
    Go,
    Script,
    Python,
    Yaml,
    Json,
    Toml,
}
use Format::*;

/// Lines count from zero here. A row counts them from 1, like the first line of
/// a read. `last` belongs to the item.
struct Item {
    first: usize,
    last: usize,
    depth: usize,
    text: String,
}

/// In the scanned copy, the bytes of a string on its first line and on others.
const STRING: u8 = b'"';
const INSIDE: u8 = 1;
/// Items inside more items than this are left out.
const LEVELS: usize = 8;
/// A signature is read this far, and a row shows this much of it.
const SIGNATURE: usize = 4096;
const WIDE: usize = 160;
const NARROW: usize = 72;

fn format(name: &str, text: &str) -> Option<Format> {
    let (_, end) = name.rsplit_once('.')?;
    Some(match end.to_ascii_lowercase().as_str() {
        "md" | "markdown" => Markdown,
        "spec" => {
            let mut top = text.lines().take(40);
            if top.any(|line| line.starts_with("spec 0.1")) {
                Page
            } else {
                Spec
            }
        }
        "rs" => Rust,
        "go" => Go,
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => Script,
        "py" | "pyi" => Python,
        "yml" | "yaml" => Yaml,
        "json" | "jsonc" => Json,
        "toml" => Toml,
        _ => return None,
    })
}

/// The outline of a file for a model. The first line says how to use the rows.
pub(super) fn outline(name: &str, text: &str) -> Result<String> {
    let size = list::size(text.len() as u64);
    let lines = text.lines().count();
    let head = |items, hidden| outlined(lines, &size, items, hidden).map_err(|_| "no-outline");
    let Some(format) = format(name, text) else {
        return head(None, 0);
    };
    let items = items(format, text);
    let numbers = |item: &Item| {
        let limit = (item.last - item.first + 1).min(READ_LINES as usize);
        [
            format!("{} to {}", item.first + 1, item.last + 1),
            item.first.to_string(),
            limit.to_string(),
        ]
    };
    let widest = |n: usize| items.iter().map(|item| numbers(item)[n].len()).max();
    let [a, b, c] = [0, 1, 2].map(|n| widest(n).unwrap_or(0));
    let row = |item: &Item, width| {
        let [lines, offset, limit] = numbers(item);
        format!(
            "\n{lines:<a$}  {offset:>b$}  {limit:>c$}  {:indent$}{}",
            "",
            cut(&item.text, width),
            indent = 2 * item.depth,
        )
    };
    // Room for the first line and for the last one, which says what is missing.
    let room = MAX_OUTPUT - 512;
    let fits = |level, width| {
        let rows = items.iter().filter(|item| item.depth <= level);
        rows.map(|item| row(item, width).len()).sum::<usize>() <= room
    };
    let deepest = items.iter().map(|item| item.depth).max().unwrap_or(0);
    let (level, width) = (0..=deepest)
        .rev()
        .flat_map(|level| [(level, WIDE), (level, NARROW)])
        .find(|(level, width)| fits(*level, *width))
        .unwrap_or((0, NARROW));
    let shown: Vec<_> = items.iter().filter(|item| item.depth <= level).collect();
    let mut output = head(Some(shown.len()), items.len() - shown.len())?;
    let start = output.len();
    for (n, item) in shown.iter().enumerate() {
        let row = row(item, width);
        if output.len() - start + row.len() > room {
            let (more, line) = (shown.len() - n, item.first + 1);
            output.push_str(&format!(
                "\n[the output is full: {more} more items, the next one at line {line}]"
            ));
            break;
        }
        output.push_str(&row);
    }
    Ok(output)
}

fn cut(text: &str, width: usize) -> String {
    match text.char_indices().nth(width) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_owned(),
    }
}

fn items(format: Format, text: &str) -> Vec<Item> {
    match format {
        Markdown => return markdown(text),
        Yaml => return yaml(text),
        _ => {}
    }
    let mut source = Source::new(format, text);
    match format {
        Python => source.python(),
        Toml => source.toml(),
        Page => source.page(),
        Json => source.json(),
        _ => source.walk(0..text.len(), 0, Place::Top),
    }
    source.items
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

fn line_end(text: &[u8]) -> usize {
    text.iter().position(|b| *b == b'\n').unwrap_or(text.len())
}

/// The length of a string from its opening quotes on. A string that may not go
/// over lines ends with its line. None: the file ends first.
fn quoted(text: &[u8], open: usize, close: &[u8], escapes: bool, lines: bool) -> Option<usize> {
    let mut at = open;
    while at < text.len() {
        if escapes && text[at] == b'\\' {
            at += 2;
        } else if text[at..].starts_with(close) {
            return Some(at + close.len());
        } else if !lines && text[at] == b'\n' {
            return Some(at);
        } else {
            at += 1;
        }
    }
    (!lines).then_some(text.len())
}

/// The length of a regular expression, which stands where a value may stand.
fn pattern(before: &[u8], text: &[u8]) -> Option<usize> {
    let before = before.trim_ascii_end();
    let word = before.iter().rev().take_while(|b| is_word(**b)).count();
    let value = match before.last() {
        None | Some(b'(' | b',' | b'=' | b':' | b'[' | b'!' | b'&' | b'|' | b'?' | b'{' | b';') => {
            true
        }
        Some(b'>') => before.ends_with(b"=>"),
        _ => matches!(
            &before[before.len() - word..],
            b"return" | b"typeof" | b"case" | b"in" | b"of"
        ),
    };
    if !value || text.get(1) == Some(&b'>') {
        return None;
    }
    let (mut at, mut class) = (1, false);
    while at < text.len().min(256) {
        match text[at] {
            b'\\' => at += 1,
            b'\n' => return None,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return Some(at + 1),
            _ => {}
        }
        at += 1;
    }
    None
}

enum Span {
    Comment(usize),
    String(usize),
    /// A string or comment that never ends.
    Open(usize),
}

/// The comment or string that starts here. `lines` lets a string in double
/// quotes go over line ends where the language allows it.
fn span(format: Format, before: &[u8], text: &[u8], lines: bool, lost: bool) -> Option<Span> {
    let long = |open: usize, close: &[u8], escapes| match (!lost)
        .then(|| quoted(text, open, close, escapes, true))
        .flatten()
    {
        Some(size) => Span::String(size),
        None => Span::Open(line_end(text)),
    };
    let short = |escapes| Span::String(quoted(text, 1, &text[..1], escapes, false).unwrap_or(1));
    let slashes = matches!(format, Spec | Rust | Go | Script | Json);
    if slashes && text.starts_with(b"//") || !slashes && text[0] == b'#' {
        return Some(Span::Comment(line_end(text)));
    }
    if slashes && text.starts_with(b"/*") {
        let (mut at, mut open) = (2, 1);
        while !lost && at < text.len() {
            if text[at..].starts_with(b"*/") {
                at += 2;
                open -= 1;
                if open == 0 {
                    return Some(Span::Comment(at));
                }
            } else if format == Rust && text[at..].starts_with(b"/*") {
                at += 2;
                open += 1;
            } else {
                at += 1;
            }
        }
        return Some(Span::Open(line_end(text)));
    }
    let start = !before.last().is_some_and(|b| is_word(*b));
    if matches!(format, Rust | Spec) && start {
        let prefix = usize::from(format == Rust && matches!(text[0], b'b' | b'c'));
        if text.get(prefix) == Some(&b'r') {
            let hashes = text[prefix + 1..]
                .iter()
                .take_while(|b| **b == b'#')
                .count();
            let open = prefix + 2 + hashes;
            if text.get(open - 1) == Some(&b'"') {
                let close = [b"\"".as_slice(), &b"#".repeat(hashes)].concat();
                return Some(long(open, &close, false));
            }
        }
    }
    match (format, text[0]) {
        (Spec | Python | Toml, b'"') if text.starts_with(b"\"\"\"") => {
            Some(long(3, b"\"\"\"", format != Spec))
        }
        (Python | Toml, b'\'') if text.starts_with(b"'''") => {
            Some(long(3, b"'''", format == Python))
        }
        (Rust, b'"') if lines => Some(long(1, b"\"", true)),
        (_, b'"') => Some(short(true)),
        (Go, b'`') => Some(long(1, b"`", false)),
        (Script, b'`') => Some(long(1, b"`", true)),
        (Script, b'/') => pattern(before, text).map(Span::String),
        (Rust, b'\'') => {
            // A lifetime has no closing mark after one character.
            let size = match text.get(1)? {
                b'\\' => {
                    3 + text[3.min(text.len())..]
                        .iter()
                        .take(12)
                        .position(|b| *b == b'\'')?
                }
                first => 1 + (first.leading_ones() as usize).max(1),
            };
            (text.get(size) == Some(&b'\'')).then_some(Span::String(size + 1))
        }
        (Go | Script | Python, b'\'') => Some(short(true)),
        (Toml, b'\'') => Some(short(false)),
        _ => None,
    }
}

fn fill(code: &mut [u8], string: bool) {
    let mut mark = if string { STRING } else { b' ' };
    for byte in code {
        if *byte != b'\n' {
            *byte = mark;
        } else if string {
            mark = INSIDE;
        }
    }
}

/// A copy of the file in which comments are spaces and strings hold no text.
/// Every byte keeps its place. None: a string or comment never ends.
fn blanked(format: Format, text: &[u8], strict: bool) -> Option<Vec<u8>> {
    let mut code = text.to_vec();
    if text.starts_with("\u{feff}".as_bytes()) {
        fill(&mut code[..3], false);
    }
    // The open `${` of the templates around this place, each with its braces.
    let mut templates: Vec<(usize, usize)> = Vec::new();
    let (mut at, mut lost) = (0, false);
    while at < text.len() {
        let mut template = None;
        match (text[at], templates.last_mut()) {
            (b'{', Some(open)) => open.1 += 1,
            (b'}', Some(open)) if open.1 > 0 => open.1 -= 1,
            (b'}', Some(_)) => template = templates.pop().map(|open| open.0),
            (b'`', _) if format == Script && strict => template = Some(at),
            _ => {}
        }
        if let Some(from) = template {
            at += 1;
            loop {
                match text.get(at)? {
                    b'\\' => at += 2,
                    b'`' => break,
                    b'$' if text.get(at + 1) == Some(&b'{') => {
                        templates.push((at, 0));
                        break;
                    }
                    _ => at += 1,
                }
            }
            at += if text[at] == b'`' { 1 } else { 2 };
            fill(&mut code[from..at], true);
            continue;
        }
        match span(format, &text[..at], &text[at..], strict, lost) {
            Some(Span::Comment(size)) => {
                fill(&mut code[at..at + size], false);
                at += size.max(1);
            }
            Some(Span::String(size)) => {
                let end = (at + size).min(text.len());
                fill(&mut code[at..end], true);
                at = end;
            }
            Some(Span::Open(_)) if strict => return None,
            Some(Span::Open(size)) => {
                lost = true;
                fill(&mut code[at..at + size], true);
                at += size.max(1);
            }
            None => at += 1,
        }
    }
    (templates.is_empty() || !strict).then_some(code)
}

/// The pairs of brackets, or None when they do not match.
fn pairs(code: &[u8]) -> Option<Vec<(usize, usize)>> {
    let (mut pairs, mut open) = (Vec::new(), Vec::new());
    for (at, byte) in code.iter().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => {
                open.push(pairs.len());
                pairs.push((at, 0));
            }
            b')' | b']' | b'}' => {
                let pair = &mut pairs[open.pop()?];
                let same = matches!(
                    (code[pair.0], byte),
                    (b'(', b')') | (b'[', b']') | (b'{', b'}')
                );
                if !same {
                    return None;
                }
                pair.1 = at;
            }
            _ => {}
        }
    }
    open.is_empty().then_some(pairs)
}

/// What the statements of a block can declare.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Top,
    /// The members of a system or class.
    Members,
    /// A Go block in round brackets, with its keyword.
    Group(&'static str),
    /// The methods of a Go interface.
    Methods,
}

struct Statement {
    /// The end of the signature.
    head: usize,
    body: Option<Range<usize>>,
    /// The last byte.
    end: usize,
}

/// An item that a statement declares.
struct Found {
    kind: &'static str,
    head: usize,
    inside: Option<(Range<usize>, Place)>,
}

struct Source<'a> {
    format: Format,
    text: &'a str,
    code: Vec<u8>,
    /// The first byte of each line.
    starts: Vec<usize>,
    pairs: Option<Vec<(usize, usize)>>,
    items: Vec<Item>,
}

impl<'a> Source<'a> {
    fn new(format: Format, text: &'a str) -> Self {
        let bytes = text.as_bytes();
        let code = blanked(format, bytes, true)
            .or_else(|| blanked(format, bytes, false))
            .unwrap_or_else(|| bytes.to_vec());
        let breaks = bytes.iter().enumerate().filter(|(_, b)| **b == b'\n');
        let starts = std::iter::once(0)
            .chain(breaks.map(|(at, _)| at + 1))
            .filter(|start| *start < bytes.len())
            .collect();
        Self {
            format,
            text,
            pairs: pairs(&code),
            code,
            starts,
            items: Vec::new(),
        }
    }

    fn line(&self, at: usize) -> usize {
        self.starts.partition_point(|start| *start <= at).max(1) - 1
    }

    fn end(&self, line: usize) -> usize {
        let next = self.starts.get(line + 1);
        next.map_or(self.code.len(), |next| next - 1)
    }

    fn row(&self, line: usize) -> &[u8] {
        &self.code[self.starts[line]..self.end(line)]
    }

    /// The spaces before the first sign. None: the line is empty, a comment or
    /// starts inside a string.
    fn indent(&self, line: usize) -> Option<usize> {
        let row = self.row(line);
        let at = row.iter().position(|b| !b.is_ascii_whitespace())?;
        (row[0] != INSIDE).then_some(at)
    }

    fn blank(&self, line: usize) -> bool {
        self.row(line).trim_ascii().is_empty()
    }

    fn next(&self, at: usize, limit: usize) -> Option<usize> {
        let rest = self.code.get(at..limit)?;
        let skip = rest.iter().position(|b| !b.is_ascii_whitespace())?;
        Some(at + skip)
    }

    fn word(&self, at: usize) -> &'a str {
        let rest = self.code.get(at..).unwrap_or_default();
        let size = rest.iter().take_while(|b| is_word(**b)).count();
        self.text.get(at..at + size).unwrap_or_default()
    }

    /// The end of the block that opens here: the byte after its text and its
    /// last byte. `column` is the indentation of the statement around it.
    fn close(&self, open: usize, column: usize) -> (usize, usize) {
        if let Some(pairs) = &self.pairs {
            let n = pairs.partition_point(|pair| pair.0 < open);
            return (pairs[n].1, pairs[n].1);
        }
        let mut line = self.line(open);
        let mut end = self.end(line);
        let mut depth = 0;
        for (n, byte) in self.code[open..end].iter().enumerate() {
            match byte {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' if depth == 1 => return (open + n, open + n),
                b')' | b']' | b'}' => depth -= 1,
                _ => {}
            }
        }
        while line + 1 < self.starts.len() {
            line += 1;
            match self.indent(line) {
                Some(indent) if indent <= column => {
                    let at = self.starts[line] + indent;
                    if matches!(self.code[at], b')' | b']' | b'}') {
                        return (at, at);
                    }
                    break;
                }
                _ if self.blank(line) => {}
                _ => end = self.end(line),
            }
        }
        (end, end.saturating_sub(1).max(open))
    }

    /// Whether the line break after `last` ends the statement. `next` is the
    /// first sign behind it.
    fn breaks(&self, last: usize, next: usize, column: usize) -> bool {
        let after = self.code[next];
        if after == INSIDE {
            return false;
        }
        if self.pairs.is_none() {
            let line = self.line(next);
            if self.indent(line).is_some_and(|indent| indent <= column)
                && is_word(after)
                && self.word(next) != "where"
            {
                return true;
            }
        }
        let whole = match self.code[last] {
            b')' | b']' | b'}' | STRING | INSIDE => true,
            b'>' => self.format == Script && !self.code[..last].ends_with(b"="),
            byte => is_word(byte),
        };
        match self.format {
            Go => whole,
            Script => {
                whole
                    && !matches!(
                        after,
                        b'.' | b'?' | b':' | b'=' | b'|' | b'&' | b'+' | b'-' | b',' | b'{' | b'<'
                    )
                    && !matches!(self.word(next), "extends" | "implements")
            }
            _ => false,
        }
    }

    /// Whether a statement goes on behind the end of a block.
    fn goes_on(&self, at: usize, limit: usize) -> bool {
        let Some(next) = self.next(at, limit) else {
            return false;
        };
        if matches!(self.format, Go | Script) && self.code[at..next].contains(&b'\n') {
            return true;
        }
        match self.code[next] {
            b'}' | b'#' | b'@' => false,
            byte if is_word(byte) => matches!(self.word(next), "else" | "as" | "satisfies"),
            _ => true,
        }
    }

    fn statement(&self, start: usize, limit: usize) -> Statement {
        let column = self.indent(self.line(start)).unwrap_or(0);
        let (mut head, mut body) = (None, None);
        let (mut at, mut last) = (start, start);
        while at < limit {
            match self.code[at] {
                byte @ (b'(' | b'[' | b'{') => {
                    let (inner, close) = self.close(at, column);
                    let (inner, close) = (inner.min(limit), close.clamp(at, limit - 1));
                    // Such a block belongs to a type, like interface{} before a body.
                    let behind = self.next(close + 1, limit).map(|at| self.code[at]);
                    let part = matches!(behind, Some(b'{' | b'>' | b'|' | b'&' | b'['));
                    if byte == b'{' && !part {
                        head.get_or_insert(at);
                        body = Some(at + 1..inner.max(at + 1));
                        if !self.goes_on(close + 1, limit) {
                            last = close;
                            break;
                        }
                    }
                    last = close;
                    at = close;
                }
                b';' => {
                    head.get_or_insert(at);
                    last = at;
                    break;
                }
                b'\n' => {
                    let Some(next) = self.next(at, limit) else {
                        break;
                    };
                    if self.breaks(last, next, column) {
                        break;
                    }
                    at = next;
                    continue;
                }
                byte if byte.is_ascii_whitespace() => {}
                _ => last = at,
            }
            at += 1;
        }
        Statement {
            head: head.unwrap_or(last + 1),
            body,
            end: last,
        }
    }

    /// The signature on one line, without the comments in it.
    fn signature(&self, range: Range<usize>) -> String {
        let mut text = String::new();
        let mut gap = false;
        let source = self.text.get(range.clone()).unwrap_or_default();
        let lines = source.contains('\n');
        for (at, sign) in source.char_indices().take_while(|(at, _)| *at < SIGNATURE) {
            let code = self.code[range.start + at];
            // A string over several lines shows its first line.
            if code == INSIDE {
                continue;
            }
            if sign.is_whitespace() || code.is_ascii_whitespace() {
                gap = true;
                continue;
            }
            // Arguments on lines of their own read like arguments on one line.
            let tight = lines && (text.ends_with(['(', '[']) || matches!(sign, ')' | ']'));
            if lines && gap && matches!(sign, ')' | ']') && text.ends_with(',') {
                text.pop();
            }
            if gap && !tight && !text.is_empty() {
                text.push(' ');
            }
            gap = false;
            text.push(sign);
        }
        let end = text.trim_end_matches([' ', '=', ':', '{']).len();
        text.truncate(end);
        text
    }

    fn push(&mut self, signature: Range<usize>, end: usize, depth: usize, kind: &str) {
        let mut text = self.signature(signature.clone());
        if !kind.is_empty() {
            text = format!("{kind} {text}");
        }
        self.items.push(Item {
            first: self.line(signature.start),
            last: self.line(end),
            depth,
            text,
        });
    }

    fn walk(&mut self, range: Range<usize>, depth: usize, place: Place) {
        let mut at = range.start;
        while let Some(start) = self.next(at, range.end) {
            let after = self.next(start + 1, range.end);
            match self.code[start] {
                // An attribute, not the private name of a class.
                b'#' if after.is_some_and(|at| matches!(self.code[at], b'[' | b'!')) => {
                    let open = self.code[start..range.end].iter().position(|b| *b == b'[');
                    let column = self.indent(self.line(start)).unwrap_or(0);
                    at = open.map_or(start, |open| self.close(start + open, column).1) + 1;
                    continue;
                }
                b'@' => {
                    at = start + 1;
                    while self.code.get(at).is_some_and(|b| is_word(*b) || *b == b'.') {
                        at += 1;
                    }
                    if self.code.get(at) == Some(&b'(') {
                        let column = self.indent(self.line(start)).unwrap_or(0);
                        at = self.close(at, column).1 + 1;
                    }
                    continue;
                }
                b';' | b',' | b')' | b']' | b'}' => {
                    at = start + 1;
                    continue;
                }
                _ => {}
            }
            let word = self.word(start);
            // The language line of a Spec file has no sign at its end.
            if self.format == Spec
                && matches!(word, "systems" | "spec")
                && after.is_some()
                && self
                    .next(start + word.len(), range.end)
                    .is_some_and(|at| self.code[at].is_ascii_digit())
            {
                at = self.end(self.line(start));
                continue;
            }
            let statement = self.statement(start, range.end);
            if let Some(found) = self.found(start, &statement, place) {
                self.push(start..found.head, statement.end, depth, found.kind);
                if let Some((inside, place)) = found.inside
                    && depth + 1 < LEVELS
                {
                    self.walk(inside, depth + 1, place);
                }
            }
            at = statement.end.max(start) + 1;
        }
    }

    fn found(&self, start: usize, statement: &Statement, place: Place) -> Option<Found> {
        let item = |inside: Option<Place>| Found {
            kind: "",
            head: statement.head,
            inside: statement.body.clone().zip(inside),
        };
        match self.format {
            Rust => self.rust(start, statement).map(item),
            Go => self.go(start, statement, place),
            Script if place == Place::Members => self.member(start, statement).then(|| item(None)),
            Script => self.script(start, statement).map(item),
            _ => {
                let word = self.word(start);
                let next = self.next(start + word.len(), statement.head);
                let system = place == Place::Top
                    && (word == "system"
                        || word == "extend" && next.is_some_and(|at| self.word(at) == "system"));
                let skip = place == Place::Top && matches!(word, "package" | "use" | "layer");
                (!word.is_empty() && !skip).then(|| item(system.then_some(Place::Members)))
            }
        }
    }

    /// The outer None: no item. The inner one: no items inside.
    fn rust(&self, start: usize, statement: &Statement) -> Option<Option<Place>> {
        let mut at = start;
        loop {
            let word = self.word(at);
            let after = self.next(at + word.len(), statement.head);
            let named = after.is_some_and(|at| is_word(self.code[at]));
            at = match word {
                "pub" => match after? {
                    open if self.code[open] == b'(' => {
                        self.next(self.close(open, 0).1 + 1, statement.head)?
                    }
                    next => next,
                },
                "default" | "async" | "unsafe" | "safe" | "auto" => after?,
                "const" if matches!(self.word(after?), "fn" | "async" | "unsafe") => after?,
                "extern" => {
                    let name = |at: &usize| self.code[*at] == STRING;
                    let next = match after {
                        Some(at) if name(&at) => {
                            let end = (at..statement.head).find(|at| !name(at));
                            end.and_then(|at| self.next(at, statement.head))
                        }
                        next => next,
                    };
                    match next {
                        None => return statement.body.is_some().then_some(Some(Place::Top)),
                        Some(at) if self.word(at) == "crate" => return None,
                        Some(at) => at,
                    }
                }
                "fn" | "struct" | "enum" | "union" | "static" | "type" | "macro" | "const" => {
                    return (named && self.word(after?) != "_").then_some(None);
                }
                "macro_rules" => return Some(None),
                "mod" if named => return Some(Some(Place::Top)),
                "trait" | "impl" => return Some(Some(Place::Top)),
                _ => return None,
            };
        }
    }

    fn go(&self, start: usize, statement: &Statement, place: Place) -> Option<Found> {
        let word = self.word(start);
        let after = self.next(start + word.len(), statement.end + 1);
        let bracket = after.filter(|at| self.code[*at] == b'(');
        let methods = |kind| {
            let signature = &self.code[start..statement.head];
            let interface = kind == "type" && signature.trim_ascii_end().ends_with(b"interface");
            let body = statement.body.clone().filter(|_| interface);
            body.map(|body| (body, Place::Methods))
        };
        let (kind, inside) = match place {
            Place::Group(kind) if !word.is_empty() => (kind, methods(kind)),
            Place::Methods if !word.is_empty() && bracket.is_some() => ("func", None),
            Place::Top => {
                let kind = match word {
                    "func" => "func",
                    "type" => "type",
                    "const" => "const",
                    "var" => "var",
                    _ => return None,
                };
                if let Some(open) = bracket.filter(|_| kind != "func") {
                    return Some(Found {
                        kind: "",
                        head: open + 1,
                        inside: Some((open + 1..statement.end.max(open + 1), Place::Group(kind))),
                    });
                }
                after?;
                return Some(Found {
                    kind: "",
                    head: statement.head,
                    inside: methods(kind),
                });
            }
            _ => return None,
        };
        Some(Found {
            kind,
            head: statement.head,
            inside,
        })
    }

    fn script(&self, start: usize, statement: &Statement) -> Option<Option<Place>> {
        let (mut at, mut only) = (start, false);
        loop {
            let word = self.word(at);
            let after = self.next(at + word.len(), statement.head);
            let named = after.is_some_and(|at| is_word(self.code[at]));
            at = match word {
                "export" => after?,
                "default" if at != start => {
                    only = true;
                    match after {
                        Some(at) => at,
                        None => return Some(None),
                    }
                }
                "declare" | "abstract" | "async" if named => after?,
                "function" => return Some(None),
                "class" => return Some(Some(Place::Members)),
                "namespace" if named => return Some(Some(Place::Top)),
                "module" if named || after.is_some_and(|at| self.code[at] == STRING) => {
                    return Some(Some(Place::Top));
                }
                "global" if after.is_none() => return Some(Some(Place::Top)),
                "interface" | "enum" | "type" | "const" | "let" | "var" if named => {
                    return Some(None);
                }
                "module" | "exports" if after.is_some_and(|at| self.code[at] == b'.') => {
                    return Some(None);
                }
                _ => return only.then_some(None),
            };
        }
    }

    /// Whether a member of a class is a method or holds a function.
    fn member(&self, start: usize, statement: &Statement) -> bool {
        let code = &self.code[start..statement.head];
        let value = code.iter().enumerate().position(|(at, byte)| {
            let next = code.get(at + 1);
            *byte == b'=' && next != Some(&b'>') && next != Some(&b'=')
        });
        let (name, value) = code.split_at(value.unwrap_or(code.len()));
        let open = name.iter().position(|b| *b == b'(');
        let method = open.is_some_and(|open| open > 0 && !name[..open].contains(&b':'));
        let function = value.windows(2).any(|pair| pair == b"=>")
            || value.windows(8).any(|part| part == b"function");
        let control = matches!(
            self.word(start),
            "if" | "for" | "while" | "switch" | "return" | "catch"
        );
        (method || function) && !control
    }

    /// The brackets that a line leaves open.
    fn depth(&self, line: usize, before: usize) -> usize {
        self.row(line)
            .iter()
            .fold(before, |depth, byte| match byte {
                b'(' | b'[' | b'{' => depth + 1,
                b')' | b']' | b'}' => depth.saturating_sub(1),
                _ => depth,
            })
    }

    fn python(&mut self) {
        // The blocks around a line: indentation, whether it is a class, item.
        let mut open: Vec<(usize, bool, Option<usize>)> = Vec::new();
        let (mut depth, mut last) = (0, 0);
        for line in 0..self.starts.len() {
            if self.blank(line) {
                continue;
            }
            if let Some(indent) = self.indent(line) {
                let at = self.starts[line] + indent;
                let end = self.end(line);
                let word = self.word(at);
                let after = self.next(at + word.len(), end);
                let class = word == "class";
                let declares = after.is_some_and(|at| is_word(self.code[at]))
                    && (class
                        || word == "def"
                        || word == "async" && self.word(after.unwrap_or(at)) == "def");
                // No bracket reaches over a declaration, so one is missing.
                if declares {
                    depth = 0;
                }
                if depth == 0 {
                    while let Some((_, _, item)) = open.pop_if(|block| block.0 >= indent) {
                        if let Some(item) = item {
                            self.items[item].last = last;
                        }
                    }
                    let value = || {
                        let row = &self.code[at + word.len()..end];
                        let sign = after.map(|at| self.code[at]);
                        let equals = row.iter().position(|b| *b == b'=');
                        !matches!(word, "" | "else" | "try" | "finally")
                            && equals.is_some_and(|at| row.get(at + 1) != Some(&b'='))
                            && matches!(sign, Some(b'=' | b':'))
                    };
                    let shown = if declares {
                        open.iter().all(|block| block.1)
                    } else {
                        indent == 0 && value()
                    };
                    if shown {
                        let head = if declares { self.colon(at) } else { end };
                        self.push(at..head, at, open.len(), "");
                    }
                    if shown || declares {
                        open.push((indent, class, shown.then(|| self.items.len() - 1)));
                    }
                }
            }
            depth = self.depth(line, depth);
            last = line;
        }
        for item in open.into_iter().filter_map(|block| block.2) {
            self.items[item].last = last;
        }
    }

    /// The colon that ends the head of a class or function.
    fn colon(&self, start: usize) -> usize {
        let mut depth = 0;
        for (n, byte) in self.code[start..].iter().take(SIGNATURE).enumerate() {
            match byte {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b':' | b'\n' if depth <= 0 => return start + n,
                _ => {}
            }
        }
        self.end(self.line(start))
    }

    /// Ends the item that is open, if there is one.
    fn shut(&mut self, item: &mut Option<usize>, last: usize) {
        if let Some(item) = item.take() {
            self.items[item].last = last;
        }
    }

    fn toml(&mut self) {
        let (mut table, mut key) = (None, None);
        let (mut depth, mut last) = (0, 0);
        for line in 0..self.starts.len() {
            if self.blank(line) {
                continue;
            }
            if let Some(indent) = self.indent(line) {
                let at = self.starts[line] + indent;
                let row = self.row(line).trim_ascii();
                let name = |at: usize| row.get(at).is_some_and(|b| is_word(*b) || *b == STRING);
                let ends = |depth: usize| depth == 0 || indent == 0;
                let header = row[0] == b'[' && row.ends_with(b"]") && (name(1) || row[1] == b'[');
                let assigns = name(0) && row.contains(&b'=');
                if header && ends(depth) {
                    self.shut(&mut key, last);
                    self.shut(&mut table, last);
                    self.push(at..self.end(line), at, 0, "");
                    table = Some(self.items.len() - 1);
                    last = line;
                    depth = 0;
                    continue;
                }
                if assigns && ends(depth) {
                    self.shut(&mut key, last);
                    self.push(at..self.end(line), at, usize::from(table.is_some()), "");
                    key = Some(self.items.len() - 1);
                    depth = 0;
                }
            }
            depth = self.depth(line, depth);
            last = line;
        }
        self.shut(&mut key, last);
        self.shut(&mut table, last);
    }

    /// Each form of `spec 0.1` starts at the edge of the page.
    fn page(&mut self) {
        let (mut item, mut last) = (None, 0);
        for line in 0..self.starts.len() {
            if self.blank(line) {
                continue;
            }
            let at = self.starts[line];
            if self.indent(line) == Some(0) && is_word(self.code[at]) {
                self.shut(&mut item, last);
                if !matches!(self.word(at), "spec" | "package" | "use") {
                    let row = self.row(line);
                    let head = row.iter().position(|b| *b == b'{').unwrap_or(row.len());
                    self.push(at..at + head, at, 0, "");
                    item = Some(self.items.len() - 1);
                }
            }
            last = line;
        }
        self.shut(&mut item, last);
    }

    fn json(&mut self) {
        let Some(open) = self.next(0, self.code.len()) else {
            return;
        };
        let (end, _) = self.close_if_open(open);
        match self.code[open] {
            b'{' => self.keys(open + 1..end, 0),
            b'[' => {
                let mut at = open + 1;
                while let Some(start) = self.next(at, end) {
                    if matches!(self.code[start], b',' | b']' | b'}') {
                        at = start + 1;
                        continue;
                    }
                    let stop = self.value(start, end);
                    self.push(start..stop, stop - 1, 0, "");
                    at = stop;
                }
            }
            _ => {}
        }
    }

    fn close_if_open(&self, at: usize) -> (usize, usize) {
        match self.code[at] {
            b'(' | b'[' | b'{' => self.close(at, self.indent(self.line(at)).unwrap_or(0)),
            _ => (self.code.len(), self.code.len()),
        }
    }

    /// The byte after a JSON value.
    fn value(&self, start: usize, limit: usize) -> usize {
        if matches!(self.code[start], b'[' | b'{' | b'(') {
            return (self.close_if_open(start).1 + 1).clamp(start + 1, limit.max(start + 1));
        }
        let rest = &self.code[start..limit];
        let end = rest
            .iter()
            .position(|b| matches!(b, b',' | b'\n' | b'}' | b']'));
        start + end.unwrap_or(rest.len()).max(1)
    }

    fn keys(&mut self, range: Range<usize>, depth: usize) {
        let mut at = range.start;
        while let Some(start) = self.next(at, range.end) {
            let rest = &self.code[start..range.end];
            let name = rest.iter().take_while(|b| **b == STRING).count();
            let colon = self.next(start + name, range.end);
            let value = colon
                .filter(|at| name > 0 && self.code[*at] == b':')
                .and_then(|at| self.next(at + 1, range.end));
            let Some(value) = value else {
                at = start + name.max(1);
                continue;
            };
            let stop = self.value(value, range.end);
            let whole = self.line(stop - 1) == self.line(start);
            let open = self.code[value] == b'{';
            let head = if whole || !matches!(self.code[value], b'{' | b'[') {
                stop
            } else {
                value + 1
            };
            self.push(start..head, stop - 1, depth, "");
            if open && depth == 0 {
                self.keys(value + 1..stop.max(value + 1), depth + 1);
            }
            at = stop;
        }
    }
}

/// Closes the headings or keys from this level on.
fn close(open: &mut Vec<(usize, usize)>, items: &mut [Item], level: usize, last: usize) {
    while let Some((_, item)) = open.pop_if(|open| open.0 >= level) {
        items[item].last = last;
    }
}

fn markdown(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut open = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut comment = false;
    // The last two lines that hold something, and the text of the last one.
    let (mut prior, mut last, mut before) = (0, 0, "");
    let text = text.trim_start_matches('\u{feff}');
    let mut rules = text.lines().map(|line| line.trim_end() == "---");
    let front = match rules.next() {
        Some(true) => rules.position(|rule| rule).map_or(0, |at| at + 2),
        _ => 0,
    };
    for (n, line) in text.lines().enumerate().skip(front) {
        let row = line.trim();
        let paragraph = std::mem::take(&mut before);
        if row.is_empty() {
            continue;
        }
        let edge = line.len() - line.trim_start().len() < 4;
        let mark = row.chars().next().unwrap_or(' ');
        let run = row.chars().take_while(|sign| *sign == mark).count();
        let mut heading = None;
        if comment {
            comment = !row.contains("-->");
        } else if let Some((sign, size)) = fence {
            if mark == sign && run >= size && run == row.chars().count() {
                fence = None;
            }
        } else if matches!(mark, '`' | '~') && run >= 3 && !row[run..].contains('`') {
            fence = Some((mark, run));
        } else if row.starts_with("<!--") {
            comment = !row.contains("-->");
        } else if mark == '#' && run <= 6 && edge && row[run..].starts_with([' ', '\t']) {
            heading = Some((run, n, row));
        } else if matches!(mark, '=' | '-')
            && run > 1
            && run == row.len()
            && edge
            && !paragraph.is_empty()
        {
            heading = Some((if mark == '=' { 1 } else { 2 }, n - 1, paragraph));
        } else if edge && !matches!(mark, '#' | '>' | '|' | '-' | '*' | '+') {
            before = row;
        }
        if let Some((level, first, text)) = heading {
            // The line above a rule belongs to its heading, not to the part before.
            close(
                &mut open,
                &mut items,
                level,
                if first < n { prior } else { last },
            );
            items.push(Item {
                first,
                last: n,
                depth: open.len(),
                text: text.split_whitespace().collect::<Vec<_>>().join(" "),
            });
            open.push((level, items.len() - 1));
        }
        (prior, last) = (last, n);
    }
    close(&mut open, &mut items, 0, last);
    items
}

/// The key of a YAML line, up to its colon.
fn yaml_key(row: &str) -> Option<usize> {
    let mark = row.chars().next()?;
    if matches!(mark, '"' | '\'') {
        let end = 1 + row[1..].find(mark)?;
        return row[end + 1..].starts_with(':').then_some(end + 1);
    }
    if matches!(
        mark,
        '{' | '[' | '#' | '&' | '*' | '!' | '|' | '>' | '%' | '@'
    ) {
        return None;
    }
    let ends = |at: &usize| matches!(row.as_bytes().get(at + 1), None | Some(b' ' | b'\t'));
    let colon = row.match_indices(':').map(|(at, _)| at).find(ends)?;
    (!row[..colon].contains(" #")).then_some(colon)
}

fn yaml(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut open = Vec::new();
    // Lines deeper than this belong to a text or to an entry of a list.
    let mut hidden: Option<usize> = None;
    let mut quote: Option<char> = None;
    let (mut inner, mut last) = (None, 0);
    for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let row = line.trim();
        let indent = line.len() - line.trim_start().len();
        if row.is_empty() {
            continue;
        }
        if let Some(mark) = quote {
            if row.contains(mark) {
                quote = None;
            }
            last = n;
            continue;
        }
        if hidden.is_some_and(|edge| indent > edge) {
            last = n;
            continue;
        }
        if row.starts_with('#') {
            continue;
        }
        hidden = None;
        if indent == 0 && matches!(row, "---" | "...") {
            close(&mut open, &mut items, 0, last);
            continue;
        }
        if row == "-" || row.starts_with("- ") {
            hidden = Some(indent);
            last = n;
            continue;
        }
        let Some(colon) = yaml_key(row) else {
            last = n;
            continue;
        };
        if indent == 0 {
            inner = None;
        } else if open.is_empty() || *inner.get_or_insert(indent) != indent {
            last = n;
            continue;
        }
        let depth = usize::from(indent > 0);
        close(&mut open, &mut items, depth, last);
        let value = row[colon + 1..].trim();
        items.push(Item {
            first: n,
            last: n,
            depth,
            text: row.to_owned(),
        });
        open.push((depth, items.len() - 1));
        if value.starts_with(['|', '>']) {
            hidden = Some(indent);
        }
        let mark = value
            .chars()
            .next()
            .filter(|mark| matches!(mark, '"' | '\''));
        quote = mark.filter(|mark| !value[1..].contains(*mark));
        last = n;
    }
    close(&mut open, &mut items, 0, last);
    items
}

#[cfg(test)]
mod tests;
