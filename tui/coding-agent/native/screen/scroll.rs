//! Map terminal cells back to positions in the wrapped transcript.
use super::{Ink, Landmark, Painter, sight};
use agents_runtime::native::drive::Area;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

/// The key that returns to the newest text.
pub(super) const LATEST: &str = "Ctrl+End";

#[derive(Default)]
pub(super) struct Scrollbar {
    column: usize,
    top: usize,
    height: usize,
    thumb: usize,
    travel: usize,
    /// The kind and the line of the place that each cell marks.
    marks: Vec<Option<(Landmark, usize)>>,
}

impl Scrollbar {
    pub(super) fn new(
        column: usize,
        top: usize,
        height: usize,
        overflow: usize,
        start: usize,
        marks: Vec<Option<(Landmark, usize)>>,
    ) -> Self {
        // A nonempty track always has at least one row of thumb and one of travel.
        let travel = if overflow == 0 {
            0
        } else {
            height - (height * height / (height + overflow)).max(1)
        };
        let thumb = (start * travel + overflow / 2)
            .checked_div(overflow)
            .unwrap_or(0);
        Self {
            column,
            top,
            height,
            thumb,
            travel,
            marks,
        }
    }

    fn mark(&self, y: usize) -> Option<(Landmark, usize)> {
        self.marks.get(y).copied().flatten()
    }

    pub(super) fn cell(&self, row: usize) -> Option<(usize, char, Ink)> {
        let y = row.checked_sub(self.top)?;
        if self.travel == 0 || y >= self.height {
            return None;
        }
        let thumb = (self.thumb..self.thumb + self.height - self.travel).contains(&y);
        let place = self.mark(y).map(|(kind, _)| kind.ink());
        let (mark, ink) = match place {
            _ if thumb => ('█', place.unwrap_or(Ink::Accent)),
            Some(ink) => ('━', ink),
            None => ('│', Ink::Quiet),
        };
        Some((self.column, mark, ink))
    }
}

pub(super) fn navigate(key: KeyEvent, scroll: &mut usize, page: usize, overflow: usize) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    *scroll = match key.code {
        KeyCode::PageUp => scroll.saturating_add(page).min(overflow),
        KeyCode::PageDown => scroll.saturating_sub(page),
        KeyCode::Home if ctrl => overflow,
        KeyCode::End if ctrl => 0,
        _ => return false,
    };
    true
}

impl Painter {
    pub(in crate::native) fn navigate(&mut self, key: KeyEvent, scroll: &mut usize) -> bool {
        let moved = navigate(key, scroll, self.frame.bar.height, self.frame.overflow);
        if moved {
            self.grab = None;
        }
        moved
    }

    /// What takes a click, for a program: the tool rows with an output and
    /// the marks beside the thumb.
    pub(in crate::native) fn drawn(&self) -> Vec<sight::Drawn> {
        let (frame, bar) = (&self.frame, &self.frame.bar);
        let area = |x: usize, row: usize, width: usize| Area {
            x: x as i64,
            y: row as i64,
            width: width as i64,
            height: 1,
        };
        let calls = frame.calls.iter().map(|&(row, call)| {
            let width = frame.lines[row].width();
            (sight::output(call), area(frame.inset, row, width))
        });
        let marks = sight::marks(&bar.marks)
            .into_iter()
            .filter_map(|(y, name)| {
                let row = bar.top + y;
                matches!(bar.cell(row), Some((_, '━', _))).then(|| (name, area(bar.column, row, 1)))
            });
        calls.chain(marks).collect()
    }

    pub(in crate::native) fn mouse(&mut self, event: MouseEvent, scroll: &mut usize) -> bool {
        use MouseEventKind::*;
        let bar = &self.frame.bar;
        let x = usize::from(event.column);
        let y = usize::from(event.row);
        let max = self.frame.overflow;
        let old = *scroll;
        match event.kind {
            ScrollUp => *scroll = scroll.saturating_add(3).min(max),
            ScrollDown => *scroll = scroll.saturating_sub(3),
            Down(MouseButton::Left) if bar.travel > 0 && x == bar.column => match bar.cell(y) {
                Some((_, '█', _)) => self.grab = Some(y - bar.top - bar.thumb),
                Some((_, '━', _)) => {
                    let line = bar.mark(y - bar.top).map_or(0, |(_, line)| line);
                    *scroll = max - line.saturating_sub(1).min(max);
                }
                Some(_) if y < bar.top + bar.thumb => {
                    *scroll = scroll.saturating_add(bar.height).min(max)
                }
                Some(_) => *scroll = scroll.saturating_sub(bar.height),
                None => {}
            },
            Down(MouseButton::Left) if (self.frame.inset..bar.column).contains(&x) => {
                self.grab = None;
                let call = self.frame.calls.iter().find(|(row, _)| *row == y);
                self.chosen = call.map(|(_, call)| *call);
                return self.chosen.is_some();
            }
            Drag(MouseButton::Left) if bar.travel > 0 => {
                if let Some(grab) = self.grab {
                    let thumb = y.saturating_sub(bar.top + grab).min(bar.travel);
                    if thumb != bar.thumb {
                        *scroll = max - (thumb * max + bar.travel / 2) / bar.travel;
                    }
                }
            }
            Up(_) | Down(_) => self.grab = None,
            _ => {}
        }
        *scroll != old
    }
}
