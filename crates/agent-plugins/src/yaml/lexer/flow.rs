//! The lexer's flow collections (`dist/parse/lexer.js`, `parseFlowCollection` and the items it
//! reads).

use super::{Lexeme, Lexer, Line, State, is_empty, is_not_anchor_char};
use crate::yaml::units::{signed, unit};

impl Lexer<'_> {
    pub(super) fn parse_flow_collection(&mut self) -> State {
        let mut indent = -1;
        loop {
            let newline = self.push_newline();
            let mut spaces = 0;
            if newline > 0 {
                spaces = self.push_spaces(false);
                self.indent_value = spaces;
                indent = spaces;
            }
            spaces += self.push_spaces(true);
            if newline + spaces == 0 {
                break;
            }
        }
        let line = self.get_line();
        let first = self.line_at(line, 0);
        let at_marker = indent == 0
            && (self.line_starts_with(line, "---") || self.line_starts_with(line, "..."))
            && is_empty(self.line_at(line, 3));
        if (indent != -1 && indent < self.indent_next && first != Some(unit('#'))) || at_marker {
            // A terminal `]` or `}` at the indent of the opening one is technically invalid, but
            // failing there would surprise users.
            let at_flow_end_marker = indent == self.indent_next - 1
                && self.flow_level == 1
                && (first == Some(unit(']')) || first == Some(unit('}')));
            if !at_flow_end_marker {
                // An error.
                self.flow_level = 0;
                self.out.push(Lexeme::FlowEnd);
                return self.parse_line_start();
            }
        }
        let mut n = 0;
        while self.line_at(line, n) == Some(unit(',')) {
            n += self.push_count(1);
            n += self.push_spaces(true);
            self.flow_key = false;
        }
        n += self.push_indicators();
        self.flow_item(line, n)
    }

    pub(super) fn line_starts_with(&self, line: Line, prefix: &str) -> bool {
        prefix
            .encode_utf16()
            .enumerate()
            .all(|(index, expected)| self.line_at(line, signed(index)) == Some(expected))
    }

    /// The token at `line[n]` inside a flow collection.
    pub(super) fn flow_item(&mut self, line: Line, n: isize) -> State {
        let Some(next) = self.line_at(line, n) else {
            return State::Flow;
        };
        match char::from_u32(u32::from(next)).unwrap_or('\0') {
            '#' => {
                self.push_count(line.end - line.start - n);
                State::Flow
            }
            '{' | '[' => {
                self.push_count(1);
                self.flow_key = false;
                self.flow_level += 1;
                State::Flow
            }
            '}' | ']' => {
                self.push_count(1);
                self.flow_key = true;
                self.flow_level = self.flow_level.saturating_sub(1);
                if self.flow_level > 0 {
                    State::Flow
                } else {
                    State::Doc
                }
            }
            '*' => {
                self.push_until(is_not_anchor_char);
                State::Flow
            }
            '"' | '\'' => {
                self.flow_key = true;
                self.parse_quoted_scalar()
            }
            ':' if self.flow_key
                || is_empty(self.char_at(1))
                || self.char_at(1) == Some(unit(',')) =>
            {
                self.flow_key = false;
                self.push_count(1);
                self.push_spaces(true);
                State::Flow
            }
            _ => {
                self.flow_key = false;
                self.parse_plain_scalar()
            }
        }
    }
}
