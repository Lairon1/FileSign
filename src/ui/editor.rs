//! Single-line filter. Offsets in the buffer are always UTF-8 boundaries.
//! DirectWrite hit testing uses UTF-16 indices, converted only at the edge.
use super::draw::{Font, Fonts, Text};
use tao::keyboard::{KeyCode, ModifiersState};

#[derive(Default)]
pub struct Editor {
    pub text: String,
    caret: usize,
    anchor: usize,
    pub offset: f32,
}
impl Editor {
    fn select(&mut self, pos: usize, extend: bool) {
        self.caret = pos;
        if !extend {
            self.anchor = pos;
        }
    }
    fn range(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub fn insert(&mut self, s: &str) {
        let range = self.range();
        let spare = 256 - (self.text.chars().count() - self.text[range.clone()].chars().count());
        let value: String = s.chars().filter(|c| !c.is_control()).take(spare).collect();
        let pos = range.start + value.len();
        self.text.replace_range(range, &value);
        self.select(pos, false);
    }
    fn step(&self, right: bool, word: bool) -> usize {
        let mut i = self.caret;
        let mut content = false;
        while if right { i < self.text.len() } else { i > 0 } {
            let c = if right {
                self.text[i..].chars().next()
            } else {
                self.text[..i].chars().next_back()
            }
            .unwrap();
            if content && c.is_whitespace() {
                break;
            }
            content |= !c.is_whitespace();
            if right {
                i += c.len_utf8();
            } else {
                i -= c.len_utf8();
            }
            if !word {
                break;
            }
        }
        i
    }
    pub fn key(&mut self, k: KeyCode, m: ModifiersState, input: Option<&str>) {
        use KeyCode::*;
        let ctrl = m.control_key();
        let shift = m.shift_key();
        match k {
            KeyA if ctrl => {
                self.anchor = 0;
                self.caret = self.text.len();
            }
            KeyV if ctrl => {
                if let Ok(s) = clipboard_win::get_clipboard_string() {
                    self.insert(&s)
                }
            }
            KeyC | KeyX if ctrl => {
                if !self.range().is_empty()
                    && clipboard_win::set_clipboard_string(&self.text[self.range()]).is_ok()
                    && k == KeyX
                {
                    self.insert("");
                }
            }
            Home => self.select(0, shift),
            End => self.select(self.text.len(), shift),
            ArrowLeft | ArrowRight => {
                let right = k == ArrowRight;
                let range = self.range();
                let next = if !shift && !range.is_empty() {
                    if right { range.end } else { range.start }
                } else {
                    self.step(right, ctrl)
                };
                self.select(next, shift);
            }
            Backspace | Delete => {
                if self.range().is_empty() {
                    self.anchor = self.step(k == Delete, ctrl);
                }
                self.insert("");
            }
            _ if !ctrl
                && !m.alt_key()
                && let Some(s) = input
                && s.chars().any(|c| !c.is_control()) =>
            {
                self.insert(s)
            }
            _ => {}
        }
    }
    pub fn click(&mut self, fonts: &Fonts, x: f32, extend: bool) {
        let text = fonts.line(&self.text, Font::Body);
        let index = text.index(x + self.offset);
        let mut pos = 0;
        let mut units = 0;
        for c in self.text.chars() {
            if units >= index {
                break;
            }
            pos += c.len_utf8();
            units += c.len_utf16() as u32;
        }
        self.select(pos, extend);
    }
    pub fn positions(&mut self, t: &Text, width: f32) -> (f32, f32) {
        let pos = |n| t.caret(self.text[..n].encode_utf16().count() as u32);
        let caret = pos(self.caret);
        self.offset = self
            .offset
            .max(caret - width)
            .min(caret)
            .min((t.w - width).max(0.));
        (caret - self.offset, pos(self.anchor) - self.offset)
    }
}
