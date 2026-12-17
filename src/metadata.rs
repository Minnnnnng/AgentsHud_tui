use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};
use wait_timeout::ChildExt;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);
const GIT_TTL: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GitStatus {
    pub branch: String,
    pub changes: usize,
}

#[derive(Clone, Debug)]
struct GitCacheEntry {
    status: GitStatus,
    head_mtime: Option<SystemTime>,
    checked_at: SystemTime,
}

#[derive(Default)]
pub struct GitCache {
    entries: HashMap<PathBuf, GitCacheEntry>,
}

impl GitCache {
    pub fn status(&mut self, cwd: &str) -> GitStatus {
        if cwd.is_empty() {
            return GitStatus::default();
        }
        let cwd = PathBuf::from(cwd);
        let head_mtime = git_head_mtime(&cwd);
        let now = SystemTime::now();
        if let Some(entry) = self.entries.get(&cwd) {
            if entry.head_mtime == head_mtime
                && now.duration_since(entry.checked_at).unwrap_or_default() < GIT_TTL
            {
                return entry.status.clone();
            }
        }
        let branch = if let Some(entry) = self.entries.get(&cwd) {
            if entry.head_mtime == head_mtime {
                entry.status.branch.clone()
            } else {
                run_git(&cwd, &["symbolic-ref", "--short", "HEAD"]).unwrap_or_default()
            }
        } else {
            run_git(&cwd, &["symbolic-ref", "--short", "HEAD"]).unwrap_or_default()
        };
        let status = match run_git(&cwd, &["status", "--porcelain"]) {
            Some(out) => GitStatus {
                branch,
                changes: count_porcelain_lines(&out),
            },
            None => GitStatus { branch, changes: 0 },
        };
        self.entries.insert(
            cwd,
            GitCacheEntry {
                status: status.clone(),
                head_mtime,
                checked_at: now,
            },
        );
        status
    }
}

fn git_head_mtime(cwd: &Path) -> Option<SystemTime> {
    let dot_git = cwd.join(".git");
    if dot_git.is_file() {
        return fs_mtime(&dot_git);
    }
    fs_mtime(&dot_git.join("HEAD"))
}

fn fs_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
}

fn run_git(cwd: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(cwd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = run_command(&mut command)?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn count_porcelain_lines(raw: &str) -> usize {
    let text = raw.trim_end_matches('\n');
    if text.is_empty() {
        0
    } else {
        text.split('\n').count()
    }
}

#[derive(Default)]
pub struct AgyCache {
    pid_conversations: HashMap<i64, String>,
    titles: HashMap<String, (Option<SystemTime>, String)>,
    lsof: Option<PathBuf>,
    sqlite: Option<PathBuf>,
}

impl AgyCache {
    pub fn title(&mut self, pid: i64) -> String {
        if pid <= 0 {
            return String::new();
        }
        let Some(home) = std::env::var_os("HOME") else {
            return String::new();
        };
        let root = Path::new(&home).join(".gemini").join("antigravity-cli");
        let database = root.join("conversation_summaries.db");
        let db_mtime = fs_mtime(&database);
        if db_mtime.is_none() {
            return String::new();
        }
        let id = match self.pid_conversations.get(&pid) {
            Some(id) => id.clone(),
            None => {
                let lsof = match self.lsof.clone() {
                    Some(path) => path,
                    None => {
                        let Some(path) = find_command("lsof", "/usr/sbin/lsof") else {
                            return String::new();
                        };
                        self.lsof = Some(path.clone());
                        path
                    }
                };
                let Some(id) = conversation_id_from_lsof(pid, &root, &lsof) else {
                    return String::new();
                };
                self.pid_conversations.insert(pid, id.clone());
                id
            }
        };
        if let Some((Some(mtime), title)) = self.titles.get(&id) {
            if Some(*mtime) == db_mtime {
                return title.clone();
            }
        }
        let sqlite = match self.sqlite.clone() {
            Some(path) => path,
            None => {
                let Some(path) = find_command("sqlite3", "/usr/bin/sqlite3") else {
                    return String::new();
                };
                self.sqlite = Some(path.clone());
                path
            }
        };
        let mut command = Command::new(sqlite);
        command
            .arg("-readonly")
            .arg(&database)
            .arg(format!(
                "SELECT title FROM conversation_summaries WHERE conversation_id = '{}'",
                id
            ))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let title = run_command(&mut command)
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
            .unwrap_or_default();
        self.titles.insert(id, (db_mtime, title.clone()));
        title
    }
}

fn conversation_id_from_lsof(pid: i64, root: &Path, lsof: &Path) -> Option<String> {
    let presence = std::fs::canonicalize(root.join("presence")).ok()?;
    let mut command = Command::new(lsof);
    command
        .arg("-nP")
        .arg("-p")
        .arg(pid.to_string())
        .arg("-Fn")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = run_command(&mut command)?;
    if !output.status.success() {
        return None;
    }
    let files = String::from_utf8_lossy(&output.stdout);
    let prefix = format!("n{}/", presence.display());
    let mut ids = files
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix(&prefix)?;
            let name = rest.strip_suffix(".lock")?;
            if is_uuid(name) {
                Some(name.to_ascii_lowercase())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    ids.sort();
    ids.dedup();
    if ids.len() == 1 {
        Some(ids.remove(0))
    } else {
        None
    }
}

fn find_command(name: &str, fallback: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let fallback_path = PathBuf::from(fallback);
    if fallback_path.is_file() {
        Some(fallback_path)
    } else {
        None
    }
}

pub fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (idx, byte) in bytes.iter().enumerate() {
        match idx {
            8 | 13 | 18 | 23 => {
                if *byte != b'-' {
                    return false;
                }
            }
            _ => {
                if !byte.is_ascii_hexdigit() {
                    return false;
                }
            }
        }
    }
    true
}

#[derive(Default)]
pub struct ComputerName {
    value: Option<String>,
}

impl ComputerName {
    pub fn get(&mut self, fallback: String) -> String {
        if let Some(value) = &self.value {
            return value.clone();
        }
        let mut command = Command::new("scutil");
        command
            .arg("--get")
            .arg("ComputerName")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let value = run_command(&mut command)
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| fallback.clone());
        self.value = Some(value.clone());
        value
    }
}

fn run_command(command: &mut Command) -> Option<Output> {
    let mut child = command.spawn().ok()?;
    match child.wait_timeout(COMMAND_TIMEOUT) {
        Ok(Some(_)) => child.wait_with_output().ok(),
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
        Err(_) => None,
    }
}
