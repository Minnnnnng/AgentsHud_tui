use crate::collect::{CollectOutput, LuaList};
use crate::domain::Host;
use serde::Deserialize;
use std::path::PathBuf;
use std::process::Command;

const COLLECT_SCRIPT: &str = include_str!("../internal/agents/collect.lua");

#[derive(Debug, Deserialize)]
struct HostsResponse {
    hosts: LuaList<HostWrapper>,
}

#[derive(Debug, Deserialize)]
struct HostWrapper {
    host: Option<HostRecord>,
}

#[derive(Debug, Deserialize)]
struct HostRecord {
    #[serde(default)]
    id: String,
    #[serde(default)]
    label: String,
}

pub struct RexCli {
    pub bin: PathBuf,
}

impl RexCli {
    pub fn locate() -> Option<Self> {
        let bin = locate_rex()?;
        Some(Self { bin })
    }

    pub fn hosts(&self, local_label: &str) -> Result<Vec<Host>, String> {
        let mut command = Command::new(&self.bin);
        command
            .arg("--timeout")
            .arg("4s")
            .arg("hosts")
            .arg("--json");
        let output = command
            .output()
            .map_err(|error| format!("run rex hosts: {}", error))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() {
                "rex hosts failed".to_string()
            } else {
                stderr
            });
        }
        let response: HostsResponse = serde_json::from_slice(&output.stdout)
            .map_err(|error| format!("decode rex hosts: {}", error))?;
        let mut hosts = vec![Host::local(local_label)];
        let mut seen = vec![String::from("local"), local_label.to_string()];
        for wrapper in response.hosts.0 {
            let Some(record) = wrapper.host else { continue };
            let label = if record.label.trim().is_empty() {
                record.id.trim().to_string()
            } else {
                record.label.trim().to_string()
            };
            if label.is_empty() || seen.contains(&label) {
                continue;
            }
            seen.push(label.clone());
            hosts.push(Host::remote(label));
        }
        Ok(hosts)
    }

    pub fn collect(&self, host: &Host, timeout_secs: u64) -> Result<CollectOutput, String> {
        let mut command = Command::new(&self.bin);
        command.arg("--timeout").arg(format!("{}s", timeout_secs));
        if let Some(server) = &host.server {
            command.arg("-S").arg(server);
        }
        command
            .arg("do")
            .arg("-e")
            .arg(COLLECT_SCRIPT)
            .arg("--json");
        let output = command
            .output()
            .map_err(|error| format!("run rex collect: {}", error))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() {
                "rex collect failed".to_string()
            } else {
                stderr
            });
        }
        serde_json::from_slice(&output.stdout)
            .map_err(|error| format!("decode rex output: {}", error))
    }
}

pub fn locate_rex() -> Option<PathBuf> {
    if let Some(bin) = std::env::var_os("REX_BIN") {
        let path = PathBuf::from(bin);
        if is_executable(&path) {
            return Some(path);
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join("rex");
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    let home = std::env::var_os("HOME")?;
    let fallbacks = [
        PathBuf::from("/opt/homebrew/bin/rex"),
        PathBuf::from("/usr/local/bin/rex"),
        PathBuf::from(&home).join(".local").join("bin").join("rex"),
        PathBuf::from(&home)
            .join("Library")
            .join("Application Support")
            .join("com.superlogical.rex")
            .join("RexServer")
            .join("Versions")
            .join("Current")
            .join("Rex Server.app")
            .join("Contents")
            .join("MacOS")
            .join("rex"),
    ];
    fallbacks.into_iter().find(is_executable)
}

fn is_executable(path: &PathBuf) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_file()
        && std::fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

#[derive(Debug, Deserialize)]
struct ClientList {
    clients: LuaList<ClientRecord>,
}

#[derive(Debug, Deserialize)]
struct ClientRecord {
    #[serde(default)]
    client_id: String,
    info: Option<ClientInfo>,
    principal: Option<ClientPrincipal>,
    #[serde(default)]
    connection_state: String,
}

#[derive(Debug, Deserialize)]
struct ClientInfo {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    label: String,
}

#[derive(Debug, Deserialize)]
struct ClientPrincipal {
    #[serde(default)]
    transport: String,
}

impl RexCli {
    pub fn resolve_mac_client(
        &self,
        server: Option<&str>,
        local_name: &str,
        remote: bool,
        timeout_secs: u64,
    ) -> Option<String> {
        let mut command = Command::new(&self.bin);
        command.arg("--timeout").arg(format!("{}s", timeout_secs));
        if let Some(server) = server {
            command.arg("-S").arg(server);
        }
        command.arg("client").arg("ls").arg("--json");
        let output = command.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let list: ClientList = serde_json::from_slice(&output.stdout).ok()?;
        let mac_apps = list
            .clients
            .0
            .into_iter()
            .filter(|client| {
                client
                    .info
                    .as_ref()
                    .map(|info| info.kind == "app" && info.platform == "macos")
                    .unwrap_or(false)
            })
            .collect::<Vec<_>>();
        let candidates = if remote {
            mac_apps
                .into_iter()
                .filter(|client| {
                    let Some(info) = &client.info else {
                        return false;
                    };
                    if !local_name.is_empty() && info.label == local_name {
                        return true;
                    }
                    client
                        .principal
                        .as_ref()
                        .map(|principal| {
                            !principal.transport.is_empty() && principal.transport != "unix"
                        })
                        .unwrap_or(false)
                })
                .collect::<Vec<_>>()
        } else {
            mac_apps
        };
        if !local_name.is_empty() {
            if let Some(client) = candidates.iter().find(|client| {
                client.connection_state == "connected"
                    && client
                        .info
                        .as_ref()
                        .map(|info| info.name == "Rex" && info.label == local_name)
                        .unwrap_or(false)
            }) {
                return Some(client.client_id.clone());
            }
        }
        if let Some(client) = candidates.iter().find(|client| {
            client.connection_state == "connected"
                && client
                    .info
                    .as_ref()
                    .map(|info| info.name == "Rex")
                    .unwrap_or(false)
        }) {
            return Some(client.client_id.clone());
        }
        if let Some(client) = candidates
            .iter()
            .find(|client| client.connection_state == "connected")
        {
            return Some(client.client_id.clone());
        }
        candidates.first().map(|client| client.client_id.clone())
    }

    pub fn select_session(
        &self,
        server: Option<&str>,
        client_id: &str,
        session_id: &str,
        window_id: &str,
        timeout_secs: u64,
    ) -> Result<(), String> {
        let mut command = Command::new(&self.bin);
        command.arg("--timeout").arg(format!("{}s", timeout_secs));
        if let Some(server) = server {
            command.arg("-S").arg(server);
        }
        command
            .arg("-C")
            .arg(client_id)
            .arg("do")
            .arg("session.select")
            .arg(format!("session_id={}", session_id))
            .arg(format!("window_id={}", window_id));
        let output = command.output().map_err(|error| error.to_string())?;
        if output.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if is_remote_control_disabled(&stderr) {
            return Err("Enable Remote Control in Rex Settings → General".into());
        }
        Err(if stderr.is_empty() {
            "Could not switch Rex tab".to_string()
        } else {
            stderr
        })
    }
}

pub fn is_remote_control_disabled(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("remote control") || lower.contains("not accepting actions")
}
