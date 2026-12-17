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

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<(Key, String)> {
        self.pending.extend_from_slice(bytes);
        let mut keys = Vec::new();
        while !self.pending.is_empty() {
            if let Some((key, text, consumed)) = parse(&self.pending) {
                self.pending.drain(..consumed);
                keys.push((key, text));
            } else if self.pending.first() == Some(&0x1b) && self.pending.len() == 1 {
                self.pending.clear();
                keys.push((Key::ExitFilter, String::new()));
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

fn parse(bytes: &[u8]) -> Option<(Key, String, usize)> {
    match bytes[0] {
        0x03 => Some((Key::Quit, String::new(), 1)),
        0x0d | 0x0a => Some((Key::Confirm, String::new(), 1)),
        0x7f | 0x08 => Some((Key::Backspace, String::new(), 1)),
        0x15 => Some((Key::Clear, String::new(), 1)),
        0x09 => Some((Key::NextHost, String::new(), 1)),
        b'j' => Some((Key::Down, String::new(), 1)),
        b'k' => Some((Key::Up, String::new(), 1)),
        b'g' => Some((Key::First, String::new(), 1)),
        b'G' => Some((Key::Last, String::new(), 1)),
        b'/' => Some((Key::EnterFilter, String::new(), 1)),
        b']' => Some((Key::NextHost, String::new(), 1)),
        b'[' => Some((Key::PrevHost, String::new(), 1)),
        b'r' => Some((Key::Refresh, String::new(), 1)),
        b'q' => Some((Key::Quit, String::new(), 1)),
        0x1b => parse_escape(bytes),
        byte if byte >= 0x20 => {
            let len = utf8_len(byte);
            if bytes.len() < len {
                None
            } else {
                let text = String::from_utf8_lossy(&bytes[..len]).into_owned();
                Some((Key::Text, text, len))
            }
        }
        _ => Some((Key::Text, String::new(), 1)),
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
                b'Z' => return Some((Key::PrevHost, String::new(), idx + 1)),
                0x7e => return Some((Key::Text, String::new(), idx + 1)),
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
