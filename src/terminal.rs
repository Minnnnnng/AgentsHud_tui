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
        terminal.write(b"\x1b[?1049h\x1b[?25l")?;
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
        let _ = self.write(b"\x1b[?25h\x1b[?1049l");
        let _ = self.flush();
        unsafe {
            let _ = tcsetattr(io::stdin().as_raw_fd(), TCSANOW, &self.original);
        }
    }
}
