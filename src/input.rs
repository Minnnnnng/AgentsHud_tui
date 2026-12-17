use crate::app::Key;

pub struct InputParser {
    pending: Vec<u8>,
}

impl Default for InputParser {
    fn default() -> Self {
        Self::new()
    }
}

impl InputParser {
    pub fn new() -> Self {
        Self {
            pending: Vec::new(),
        }
    }

    pub fn feed(&mut self, bytes: &[u8], search_input_focused: bool) -> Vec<(Key, String)> {
        self.pending.extend_from_slice(bytes);
        let mut search_input_focused = search_input_focused;
        let mut keys = Vec::new();
        while !self.pending.is_empty() {
            if let Some((key, text, consumed)) = parse(&self.pending, search_input_focused) {
                self.pending.drain(..consumed);
                keys.push((key, text));
                match key {
                    Key::EnterFilter if !search_input_focused => search_input_focused = true,
                    Key::ExitFilter if search_input_focused => search_input_focused = false,
                    _ => {}
                }
            } else if self.pending.first() == Some(&0x1b) && self.pending.len() == 1 {
                self.pending.clear();
                keys.push((Key::ExitFilter, String::new()));
                search_input_focused = false;
            } else if self.pending.first() == Some(&0x1b) {
                // Wait for the rest of an escape sequence; a future feed supplies it.
                break;
            } else {
                self.pending.clear();
            }
        }
        keys
    }
}

fn parse(bytes: &[u8], search_input_focused: bool) -> Option<(Key, String, usize)> {
    if search_input_focused {
        return parse_search_input(bytes);
    }

    match bytes[0] {
        0x03 => Some((Key::Quit, String::new(), 1)),
        0x0d | 0x0a => Some((Key::Confirm, String::new(), 1)),
        0x7f | 0x08 => Some((Key::Backspace, String::new(), 1)),
        0x15 => Some((Key::Clear, String::new(), 1)),
        0x09 => Some((Key::NextBoardPage, String::new(), 1)),
        b'j' => Some((Key::Down, String::new(), 1)),
        b'k' => Some((Key::Up, String::new(), 1)),
        b'h' => Some((Key::Left, String::new(), 1)),
        b'l' => Some((Key::Right, String::new(), 1)),
        b'g' => Some((Key::First, String::new(), 1)),
        b'G' => Some((Key::Last, String::new(), 1)),
        b'v' => Some((Key::ToggleView, String::new(), 1)),
        b'/' => Some((Key::EnterFilter, String::new(), 1)),
        b']' => Some((Key::NextHost, String::new(), 1)),
        b'[' => Some((Key::PrevHost, String::new(), 1)),
        b'r' => Some((Key::Refresh, String::new(), 1)),
        b'q' => Some((Key::Quit, String::new(), 1)),
        0x1b => parse_escape(bytes),
        byte if byte >= 0x20 => parse_utf8(bytes),
        _ => Some((Key::Text, String::new(), 1)),
    }
}

fn parse_search_input(bytes: &[u8]) -> Option<(Key, String, usize)> {
    match bytes[0] {
        0x03 => Some((Key::Quit, String::new(), 1)),
        0x0d | 0x0a => Some((Key::Confirm, String::new(), 1)),
        0x7f | 0x08 => Some((Key::Backspace, String::new(), 1)),
        0x15 => Some((Key::Clear, String::new(), 1)),
        0x09 => Some((Key::NextBoardPage, String::new(), 1)),
        0x1b => parse_escape(bytes).map(|(key, text, consumed)| {
            let key = if key == Key::PrevBoardPage {
                Key::PrevBoardPage
            } else {
                Key::Text
            };
            (key, text, consumed)
        }),
        byte if byte >= 0x20 => parse_utf8(bytes),
        _ => Some((Key::Text, String::new(), 1)),
    }
}

fn parse_utf8(bytes: &[u8]) -> Option<(Key, String, usize)> {
    let len = utf8_len(bytes[0]);
    if bytes.len() < len {
        None
    } else {
        let text = String::from_utf8_lossy(&bytes[..len]).into_owned();
        Some((Key::Text, text, len))
    }
}

fn parse_escape(bytes: &[u8]) -> Option<(Key, String, usize)> {
    if bytes.len() < 2 || bytes[1] != b'[' {
        return None;
    }
    for (idx, byte) in bytes.iter().enumerate().skip(2) {
        if !(0x30..=0x3f).contains(byte) {
            match byte {
                b'A' => return Some((Key::Up, String::new(), idx + 1)),
                b'B' => return Some((Key::Down, String::new(), idx + 1)),
                b'Z' => return Some((Key::PrevBoardPage, String::new(), idx + 1)),
                _ => return Some((Key::Text, String::new(), idx + 1)),
            }
        }
    }
    None
}

fn utf8_len(byte: u8) -> usize {
    if byte < 0x80 {
        1
    } else if byte >> 5 == 0b110 {
        2
    } else if byte >> 4 == 0b1110 {
        3
    } else if byte >> 3 == 0b11110 {
        4
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_mode_keeps_navigation_shortcuts() {
        let mut parser = InputParser::new();
        let keys = parser.feed(b"jk", false);
        assert_eq!(
            keys,
            vec![(Key::Down, String::new()), (Key::Up, String::new())]
        );

        let keys = parser.feed(b"q", false);
        assert_eq!(keys, vec![(Key::Quit, String::new())]);
    }

    #[test]
    fn search_input_mode_treats_shortcut_characters_as_text() {
        let mut parser = InputParser::new();
        let keys = parser.feed(b"jk/gG/rq/[]", true);

        assert_eq!(
            keys,
            vec![
                (Key::Text, "j".into()),
                (Key::Text, "k".into()),
                (Key::Text, "/".into()),
                (Key::Text, "g".into()),
                (Key::Text, "G".into()),
                (Key::Text, "/".into()),
                (Key::Text, "r".into()),
                (Key::Text, "q".into()),
                (Key::Text, "/".into()),
                (Key::Text, "[".into()),
                (Key::Text, "]".into()),
            ]
        );
    }

    #[test]
    fn entering_search_in_one_input_batch_switches_remaining_bytes_to_text() {
        let mut parser = InputParser::new();
        let keys = parser.feed(b"/jk\n", false);

        assert_eq!(
            keys,
            vec![
                (Key::EnterFilter, String::new()),
                (Key::Text, "j".into()),
                (Key::Text, "k".into()),
                (Key::Confirm, String::new()),
            ]
        );
    }

    #[test]
    fn search_input_mode_keeps_host_switch_keys() {
        let mut parser = InputParser::new();
        let tab = parser.feed(&[0x09], true);
        assert_eq!(tab, vec![(Key::NextBoardPage, String::new())]);

        let shift_tab = parser.feed(b"\x1b[Z", true);
        assert_eq!(shift_tab, vec![(Key::PrevBoardPage, String::new())]);
    }

    #[test]
    fn search_input_mode_keeps_control_keys() {
        let mut parser = InputParser::new();
        let keys = parser.feed(&[0x0d, 0x7f, 0x15, 0x1b], true);
        assert_eq!(
            keys,
            vec![
                (Key::Confirm, String::new()),
                (Key::Backspace, String::new()),
                (Key::Clear, String::new()),
                (Key::ExitFilter, String::new()),
            ]
        );
    }
}
