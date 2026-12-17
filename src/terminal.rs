use libc::{ioctl, tcgetattr, tcsetattr, termios, winsize, TCSANOW, TIOCGWINSZ};
use std::io::{self, Write};
use std::os::fd::AsRawFd;

pub struct Terminal {
    original: termios,
}

impl Terminal {
    pub fn new() -> io::Result<Self> {
        let mut original = unsafe { std::mem::zeroed::<termios>() };
        if unsafe { tcgetattr(io::stdin().as_raw_fd(), &mut original) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut raw = original;
        unsafe {
            libc::cfmakeraw(&mut raw);
            raw.c_cc[libc::VMIN] = 1;
            raw.c_cc[libc::VTIME] = 0;
            if tcsetattr(io::stdin().as_raw_fd(), TCSANOW, &raw) != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        let mut terminal = Self { original };
        terminal.write(b"\x1b[?1049h\x1b[?25l\x1b[?7l")?;
        terminal.flush()?;
        Ok(terminal)
    }

    pub fn size(&self) -> (usize, usize) {
        let mut size = winsize {
            ws_row: 0,
            ws_col: 0,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let result = unsafe { ioctl(io::stdout().as_raw_fd(), TIOCGWINSZ, &mut size) };
        if result == 0 && size.ws_col > 0 && size.ws_row > 0 {
            (size.ws_col as usize, size.ws_row as usize)
        } else {
            (80, 24)
        }
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut stdout = io::stdout();
        stdout.write_all(bytes)?;
        Ok(())
    }

    pub fn flush(&mut self) -> io::Result<()> {
        io::stdout().flush()
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.write(b"\x1b[?7h\x1b[?25h\x1b[?1049l");
        let _ = self.flush();
        unsafe {
            let _ = tcsetattr(io::stdin().as_raw_fd(), TCSANOW, &self.original);
        }
    }
}

/// Encodes either a full-screen repaint or a line-level diff into `output`,
/// wrapping non-empty updates in DEC Mode 2026 synchronized output markers.
pub fn encode_frame_diff(previous: &[String], lines: &[String], force: bool, output: &mut Vec<u8>) {
    output.clear();
    if force || previous.len() != lines.len() {
        output.extend_from_slice(b"\x1b[?2026h\x1b[H\x1b[2J");
        for (idx, line) in lines.iter().enumerate() {
            let _ = write!(output, "\x1b[{};1H\x1b[2K{}", idx + 1, line);
        }
        output.extend_from_slice(b"\x1b[?2026l");
        return;
    }

    for (idx, (old, new)) in previous.iter().zip(lines.iter()).enumerate() {
        if old != new {
            if output.is_empty() {
                output.extend_from_slice(b"\x1b[?2026h");
            }
            let _ = write!(output, "\x1b[{};1H\x1b[2K{}", idx + 1, new);
        }
    }
    if !output.is_empty() {
        output.extend_from_slice(b"\x1b[?2026l");
    }
}

#[cfg(test)]
mod tests {
    use super::encode_frame_diff;

    #[test]
    fn force_or_length_change_emits_synchronized_full_repaint() {
        let prev = vec!["a".to_string(), "b".to_string()];
        let next = vec!["a".to_string(), "b".to_string()];
        let mut out = Vec::new();
        encode_frame_diff(&prev, &next, true, &mut out);
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with("\x1b[?2026h\x1b[H\x1b[2J"));
        assert!(s.contains("\x1b[1;1H\x1b[2Ka\x1b[2;1H\x1b[2Kb"));
        assert!(s.ends_with("\x1b[?2026l"));

        let shorter = vec!["a".to_string()];
        let mut out = Vec::new();
        encode_frame_diff(&prev, &shorter, false, &mut out);
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with("\x1b[?2026h\x1b[H\x1b[2J"));
        assert!(s.ends_with("\x1b[?2026l"));
    }

    #[test]
    fn identical_frames_produce_empty_output() {
        let prev = vec!["row1".to_string(), "row2".to_string()];
        let next = vec!["row1".to_string(), "row2".to_string()];
        let mut out = Vec::from(*b"stale");
        encode_frame_diff(&prev, &next, false, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn changed_and_cleared_lines_emit_only_diff_rows() {
        let prev = vec!["same".to_string(), "old".to_string(), "gone".to_string()];
        let next = vec!["same".to_string(), "new".to_string(), String::new()];
        let mut out = Vec::new();
        encode_frame_diff(&prev, &next, false, &mut out);
        let s = String::from_utf8(out).unwrap();
        assert!(!s.contains("\x1b[2J"));
        assert!(!s.contains("same"));
        assert_eq!(
            s,
            "\x1b[?2026h\x1b[2;1H\x1b[2Knew\x1b[3;1H\x1b[2K\x1b[?2026l"
        );
    }
}
