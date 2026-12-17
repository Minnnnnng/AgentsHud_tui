use libc::{c_int, poll, pollfd, POLLHUP, POLLIN};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static RESIZE_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_resize(_signal: c_int) {
    RESIZE_REQUESTED.store(true, Ordering::Release);
}

pub fn install_resize_handler() -> Result<(), String> {
    let result = unsafe {
        libc::signal(
            libc::SIGWINCH,
            handle_resize as *const () as libc::sighandler_t,
        )
    };
    if result == libc::SIG_ERR {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

pub fn take_resize() -> bool {
    RESIZE_REQUESTED.swap(false, Ordering::AcqRel)
}

pub enum ReactorEvent {
    Read(i32),
    Closed(i32),
}

pub struct Reactor {
    sources: Vec<i32>,
}

impl Reactor {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            sources: Vec::new(),
        })
    }

    pub fn register_read(&mut self, fd: c_int) -> Result<(), String> {
        if !self.sources.contains(&fd) {
            self.sources.push(fd);
        }
        Ok(())
    }

    pub fn wait(&self, deadline: Option<Instant>) -> Result<Vec<ReactorEvent>, String> {
        let mut fds = self
            .sources
            .iter()
            .map(|fd| pollfd {
                fd: *fd,
                events: POLLIN,
                revents: 0,
            })
            .collect::<Vec<_>>();
        let timeout = deadline.map(|deadline| {
            let duration = deadline.saturating_duration_since(Instant::now());
            duration.as_millis().min(i32::MAX as u128) as c_int
        });
        let timeout: c_int = timeout.unwrap_or(-1);
        let count = unsafe { poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
        if count < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                return Ok(Vec::new());
            }
            return Err(format!("poll wait: {}", error));
        }
        Ok(fds
            .into_iter()
            .filter(|fd| fd.revents != 0)
            .filter_map(|fd| {
                if fd.revents & POLLHUP != 0 {
                    Some(ReactorEvent::Closed(fd.fd))
                } else if fd.revents & POLLIN != 0 {
                    Some(ReactorEvent::Read(fd.fd))
                } else {
                    None
                }
            })
            .collect())
    }
}

pub fn stdin_fd() -> c_int {
    use std::os::fd::AsRawFd;
    std::io::stdin().as_raw_fd()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn poll_wait_accepts_short_timeout() {
        let mut reactor = Reactor::new().unwrap();
        reactor.register_read(0).unwrap();
        let deadline = Instant::now() + Duration::from_millis(10);
        reactor.wait(Some(deadline)).unwrap();
    }
}
