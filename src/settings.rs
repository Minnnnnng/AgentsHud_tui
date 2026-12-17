use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

#[derive(Debug, serde::Deserialize)]
struct SettingsFile {
    #[serde(default)]
    agents: BTreeMap<String, String>,
}

pub fn default_agent_whitelist() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("pi", "pi"),
        ("agy", "agy"),
        ("antigravity", "agy"),
        ("antigravity-cli", "agy"),
        ("claude", "claude"),
        ("codex", "codex"),
        ("opencode", "opencode"),
        ("amp", "amp"),
        ("aider", "aider"),
        ("gemini", "gemini"),
        ("crush", "crush"),
    ])
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

pub fn default_settings_path() -> Result<PathBuf, String> {
    if let Some(dir) = env::var_os("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            return Ok(Path::new(&dir).join("agentsHud").join("settings.toml"));
        }
    }
    let home =
        env::var_os("HOME").ok_or_else(|| "locate agent settings: HOME is not set".to_string())?;
    Ok(Path::new(&home)
        .join(".config")
        .join("agentsHud")
        .join("settings.toml"))
}

pub fn load_agent_whitelist(path: Option<&Path>) -> Result<BTreeMap<String, String>, String> {
    let path = match path {
        Some(path) => path.to_path_buf(),
        None => default_settings_path()?,
    };
    let raw = match fs::read(&path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return create_default_settings(&path);
        }
        Err(err) => return Err(format!("read agent settings {}: {}", path.display(), err)),
    };
    let raw = String::from_utf8(raw)
        .map_err(|err| format!("agent settings {}: {}", path.display(), err))?;
    let settings: SettingsFile = toml::from_str(&raw)
        .map_err(|err| format!("decode agent settings {}: {}", path.display(), err))?;
    let mut whitelist = default_agent_whitelist();
    for (raw_name, canonical) in settings.agents {
        let name = normalize_proc_token(&raw_name);
        let agent = canonical.trim().to_ascii_lowercase();
        if name.is_empty() || agent.is_empty() {
            return Err(format!(
                "agent settings {}: empty name or agent for {:?}",
                path.display(),
                raw_name
            ));
        }
        whitelist.insert(name, agent);
    }
    Ok(whitelist)
}

fn create_default_settings(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let whitelist = default_agent_whitelist();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "create agent settings directory {}: {}",
                parent.display(),
                err
            )
        })?;
    }
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => return Ok(whitelist),
        Err(err) => return Err(format!("create agent settings {}: {}", path.display(), err)),
    };
    write_default_settings(&mut file, &whitelist)
        .map_err(|err| format!("write agent settings {}: {}", path.display(), err))?;
    Ok(whitelist)
}

fn write_default_settings(
    file: &mut fs::File,
    whitelist: &BTreeMap<String, String>,
) -> std::io::Result<()> {
    file.write_all(
        b"# Rex Agents TUI whitelist settings.\n# key: process name or program_status app name\n# value: canonical agent name displayed by the TUI\n# Add a custom agent by adding a mapping, for example:\n# my-agent = \"myagent\"\n\n[agents]\n",
    )?;
    for (name, agent) in whitelist {
        writeln!(file, "{:?} = {:?}", name, agent)?;
    }
    Ok(())
}

pub fn normalize_proc_token(raw: &str) -> String {
    let mut base = basename(raw);
    while let Some(stripped) = base.strip_prefix('-') {
        base = stripped.to_string();
    }
    base.to_ascii_lowercase()
}

pub fn basename(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let mut trimmed = path;
    while trimmed.len() > 1 && trimmed.ends_with('/') {
        trimmed = &trimmed[..trimmed.len() - 1];
    }
    if trimmed == "/" {
        return "/".into();
    }
    match trimmed.rfind('/') {
        Some(idx) => trimmed[idx + 1..].to_string(),
        None => trimmed.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct TempPath(PathBuf);

    impl TempPath {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("{}-{}", name, std::process::id()));
            let _ = fs::remove_file(&path);
            Self(path)
        }
    }

    impl Drop for TempPath {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn creates_missing_settings_and_preserves_existing() {
        let temp = TempPath::new("settings-create");
        let whitelist = load_agent_whitelist(Some(&temp.0)).unwrap();
        assert_eq!(whitelist["codex"], "codex");
        assert!(fs::read_to_string(&temp.0).unwrap().contains("[agents]"));

        fs::write(&temp.0, "[agents]\ncodex = \"custom-codex\"\n").unwrap();
        let whitelist = load_agent_whitelist(Some(&temp.0)).unwrap();
        assert_eq!(whitelist["codex"], "custom-codex");
        assert_eq!(whitelist["claude"], "claude");
        assert_eq!(
            fs::read_to_string(&temp.0).unwrap(),
            "[agents]\ncodex = \"custom-codex\"\n"
        );
    }

    #[test]
    fn normalizes_process_tokens() {
        assert_eq!(normalize_proc_token("/usr/bin/-Claude"), "claude");
        assert_eq!(normalize_proc_token(""), "");
    }
}
