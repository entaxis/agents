//! The settings page in terminal cells. The Spec makes its rows.
use super::{Frame, Ink::*, Layout, Line, View, line, scroll::Scrollbar};
use agents_runtime::native::settings::{Page, Row};
use std::ops::Range;

const LABEL: usize = 34;
/// From this width the note stands beside the value.
const WIDE: usize = 100;
const NOTE: usize = 26;

fn choice(row: &Row, chosen: bool) -> Line {
    match row.setting {
        Some(_) if chosen => line(&format!("‹ {} ›", row.value), Accent),
        _ => line(&row.value, Body),
    }
}

fn add(lines: &mut Vec<Line>, row: &Row, chosen: bool, width: usize, compact: bool) {
    let mut label = line(if chosen { "› " } else { "  " }, Accent);
    let ink = match row.setting {
        _ if chosen => Strong,
        Some(_) => Body,
        None => Quiet,
    };
    label.add(&row.label, ink);
    let mut value = choice(row, chosen);
    let column = line(&" ".repeat(if compact { 4 } else { LABEL }), Body);
    let mut note = line(&row.note, Quiet);
    if compact {
        // A short value stands at the end of the row, a long one below it.
        if label.width() + value.width() + 2 <= width {
            lines.push(label.right(value, width));
        } else {
            lines.push(label.clipped(width));
            value.wrap(lines, width, column.clone(), column.clone(), true);
        }
    } else {
        label.add(&" ".repeat(LABEL.saturating_sub(label.width())), Body);
        if width >= WIDE && !row.note.is_empty() {
            let gap = NOTE.saturating_sub(value.width()).max(3);
            value.add(&" ".repeat(gap), Body);
            value.0.append(&mut note.0);
        }
        value.wrap(lines, width, label, column.clone(), true);
    }
    if !note.0.is_empty() {
        note.wrap(lines, width, column.clone(), column, true);
    }
}

fn text(page: &Page, selected: usize, width: usize, compact: bool) -> (Vec<Line>, Range<usize>) {
    let mut lines = Vec::new();
    let mut place = 0..0;
    let mut index = 0;
    for section in &page.sections {
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        lines.push(line(&section.title, Muted).clipped(width));
        for row in &section.rows {
            let from = lines.len();
            add(&mut lines, row, index == selected, width, compact);
            if index == selected {
                place = from..lines.len();
            }
            index += 1;
        }
    }
    (lines, place)
}

pub(super) fn board(page: &Page, view: &View<'_>, layout: &Layout, rows: usize) -> Frame {
    let width = layout.width;
    let mut heading = super::brand();
    heading.add(" ", Body);
    heading.add(&layout.title, Strong);
    let call = layout.attention.as_ref().map(super::attention);
    let mut lines = vec![heading.right(call.unwrap_or_default(), width)];
    lines.resize(1 + layout.header_gap, Line::default());
    if page.asks {
        // The question stands above the list, which keeps three rows.
        let mut asked = Vec::new();
        let plain = Line::default;
        line(&page.notice, Warning).wrap(&mut asked, width, plain(), plain(), true);
        lines.extend(asked.into_iter().take(rows.saturating_sub(lines.len() + 5)));
        lines.resize(lines.len() + layout.header_gap, Line::default());
    }

    let (text, place) = text(page, view.selected, width, layout.compact);
    let top = lines.len();
    let height = rows - top - 2;
    let overflow = text.len().saturating_sub(height);
    // The chosen row stays near the middle.
    let middle = (place.start + place.end) / 2;
    let start = middle.saturating_sub(height / 2).min(overflow);
    lines.extend(text.into_iter().skip(start).take(height));
    lines.resize(rows - 2, Line::default());
    let status = if page.asks { "" } else { view.status };
    lines.push(line(status, Warning).clipped(width));
    lines.push(super::footer(layout, "", Quiet, width));
    Frame {
        lines,
        inset: layout.inset,
        bar: Scrollbar::new(
            layout.inset + width,
            top,
            height,
            overflow,
            start,
            Vec::new(),
        ),
        ..Frame::default()
    }
}
