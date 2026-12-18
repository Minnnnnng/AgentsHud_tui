use serde::Deserialize;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub const FALLBACK_AGENT_ICON: &str = "\u{f06a9}";

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum AgentSettingValue {
    Name(String),
    Named {
        name: String,
        #[serde(default)]
        icon: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
struct SettingsFile {
    #[serde(default)]
    agents: BTreeMap<String, AgentSettingValue>,
    #[serde(default)]
    ui: UiSettingsFile,
}

#[derive(Debug, Default, Deserialize)]
struct UiSettingsFile {
    #[serde(default)]
    default_view: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DefaultView {
    List,
    Board,
}

impl DefaultView {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "list" => Ok(Self::List),
            "board" => Ok(Self::Board),
            _ => Err(format!(
                "invalid default view {:?}; expected \"list\" or \"board\"",
                value
            )),
        }
    }
}

pub type AgentIcons = BTreeMap<String, Option<String>>;

#[derive(Debug)]
pub struct Settings {
    pub agents: BTreeMap<String, String>,
    pub agent_icons: AgentIcons,
    pub default_view: DefaultView,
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
    .map(|(key, value)| (key.to_string(), value.to_string()))
    .collect()
}

pub fn default_agent_icons() -> AgentIcons {
    [
        ("pi", "\u{f03ff}"),
        ("agy", "\u{f0674}"),
        ("claude", "\u{f0ae2}"),
        ("codex", "\u{f0169}"),
        ("opencode", "\u{f018d}"),
        ("amp", "\u{f0db3}"),
        ("aider", "\u{f03eb}"),
        ("gemini", "\u{f1545}"),
        ("crush", "\u{f01a6}"),
    ]
    .into_iter()
    .map(|(key, value): (&str, &str)| (key.to_string(), Some(value.to_string())))
    .collect()
}

pub fn default_settings() -> Settings {
    Settings {
        agents: default_agent_whitelist(),
        agent_icons: default_agent_icons(),
        default_view: DefaultView::List,
    }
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

pub fn load_settings(path: Option<&Path>) -> Result<Settings, String> {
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

    let mut agents = default_agent_whitelist();
    let mut agent_icons = BTreeMap::new();
    for (raw_name, setting) in settings.agents {
        let name = normalize_proc_token(&raw_name);
        let (raw_agent, icon) = match setting {
            AgentSettingValue::Name(agent) => (agent, None),
            AgentSettingValue::Named { name, icon } => (name, icon),
        };
        let agent = raw_agent.trim().to_ascii_lowercase();
        if name.is_empty() || agent.is_empty() {
            return Err(format!(
                "agent settings {}: empty name or agent for {:?}",
                path.display(),
                raw_name
            ));
        }

        if let Some(raw_icon) = icon {
            let icon = raw_icon.trim().to_string();
            if let Some(existing) = agent_icons.get(&agent) {
                if *existing != Some(icon.clone()) {
                    return Err(format!(
                        "agent settings {}: conflicting icons for agent {:?}",
                        path.display(),
                        agent
                    ));
                }
            }
            agent_icons.insert(agent.clone(), Some(icon));
        }

        agents.insert(name, agent);
    }

    let default_view = DefaultView::parse(&settings.ui.default_view)
        .map_err(|err| format!("agent settings {}: {}", path.display(), err))?;

    Ok(Settings {
        agents,
        agent_icons,
        default_view,
    })
}

pub fn load_agent_whitelist(path: Option<&Path>) -> Result<BTreeMap<String, String>, String> {
    Ok(load_settings(path)?.agents)
}

fn create_default_settings(path: &Path) -> Result<Settings, String> {
    let defaults = default_settings();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "create agent settings directory {}: {}",
                parent.display(),
                err
            )
        })?;
    }
    let mut file = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            return load_settings(Some(path));
        }
        Err(err) => return Err(format!("create agent settings {}: {}", path.display(), err)),
    };
    write_default_settings(&mut file, &defaults)
        .map_err(|err| format!("write agent settings {}: {}", path.display(), err))?;
    Ok(defaults)
}

fn write_default_settings(file: &mut fs::File, settings: &Settings) -> std::io::Result<()> {
    file.write_all(
        b"# Rex Agents TUI settings.\n\n[agents]\n# key: process name or program_status app name\n# value: canonical agent name and optional Nerd Font icon\n",
    )?;
    for (name, agent) in &settings.agents {
        let icon = settings
            .agent_icons
            .get(agent)
            .and_then(Option::as_deref)
            .unwrap_or(FALLBACK_AGENT_ICON);
        writeln!(
            file,
            "{} = {{ name = {:?}, icon = \"{}\" }}",
            name, agent, icon
        )?;
    }

    file.write_all(b"\n[ui]\n# supported values: list, board\n")?;
    match settings.default_view {
        DefaultView::List => writeln!(file, "default_view = \"list\""),
        DefaultView::Board => writeln!(file, "default_view = \"board\""),
    }
}

pub fn normalize_proc_token(raw: &str) -> String {
    proc_token(raw).to_ascii_lowercase()
}

/// Process-shaped token without allocating: basename without leading `-` dashes.
pub fn proc_token(raw: &str) -> &str {
    let mut base = basename_str(raw);
    while let Some(stripped) = base.strip_prefix('-') {
        base = stripped;
    }
    base
}

pub fn basename(path: &str) -> String {
    basename_str(path).to_string()
}

pub fn basename_str(path: &str) -> &str {
    if path.is_empty() {
        return "";
    }
    let mut trimmed = path;
    while trimmed.len() > 1 && trimmed.ends_with('/') {
        trimmed = &trimmed[..trimmed.len() - 1];
    }
    if trimmed == "/" {
        return "/";
    }
    match trimmed.rfind('/') {
        Some(idx) => &trimmed[idx + 1..],
        None => trimmed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct TempPath(PathBuf);

    impl TempPath {
        fn unique(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "{}-{}-{}",
                name,
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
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
    fn creates_missing_settings_with_inline_defaults() {
        let temp = TempPath::unique("settings-create");
        let settings = load_settings(Some(&temp.0)).unwrap();

        assert_eq!(settings.agents["codex"], "codex");
        assert_eq!(settings.agent_icons["codex"], Some("\u{f0169}".to_string()));
        assert_eq!(settings.default_view, DefaultView::List);

        let raw = fs::read_to_string(&temp.0).unwrap();
        assert!(raw.contains("[agents]"));
        assert!(raw.contains("codex = { name = \"codex\", icon = \""));
        assert!(raw.contains("[ui]"));
        assert!(raw.contains("default_view = \"list\""));

        let reloaded = load_settings(Some(&temp.0)).unwrap();
        assert_eq!(reloaded.agents, settings.agents);
        assert_eq!(reloaded.agent_icons, settings.agent_icons);
        assert_eq!(reloaded.default_view, settings.default_view);
    }

    #[test]
    fn inline_settings_override_defaults_and_preserve_old_syntax() {
        let temp = TempPath::unique("settings-existing");
        fs::write(
            &temp.0,
            "[agents]\ncodex = { name = \"custom-codex\", icon = \"X\" }\nclaude = \"claude\"\npi = { name = \"pi\" }\n\n[ui]\ndefault_view = \"board\"\n",
        )
        .unwrap();

        let settings = load_settings(Some(&temp.0)).unwrap();

        assert_eq!(settings.agents["codex"], "custom-codex");
        assert_eq!(settings.agent_icons["custom-codex"], Some("X".to_string()));
        assert!(!settings.agent_icons.contains_key("claude"));
        assert_eq!(settings.agents["claude"], "claude");
        assert!(!settings.agent_icons.contains_key("pi"));
        assert_eq!(settings.agents["pi"], "pi");
        assert_eq!(settings.default_view, DefaultView::Board);
    }

    #[test]
    fn empty_icon_hides_icon_and_invalid_view_fails() {
        let icon = TempPath::unique("settings-empty-icon");
        fs::write(
            &icon.0,
            "[agents]\ncodex = { name = \"codex\", icon = \"\" }\n",
        )
        .unwrap();
        let settings = load_settings(Some(&icon.0)).unwrap();
        assert_eq!(settings.agent_icons["codex"], Some(String::new()));

        let view = TempPath::unique("settings-invalid-view");
        fs::write(&view.0, "[ui]\ndefault_view = \"cards\"\n").unwrap();
        assert!(load_settings(Some(&view.0)).is_err());
    }

    #[test]
    fn conflicting_icons_for_one_agent_fail() {
        let temp = TempPath::unique("settings-conflicting-icons");
        fs::write(
            &temp.0,
            "[agents]\ncodex = { name = \"codex\", icon = \"X\" }\nother-codex = { name = \"codex\", icon = \"Y\" }\n",
        )
        .unwrap();

        assert!(load_settings(Some(&temp.0)).is_err());
    }

    #[test]
    fn normalizes_process_tokens() {
        assert_eq!(normalize_proc_token("/usr/bin/-Claude"), "claude");
        assert_eq!(normalize_proc_token(""), "");
    }
}
