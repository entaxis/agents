//! A model reply as semantic blocks. The terminal and the window measure the
//! same blocks with their own fonts. A reply can end anywhere: an open fence,
//! list or table already has its final shape while it streams.
use super::{Ink, Ink::*, Line, highlight, line};
use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Span {
    pub text: String,
    pub ink: Ink,
    pub link: Option<String>,
}

pub(super) type Rich = Vec<Span>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Marker {
    Bullet,
    Number(u64),
    Task(bool),
}

/// A container around a block, outermost first. Quotes carry an id so that
/// one bar can join the blocks of one quote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lead {
    Quote(usize, Option<BlockQuoteKind>),
    List(usize),
}

#[derive(Debug, PartialEq)]
pub(super) enum Kind {
    Heading(usize, Rich),
    Text(Rich),
    Code {
        language: String,
        text: String,
    },
    Table {
        align: Vec<Alignment>,
        rows: Vec<Vec<Rich>>,
    },
    /// A picture that stands on its own. The terminal shows the text
    /// alternative and the path; the window draws the image when it can.
    Image {
        src: String,
        alt: String,
    },
    Rule,
}

#[derive(Debug, PartialEq)]
pub(super) struct Block {
    pub leads: Vec<Lead>,
    pub marker: Option<Marker>,
    /// The source has a blank line above this block.
    pub gap: bool,
    pub kind: Kind,
}

pub(super) fn notice(kind: BlockQuoteKind) -> (String, Ink) {
    let name = match kind {
        BlockQuoteKind::Note => "note",
        BlockQuoteKind::Tip => "tip",
        BlockQuoteKind::Important => "important",
        BlockQuoteKind::Warning => "warning",
        BlockQuoteKind::Caution => "caution",
    };
    let ink = match agents_runtime::native::policy::markdown_notice_ink(name).as_str() {
        "accent" => Accent,
        "keyword" => Keyword,
        "warning" => Warning,
        "error" => Error,
        _ => Muted,
    };
    (
        agents_runtime::native::policy::markdown_notice_label(name),
        ink,
    )
}

/// A dash or equals sign that starts the next line of a streaming reply would
/// turn the paragraph above it into a heading for one frame.
fn settled(text: &str) -> &str {
    match text.rsplit_once('\n') {
        Some((head, tail))
            if agents_runtime::native::policy::markdown_tail_unsettled(tail.trim())
                && !head.trim().is_empty() =>
        {
            head
        }
        _ => text,
    }
}

fn blank_above(text: &str, start: usize) -> bool {
    let Some((above, _)) = text[..start].rsplit_once('\n') else {
        return false;
    };
    let last = above.rsplit('\n').next().unwrap_or_default();
    !above.is_empty() && last.trim_matches([' ', '\t', '\r', '>']).is_empty()
}

struct Builder<'a> {
    source: &'a str,
    blocks: Vec<Block>,
    leads: Vec<Lead>,
    lists: Vec<Option<u64>>,
    marker: Option<Marker>,
    rich: Rich,
    start: usize,
    inks: Vec<Ink>,
    link: Option<String>,
    /// The source and the text of an image whose tag is still open.
    image: Option<(String, String)>,
    quotes: usize,
}

impl Builder<'_> {
    fn push(&mut self, kind: Kind) {
        self.blocks.push(Block {
            leads: self.leads.clone(),
            marker: self.marker.take(),
            gap: !self.blocks.is_empty() && blank_above(self.source, self.start),
            kind,
        });
    }

    fn flush(&mut self) {
        if !self.rich.is_empty() {
            let rich = std::mem::take(&mut self.rich);
            self.push(Kind::Text(rich));
        }
    }

    fn ink(&self) -> Ink {
        [Strong, Struck, Emphasis]
            .into_iter()
            .find(|ink| self.inks.contains(ink))
            .unwrap_or(Body)
    }

    fn add(&mut self, text: &str, ink: Ink) {
        if let Some(last) = self.rich.last_mut()
            && last.ink == ink
            && last.link == self.link
        {
            last.text.push_str(text);
        } else if !text.is_empty() {
            self.rich.push(Span {
                text: text.into(),
                ink,
                link: self.link.clone(),
            });
        }
    }

    /// Text of an image's alternative while its tag is still open. Says
    /// whether the text went there.
    fn alternative(&mut self, text: &str) -> bool {
        match &mut self.image {
            Some((_, alt)) => {
                alt.push_str(text);
                true
            }
            None => false,
        }
    }
}

pub(super) fn blocks(text: &str) -> Vec<Block> {
    let source = settled(text);
    let mut b = Builder {
        source,
        blocks: Vec::new(),
        leads: Vec::new(),
        lists: Vec::new(),
        marker: None,
        rich: Vec::new(),
        start: 0,
        inks: Vec::new(),
        link: None,
        image: None,
        quotes: 0,
    };
    let mut code: Option<(String, String)> = None;
    let mut table: Option<Vec<Vec<Rich>>> = None;
    let mut align = Vec::new();
    let mut heading = false;
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_GFM;
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                // A picture on its own becomes a block. In a table or a
                // heading it stays the text of its alternative.
                let picture = matches!(tag, Tag::Image { .. }) && table.is_none() && !heading;
                let inline = !picture
                    && matches!(
                        tag,
                        Tag::Emphasis
                            | Tag::Strong
                            | Tag::Strikethrough
                            | Tag::Link { .. }
                            | Tag::Image { .. }
                            | Tag::TableCell
                            | Tag::TableRow
                            | Tag::TableHead
                    );
                if !inline {
                    b.flush();
                    b.start = range.start;
                }
                match tag {
                    Tag::Heading { .. } => heading = true,
                    Tag::BlockQuote(kind) => {
                        b.quotes += 1;
                        b.leads.push(Lead::Quote(b.quotes, kind));
                    }
                    Tag::List(first) => b.lists.push(first),
                    Tag::Item => {
                        let marker = match b.lists.last_mut() {
                            Some(Some(next)) => {
                                *next += 1;
                                Marker::Number(*next - 1)
                            }
                            _ => Marker::Bullet,
                        };
                        b.leads.push(Lead::List(match marker {
                            Marker::Number(n) => n.to_string().len() + 2,
                            _ => 2,
                        }));
                        b.marker = Some(marker);
                    }
                    Tag::CodeBlock(kind) => {
                        let language = match kind {
                            CodeBlockKind::Fenced(info) => info
                                .split([' ', ',', '{'])
                                .next()
                                .unwrap_or_default()
                                .to_owned(),
                            CodeBlockKind::Indented => String::new(),
                        };
                        code = Some((language, String::new()));
                    }
                    Tag::Table(columns) => {
                        align = columns;
                        table = Some(Vec::new());
                    }
                    Tag::TableHead | Tag::TableRow => {
                        if let Some(rows) = &mut table {
                            rows.push(Vec::new());
                        }
                    }
                    Tag::Emphasis => b.inks.push(Emphasis),
                    Tag::Strong => b.inks.push(Strong),
                    Tag::Strikethrough => b.inks.push(Struck),
                    Tag::Link { dest_url, .. } => b.link = Some(dest_url.into_string()),
                    Tag::Image { dest_url, .. } => {
                        if picture {
                            b.image = Some((dest_url.into_string(), String::new()));
                        } else {
                            b.link = Some(dest_url.into_string());
                        }
                    }
                    _ => {}
                }
            }
            Event::End(tag) => match tag {
                TagEnd::Paragraph | TagEnd::HtmlBlock => b.flush(),
                TagEnd::Heading(level) => {
                    heading = false;
                    let rich = std::mem::take(&mut b.rich);
                    b.push(Kind::Heading(level as usize, rich));
                }
                TagEnd::BlockQuote(_) => {
                    b.flush();
                    b.leads.pop();
                }
                TagEnd::List(_) => {
                    b.flush();
                    b.lists.pop();
                }
                TagEnd::Item => {
                    b.flush();
                    if b.marker.is_some() {
                        b.push(Kind::Text(Vec::new()));
                    }
                    b.leads.pop();
                }
                TagEnd::CodeBlock => {
                    if let Some((language, text)) = code.take() {
                        let text = text
                            .strip_suffix('\n')
                            .unwrap_or(&text)
                            .replace('\t', "    ");
                        b.push(Kind::Code { language, text });
                    }
                }
                TagEnd::TableCell => {
                    let cell = std::mem::take(&mut b.rich);
                    if let Some(row) = table.as_mut().and_then(|rows| rows.last_mut()) {
                        row.push(cell);
                    }
                }
                TagEnd::Table => {
                    let align = std::mem::take(&mut align);
                    if let Some(rows) = table.take() {
                        b.push(Kind::Table { align, rows });
                    }
                }
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                    b.inks.pop();
                }
                TagEnd::Link => b.link = None,
                TagEnd::Image => {
                    if let Some((src, alt)) = b.image.take() {
                        b.push(Kind::Image { src, alt });
                    } else {
                        b.link = None;
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                if !b.alternative(&text) {
                    if let Some((_, body)) = &mut code {
                        body.push_str(&text);
                    } else {
                        if b.rich.is_empty() && table.is_none() {
                            b.start = b.start.max(range.start);
                        }
                        let ink = b.ink();
                        b.add(&text, ink);
                    }
                }
            }
            Event::Code(text) => {
                if !b.alternative(&text) {
                    b.add(&text, Muted);
                }
            }
            Event::Html(text) | Event::InlineHtml(text) => {
                // Cells hold line breaks only as HTML.
                let mark = text.trim().to_ascii_lowercase();
                let body = if matches!(mark.as_str(), "<br>" | "<br/>" | "<br />") {
                    "\n"
                } else {
                    &text
                };
                if !b.alternative(body) {
                    b.add(body, Body);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if !b.alternative(" ") {
                    let ink = b.ink();
                    b.add("\n", ink);
                }
            }
            Event::TaskListMarker(done) => b.marker = Some(Marker::Task(done)),
            Event::Rule => {
                b.flush();
                b.start = range.start;
                b.push(Kind::Rule);
            }
            _ => {}
        }
    }
    b.flush();
    b.blocks
}

/// Give narrow columns their full width. The wide ones share the rest.
pub(super) fn columns(natural: &[f32], total: f32) -> Vec<f32> {
    let mut widths = natural.to_vec();
    if natural.iter().sum::<f32>() <= total {
        return widths;
    }
    let mut open: Vec<usize> = (0..natural.len()).collect();
    let mut rest = total;
    loop {
        let share = rest / open.len().max(1) as f32;
        let (narrow, wide): (Vec<_>, Vec<_>) = open.iter().partition(|&&i| natural[i] <= share);
        if narrow.is_empty() {
            for i in wide {
                widths[i] = share;
            }
            return widths;
        }
        rest -= narrow.iter().map(|&i| natural[i]).sum::<f32>();
        open = wide;
        if open.is_empty() {
            return widths;
        }
    }
}

/// One line per source line. A link shows its address: a terminal has no hover.
fn rows(rich: &[Span], strong: bool) -> Vec<Line> {
    let mut rows = vec![Line::default()];
    for span in rich {
        let ink = match span.ink {
            Muted => Muted,
            _ if span.link.is_some() => Link,
            Body if strong => Strong,
            ink => ink,
        };
        for (n, part) in span.text.split('\n').enumerate() {
            if n > 0 {
                rows.push(Line::default());
            }
            if let Some(row) = rows.last_mut() {
                row.add(part, ink);
            }
        }
        if let Some(url) = &span.link
            && *url != span.text
            && let Some(row) = rows.last_mut()
        {
            row.add(&format!(" ({url})"), Quiet);
        }
    }
    rows
}

fn table(align: &[Alignment], cells: &[Vec<Rich>], width: usize) -> Vec<Line> {
    let count = cells.iter().map(Vec::len).max().unwrap_or(0);
    let grid: Vec<Vec<Vec<Line>>> = cells
        .iter()
        .enumerate()
        .map(|(n, row)| {
            (0..count)
                .map(|i| {
                    row.get(i)
                        .map_or_else(|| vec![Line::default()], |c| rows(c, n == 0))
                })
                .collect()
        })
        .collect();
    let mut out = Vec::new();
    let Some(room) = width
        .checked_sub(3 * count + 1)
        .filter(|room| *room >= 6 * count && count > 0)
    else {
        // Too narrow for a grid. Each cell gets its own labelled line.
        for (n, row) in grid.iter().enumerate().skip(1) {
            if n > 1 {
                out.push(Line::default());
            }
            for (i, cell) in row.iter().enumerate() {
                let mut label = grid[0][i].first().cloned().unwrap_or_default();
                label.add(": ", Quiet);
                for part in cell {
                    let prefix = std::mem::replace(&mut label, line("  ", Body));
                    part.wrap(&mut out, width, prefix, line("  ", Body), true);
                }
            }
        }
        return out;
    };
    let natural: Vec<f32> = (0..count)
        .map(|i| {
            let widest = grid
                .iter()
                .flat_map(|row| row[i].iter().map(Line::width))
                .max();
            widest.unwrap_or(0).max(1) as f32
        })
        .collect();
    let widths: Vec<usize> = columns(&natural, room as f32)
        .iter()
        .map(|w| *w as usize)
        .collect();
    let rule = |marks: [char; 3]| {
        let mut row = Line::default();
        for (i, w) in widths.iter().enumerate() {
            row.add(&marks[usize::from(i > 0)].to_string(), Quiet);
            row.add(&"─".repeat(w + 2), Quiet);
        }
        row.add(&marks[2].to_string(), Quiet);
        row
    };
    let wrapped: Vec<Vec<Vec<Line>>> = grid
        .iter()
        .map(|row| {
            row.iter()
                .zip(&widths)
                .map(|(cell, w)| {
                    let mut lines = Vec::new();
                    for part in cell {
                        part.wrap(&mut lines, *w, Line::default(), Line::default(), true);
                    }
                    lines
                })
                .collect()
        })
        .collect();
    let tall = |row: &Vec<Vec<Line>>| row.iter().map(Vec::len).max().unwrap_or(1);
    let ruled = wrapped.iter().skip(1).any(|row| tall(row) > 1);
    out.push(rule(['┌', '┬', '┐']));
    for (n, row) in wrapped.iter().enumerate() {
        if n == 1 || (n > 1 && ruled) {
            out.push(rule(['├', '┼', '┤']));
        }
        for y in 0..tall(row) {
            let mut text = Line::default();
            for (i, w) in widths.iter().enumerate() {
                text.add("│ ", Quiet);
                let mut cell = row[i].get(y).cloned().unwrap_or_default();
                while cell.0.last().is_some_and(|(c, _)| *c == ' ') {
                    cell.0.pop();
                }
                let free = w.saturating_sub(cell.width());
                let left = match align.get(i) {
                    Some(Alignment::Right) => free,
                    Some(Alignment::Center) => free / 2,
                    _ => 0,
                };
                text.add(&" ".repeat(left), Body);
                text.0.extend(cell.0);
                text.add(&" ".repeat(free - left + 1), Body);
            }
            text.add("│", Quiet);
            out.push(text);
        }
    }
    out.push(rule(['└', '┴', '┘']));
    out
}

pub(super) fn render(text: &str, width: usize, out: &mut Vec<Line>) {
    let mut quote = 0;
    for (n, block) in blocks(text).into_iter().enumerate() {
        let mut first = line(if n == 0 { "● " } else { "  " }, Accent);
        let mut next = line("  ", Body);
        let mut title = None;
        for (i, lead) in block.leads.iter().enumerate() {
            match *lead {
                Lead::Quote(id, kind) => {
                    let tone = kind.map_or(Quiet, |k| notice(k).1);
                    if id > quote {
                        quote = id;
                        title = kind.map(|k| (notice(k), next.clone()));
                    }
                    first.add("│ ", tone);
                    next.add("│ ", tone);
                }
                Lead::List(size) => {
                    let innermost = i + 1 == block.leads.len();
                    let mark = match block.marker {
                        Some(Marker::Bullet) => "• ".into(),
                        Some(Marker::Number(n)) => format!("{n}. "),
                        Some(Marker::Task(done)) => if done { "☑ " } else { "☐ " }.into(),
                        None => " ".repeat(size),
                    };
                    if innermost {
                        first.add(&mark, Muted);
                    } else {
                        first.add(&" ".repeat(size), Body);
                    }
                    next.add(&" ".repeat(size), Body);
                }
            }
        }
        if block.gap {
            out.push(if title.is_some() {
                line("", Body)
            } else {
                next.clone()
            });
        }
        if let Some(((name, tone), mut row)) = title {
            row.add("│ ", tone);
            row.add(&name, tone);
            out.push(row.clipped(width));
        }
        let room = width.saturating_sub(first.width());
        match block.kind {
            Kind::Heading(_, rich) => put(rows(&rich, true), out, width, first, next, true),
            Kind::Text(rich) => put(rows(&rich, false), out, width, first, next, true),
            Kind::Rule => {
                first.add(&"─".repeat(room), Quiet);
                out.push(first.clipped(width));
            }
            Kind::Image { src, alt } => {
                if !alt.is_empty() {
                    let mut row = Line::default();
                    row.add(&alt, Link);
                    if src != alt {
                        row.add(&format!(" ({src})"), Quiet);
                    }
                    put(vec![row], out, width, first, next, true);
                }
            }
            Kind::Code { language, text } => {
                first.add("╭─ ", Quiet);
                first.add(
                    if language.is_empty() {
                        "code"
                    } else {
                        &language
                    },
                    Muted,
                );
                out.push(first.clipped(width));
                next.add("│ ", Quiet);
                let code = highlight::lines(&text, &language)
                    .into_iter()
                    .map(|parts| {
                        let mut row = Line::default();
                        for (text, ink) in parts {
                            row.add(text, ink);
                        }
                        row
                    })
                    .collect();
                put(code, out, width, next.clone(), next, false);
            }
            Kind::Table { align, rows } => {
                for row in table(&align, &rows, room) {
                    let mut full = std::mem::replace(&mut first, next.clone());
                    full.0.extend(row.0);
                    out.push(full.clipped(width));
                }
            }
        }
    }
}

fn put(
    rows: Vec<Line>,
    out: &mut Vec<Line>,
    width: usize,
    mut first: Line,
    next: Line,
    words: bool,
) {
    for row in rows {
        let prefix = std::mem::replace(&mut first, next.clone());
        row.wrap(out, width, prefix, next.clone(), words);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(text: &str, width: usize) -> Vec<String> {
        let mut out = Vec::new();
        render(text, width, &mut out);
        out.iter()
            .map(|row| {
                let text: String = row.0.iter().map(|(c, _)| c).collect();
                assert!(row.width() <= width, "{text}");
                text.trim_end().to_owned()
            })
            .collect()
    }

    #[test]
    fn a_table_keeps_its_columns_and_alignment() {
        let text = "| Name | Size |\n|:--|--:|\n| `a.rs` | 7 |\n| **b** | 1200 |";
        assert_eq!(
            show(text, 40),
            [
                "● ┌──────┬──────┐",
                "  │ Name │ Size │",
                "  ├──────┼──────┤",
                "  │ a.rs │    7 │",
                "  │ b    │ 1200 │",
                "  └──────┴──────┘",
            ]
        );
    }

    #[test]
    fn a_wide_table_wraps_and_a_narrow_page_labels_each_cell() {
        let text = "|Case|What the client does|\n|--|--|\n|503|waits for the header and tries again|\n|500|returns the error|";
        let wide = show(text, 34);
        assert_eq!(wide[1], "  │ Case │ What the client does  │");
        assert!(
            wide.iter()
                .any(|row| row.contains("│ 503  │ waits for the header"))
        );
        assert!(
            wide.iter()
                .any(|row| row.contains("│      │ and tries again"))
        );
        let narrow = show(text, 15);
        assert_eq!(narrow[0], "● Case: 503");
        assert!(narrow.iter().any(|row| row.starts_with("  What the")));
        assert!(!narrow.iter().any(|row| row.contains('│')));
    }

    #[test]
    fn a_table_that_still_streams_has_its_final_shape() {
        let head = blocks("| A | B |\n|--|--|");
        let more = blocks("| A | B |\n|--|--|\n| 1 |");
        for (blocks, count) in [(head, 1), (more, 2)] {
            let [
                Block {
                    kind: Kind::Table { rows, .. },
                    ..
                },
            ] = &blocks[..]
            else {
                panic!("{blocks:?}");
            };
            assert_eq!(rows.len(), count);
            assert!(rows.iter().all(|row| row.len() == 2));
        }
        // An underline that is not finished does not enlarge the text above it.
        let blocks = blocks("Reading\n-");
        assert!(matches!(blocks[0].kind, Kind::Text(_)));
    }

    #[test]
    fn lists_nest_and_keep_their_numbers_and_states() {
        assert_eq!(
            show(
                "- one\n  - two\n    wraps\n- [x] done\n- [ ] open\n\n7. seven\n8. eight",
                30
            ),
            [
                "● • one",
                "    • two",
                "      wraps",
                "  ☑ done",
                "  ☐ open",
                "",
                "  7. seven",
                "  8. eight",
            ]
        );
    }

    #[test]
    fn notes_quotes_links_and_open_code_are_marked() {
        let rows = show(
            "> [!WARNING]\n> Hot\n\n> plain\n\n[docs](https://example.com) ~~old~~ *new*\n\n```rust\nlet a = 1;",
            60,
        );
        for part in [
            "  │ Warning",
            "│ Hot",
            "  │ plain",
            "  docs (https://example.com) old new",
            "  ╭─ rust",
            "  │ let a = 1;",
        ] {
            assert!(
                rows.iter().any(|row| row.contains(part)),
                "{part}\n{rows:#?}"
            );
        }
    }

    #[test]
    fn an_image_shows_its_alt_and_path_in_a_terminal() {
        let rows = show("![chart](docs/chart.png)", 60);
        assert_eq!(rows.len(), 1, "{rows:#?}");
        assert!(rows[0].contains("chart (docs/chart.png)"), "{rows:#?}");
        assert!(show("![](docs/chart.png)", 60).is_empty());
        let parsed = blocks("Before\n\n![chart](docs/chart.png)");
        assert!(
            parsed.iter().any(|block| matches!(
                &block.kind,
                Kind::Image { src, alt } if src == "docs/chart.png" && alt == "chart"
            )),
            "{parsed:?}"
        );
        let table = show("| Pic | N |\n|--|--|\n| ![chart](docs/chart.png) | 1 |", 60);
        assert!(
            table.iter().any(|row| row.contains("chart (docs/chart.png)")),
            "{table:#?}"
        );
    }

    #[test]
    fn narrow_columns_keep_their_width() {
        assert_eq!(columns(&[5., 6.], 20.), [5., 6.]);
        assert_eq!(columns(&[4., 50., 60.], 34.), [4., 15., 15.]);
        assert_eq!(columns(&[4., 12., 60.], 34.), [4., 12., 18.]);
    }
}
