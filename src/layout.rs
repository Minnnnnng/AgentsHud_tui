use crate::app::{App, HostRuntime};
use crate::domain::{Agent, AgentState, HostStatus};
use unicode_width::UnicodeWidthChar;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub fn render(app: &App, width: usize, height: usize) -> (Vec<String>, usize) {
    let width = width.max(20);
    let height = height.max(6);
    let selected_agent = app.selected_agent();
    let mut body = Vec::new();
    let mut selected_line = None;
    let mut rendered_host = false;

    let hosts = app.hosts.iter().filter(|runtime| {
        app.host_tab < 0
            || app.host_tab as usize
                == app
                    .hosts
                    .iter()
                    .position(|candidate| candidate.host.id == runtime.host.id)
                    .unwrap_or(usize::MAX)
    });

    for runtime in hosts {
        let agents = filtered_agents(runtime.agents.as_slice(), &app.query);
        let show_header = app.hosts.len() > 1 || runtime.host.status != HostStatus::Online;
        if app.host_tab < 0
            && app.hosts.len() > 1
            && runtime.host.status == HostStatus::Online
            && agents.is_empty()
        {
            continue;
        }
        if rendered_host {
            body.push(format!(
                " {}",
                styled(&"╌".repeat(width.saturating_sub(2)), "\x1b[38;5;245m",)
            ));
            body.push(String::new());
        }
        rendered_host = true;
        if show_header {
            body.push(host_header(app, runtime));
        }
        if runtime.host.status == HostStatus::Offline {
            body.push(format!(" ! Rex couldn't reach {}", runtime.host.label));
            if let Some(error) = &runtime.host.error {
                body.push(format!("   {}", error));
            }
            continue;
        }
        if runtime.host.status == HostStatus::Connecting && !runtime.loaded {
            body.push(format!(" / Connecting to {}…", runtime.host.label));
            continue;
        }
        if agents.is_empty() {
            if app.query.is_empty() {
                body.push(" ● No coding agents running".into());
                body.push("   Launch pi, claude, or codex in any Rex pane.".into());
            } else {
                body.push(" / No matching agents".into());
                body.push("   Try another project, agent, or host.".into());
            }
            continue;
        }

        for session in group_sessions(&agents) {
            body.push(format!(" {}", styled(&session.label, "\x1b[38;5;245m")));
            for project in session.projects {
                body.push(format!(
                    " {} {}",
                    styled(project_icon(app), "\x1b[38;5;220m"),
                    project_line(&project)
                ));
                for agent in project.agents {
                    let start = body.len();
                    render_agent_card(app, agent, &selected_agent, width, &mut body);
                    if Some(agent.id.as_str())
                        == selected_agent.as_ref().map(|agent| agent.id.as_str())
                    {
                        selected_line = Some(start);
                    }
                }
            }
        }
    }

    let mut header = header_lines(app, width);
    let footer = footer_lines(app);
    let available = height.saturating_sub(header.len() + footer.len()).max(1);
    let start = match selected_line {
        Some(selected) if selected >= available => selected + 1 - available,
        _ => 0,
    };
    let visible_body = body
        .iter()
        .skip(start)
        .take(available)
        .map(|line| truncate_line(line, width))
        .collect::<Vec<_>>();
    header.extend(visible_body);
    for line in footer {
        header.push(truncate_line(&line, width));
    }
    while header.len() < height {
        header.push(String::new());
    }
    header.truncate(height);
    (header, selected_line.unwrap_or(0))
}

fn header_lines(app: &App, width: usize) -> Vec<String> {
    let blocked = app
        .hosts
        .iter()
        .flat_map(|runtime| runtime.agents.iter())
        .filter(|agent| matches!(agent.state, AgentState::Blocked | AgentState::Error))
        .count();
    let done = app
        .hosts
        .iter()
        .flat_map(|runtime| runtime.agents.iter())
        .filter(|agent| agent.state == AgentState::Done)
        .count();
    let working = app
        .hosts
        .iter()
        .flat_map(|runtime| runtime.agents.iter())
        .filter(|agent| agent.state == AgentState::Working)
        .count();
    let mut counters = Vec::new();
    if blocked > 0 {
        let icon = if app.icons { "\u{f0026}" } else { "●" };
        counters.push(styled(
            &format!("{} {}", icon, blocked),
            "\x1b[38;5;214m\x1b[1m",
        ));
    }
    if done > 0 {
        let icon = if app.icons { "\u{f05e0}" } else { "✓" };
        counters.push(styled(&format!("{} {}", icon, done), "\x1b[38;5;42m"));
    }
    if working > 0 {
        counters.push(styled(
            &format!("{} {}", SPINNER[app.spinner], working),
            "\x1b[38;5;39m\x1b[1m",
        ));
    }
    if counters.is_empty() {
        let total: usize = app.hosts.iter().map(|runtime| runtime.agents.len()).sum();
        let icon = if app.icons { "\u{f0954}" } else { "·" };
        counters.push(styled(
            &format!("{} {} idle", icon, total),
            "\x1b[38;5;245m",
        ));
    }
    let tabs = tabs_line(app);
    let left = format!(
        " {} {}",
        if app.icons { "\u{f06a9}" } else { "*" },
        styled("Agents", "\x1b[1m")
    );
    let right = counters.join("  ");
    let mut lines = vec![
        two_column(&left, &right, width.saturating_sub(1)),
        format!(" {}", tabs),
    ];
    if app.filter_mode {
        lines.extend(search_box_lines(app, width));
    }
    lines
}

fn search_box_lines(app: &App, width: usize) -> Vec<String> {
    let inner_width = width.saturating_sub(6).max(10);
    let border = "\x1b[38;5;39m\x1b[1m";
    let top = styled(&format!("╭{}╮", "─".repeat(inner_width + 2)), border);
    let query = if app.query.is_empty() {
        String::new()
    } else {
        app.query.clone()
    };
    let cursor = styled("▏", border);
    let magnify = if app.icons { "\u{f0349}" } else { "/" };
    let text = format!("{} {}", magnify, query);
    let text = styled(&text, border);
    let middle = format!(
        " {} {} {}",
        styled("│", border),
        pad_to_width(&format!("{}{}", text, cursor), inner_width),
        styled("│", border)
    );
    let bottom = styled(&format!("╰{}╯", "─".repeat(inner_width + 2)), border);
    vec![format!(" {}", top), middle, format!(" {}", bottom)]
}

fn tabs_line(app: &App) -> String {
    if app.hosts.is_empty() {
        return styled("All", "\x1b[48;5;231m\x1b[38;5;16m\x1b[1m");
    }
    let mut tabs = Vec::new();
    for (idx, label) in std::iter::once("All".to_string())
        .chain(app.hosts.iter().map(|runtime| {
            format!(
                "{} {}",
                host_icon(app, runtime.host.local, runtime.host.status),
                runtime.host.label
            )
        }))
        .enumerate()
    {
        let active = (idx == 0 && app.host_tab < 0) || idx as isize == app.host_tab + 1;
        if active {
            tabs.push(styled(
                &format!(" {} ", label),
                "\x1b[48;5;231m\x1b[38;5;16m\x1b[1m",
            ));
        } else {
            tabs.push(styled(&format!(" {} ", label), "\x1b[38;5;245m"));
        }
    }
    tabs.join(" ")
}

fn host_header(app: &App, runtime: &HostRuntime) -> String {
    let color = match runtime.host.status {
        HostStatus::Online => "\x1b[38;5;39m\x1b[1m",
        HostStatus::Connecting => "\x1b[38;5;245m\x1b[1m",
        HostStatus::Offline => "\x1b[38;5;203m\x1b[1m",
    };
    let icon = host_icon(app, runtime.host.local, runtime.host.status);
    styled(&format!(" {} {}", icon, runtime.host.label), color)
}

fn footer_lines(app: &App) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(notice) = &app.notice {
        lines.push(format!(
            "{} {}",
            if app.notice_warn { "!" } else { "›" },
            notice
        ));
    }
    let key = |text: &str| styled(text, "\x1b[38;5;231m");
    let gray = |text: &str| styled(text, "\x1b[38;5;245m");
    lines.push(format!(
        "{} {} · {} {} · {} {} · {} {} · {} {}",
        key("j/k"),
        gray("move"),
        key("enter"),
        gray("jump"),
        key("/"),
        gray("filter"),
        key("tab"),
        gray("host"),
        key("q"),
        gray("quit"),
    ));
    lines
}

struct ProjectGroup<'a> {
    project: String,
    branch: String,
    changes: usize,
    agents: Vec<&'a Agent>,
}

struct SessionGroup<'a> {
    id: String,
    label: String,
    projects: Vec<ProjectGroup<'a>>,
}

fn group_sessions<'a>(agents: &[&'a Agent]) -> Vec<SessionGroup<'a>> {
    let mut sessions = Vec::new();
    for agent in agents.iter().copied() {
        let session_pos = sessions
            .iter()
            .position(|session: &SessionGroup<'_>| session.id == agent.session_id);
        let session_pos = match session_pos {
            Some(pos) => pos,
            None => {
                sessions.push(SessionGroup {
                    id: agent.session_id.clone(),
                    label: agent.session_label.clone(),
                    projects: Vec::new(),
                });
                sessions.len() - 1
            }
        };
        let session = &mut sessions[session_pos];
        let project_pos = session
            .projects
            .iter()
            .position(|project| project.project == agent.project);
        let project_pos = match project_pos {
            Some(pos) => pos,
            None => {
                session.projects.push(ProjectGroup {
                    project: agent.project.clone(),
                    branch: agent.branch.clone(),
                    changes: agent.branch_changes,
                    agents: Vec::new(),
                });
                session.projects.len() - 1
            }
        };
        let project = &mut session.projects[project_pos];
        if project.branch.is_empty() {
            project.branch = agent.branch.clone();
        }
        project.changes = project.changes.max(agent.branch_changes);
        project.agents.push(agent);
    }
    sessions
}

fn project_line(project: &ProjectGroup<'_>) -> String {
    let name = styled(&project.project, "\x1b[1m");
    if project.branch.is_empty() {
        name
    } else {
        let branch = styled(&format!("\u{f062c} {}", project.branch), "\x1b[38;5;245m");
        let status = if project.changes > 0 {
            styled(&format!("±{}", project.changes), "\x1b[38;5;214m")
        } else {
            styled("clean", "\x1b[38;5;42m")
        };
        format!("{} · {} · {}", name, branch, status)
    }
}

fn render_agent_card(
    app: &App,
    agent: &Agent,
    selected: &Option<Agent>,
    width: usize,
    body: &mut Vec<String>,
) {
    let is_selected = Some(agent.id.as_str()) == selected.as_ref().map(|agent| agent.id.as_str());
    let inner_width = width.saturating_sub(6).max(10);
    let icon = agent_icon(app, &agent.agent);
    let mut name = format!("{} {}", icon, display_agent(&agent.agent));
    if agent.is_current {
        name = format!("{} {}", name, styled("· here", "\x1b[38;5;42m"));
    }
    let first_line = two_column(
        &styled(&name, "\x1b[1m"),
        &state_pill(app, agent),
        inner_width,
    );
    let second_line = styled(&agent.title, "\x1b[1m");
    let note = if (agent.state == AgentState::Blocked || agent.state == AgentState::Error)
        && !agent.msg.is_empty()
    {
        styled(&format!("! {}", agent.msg), "\x1b[38;5;214m")
    } else {
        String::new()
    };
    let border = if is_selected {
        "\x1b[1;38;5;39m"
    } else if agent.state == AgentState::Blocked {
        "\x1b[38;5;214m"
    } else if agent.state == AgentState::Error {
        "\x1b[38;5;203m"
    } else {
        "\x1b[38;5;240m"
    };
    let top = styled(&format!("╭{}╮", "─".repeat(inner_width + 2)), border);
    let bottom = styled(&format!("╰{}╯", "─".repeat(inner_width + 2)), border);
    let side = styled("│", border);
    body.push(format!(" {}", top));
    body.push(format!(
        " {} {} {}",
        side,
        pad_to_width(&first_line, inner_width),
        side
    ));
    body.push(format!(
        " {} {} {}",
        side,
        pad_to_width(&second_line, inner_width),
        side
    ));
    if !note.is_empty() {
        body.push(format!(
            " {} {} {}",
            side,
            pad_to_width(&note, inner_width),
            side
        ));
    }
    body.push(format!(" {}", bottom));
}

fn display_agent(agent: &str) -> String {
    if agent == "pi" {
        "Pi".to_string()
    } else {
        agent.to_string()
    }
}

fn filtered_agents<'a>(agents: &'a [Agent], query: &str) -> Vec<&'a Agent> {
    let query = query.trim().to_ascii_lowercase();
    agents
        .iter()
        .filter(|agent| query.is_empty() || agent.search_key.contains(query.as_str()))
        .collect()
}

fn host_icon(app: &App, local: bool, status: HostStatus) -> &'static str {
    if !app.icons {
        return match status {
            HostStatus::Offline => "x",
            HostStatus::Connecting => "/",
            HostStatus::Online => {
                if local {
                    "l"
                } else {
                    "s"
                }
            }
        };
    }
    match status {
        HostStatus::Offline => "\u{f048e}",
        HostStatus::Connecting => "\u{f04e6}",
        HostStatus::Online if local => "\u{f0322}",
        HostStatus::Online => "\u{f048b}",
    }
}

fn project_icon(app: &App) -> &'static str {
    if app.icons {
        "\u{f024b}"
    } else {
        "▸"
    }
}

fn agent_icon(app: &App, name: &str) -> &'static str {
    if !app.icons {
        return "*";
    }
    match name {
        "pi" => "\u{f03ff}",
        "claude" => "\u{f0ae2}",
        "codex" => "\u{f0169}",
        "agy" => "\u{f0674}",
        "gemini" => "\u{f1545}",
        "opencode" => "\u{f018d}",
        "amp" => "\u{f0db3}",
        "aider" => "\u{f03eb}",
        "crush" => "\u{f01a6}",
        _ => "\u{f06a9}",
    }
}

fn truncate_line(line: &str, width: usize) -> String {
    let mut visible = 0;
    let mut result = String::new();
    let mut in_escape = false;
    let mut has_ansi = false;
    for ch in line.chars() {
        if in_escape {
            result.push(ch);
            if ch == 'm' {
                in_escape = false;
            }
            continue;
        }
        if ch == '\x1b' {
            result.push(ch);
            in_escape = true;
            has_ansi = true;
            continue;
        }
        let char_width = ch.width().unwrap_or(0);
        if visible + char_width > width {
            break;
        }
        result.push(ch);
        visible += char_width;
    }
    if has_ansi && !result.ends_with("\x1b[0m") {
        result.push_str("\x1b[0m");
    }
    result
}

fn two_column(left: &str, right: &str, width: usize) -> String {
    let right_width = visible_width(right);
    let left_width = width.saturating_sub(right_width + 3);
    let left = truncate_line(left, left_width);
    let padding = width
        .saturating_sub(visible_width(&left))
        .saturating_sub(right_width);
    format!("{}{}{}", left, " ".repeat(padding), right)
}

fn visible_width(line: &str) -> usize {
    let mut visible = 0;
    let mut in_escape = false;
    for ch in line.chars() {
        if in_escape {
            if ch == 'm' {
                in_escape = false;
            }
            continue;
        }
        if ch == '\x1b' {
            in_escape = true;
            continue;
        }
        visible += ch.width().unwrap_or(0);
    }
    visible
}

fn pad_to_width(line: &str, width: usize) -> String {
    let current = visible_width(line);
    if current >= width {
        truncate_line(line, width)
    } else {
        format!("{}{}", line, " ".repeat(width - current))
    }
}

fn styled(text: &str, color: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    format!("{}{}\x1b[0m", color, text)
}

fn state_pill(app: &App, agent: &Agent) -> String {
    let icon = if agent.state == AgentState::Working {
        SPINNER[app.spinner]
    } else {
        state_icon(app, agent)
    };
    let text = match agent.state {
        AgentState::Blocked => "Blocked".to_string(),
        AgentState::Error => "Error".to_string(),
        AgentState::Done => "Done".to_string(),
        AgentState::Working => match agent.progress {
            Some(progress) => format!("{}%", progress),
            None => "Working".to_string(),
        },
        AgentState::Idle => "Idle".to_string(),
        AgentState::Unknown => "Unknown".to_string(),
    };
    let label = if icon.is_empty() {
        text
    } else {
        format!("{} {}", icon, text)
    };
    match agent.state {
        AgentState::Blocked => styled(&label, "\x1b[48;5;214m\x1b[38;5;16m\x1b[1m"),
        AgentState::Error => styled(&label, "\x1b[38;5;203m\x1b[1m"),
        AgentState::Done => styled(&label, "\x1b[38;5;42m"),
        AgentState::Working => styled(&label, "\x1b[38;5;39m\x1b[1m"),
        AgentState::Idle => styled(&label, "\x1b[38;5;245m"),
        AgentState::Unknown => styled(&label, "\x1b[38;5;240m"),
    }
}

fn state_icon(app: &App, agent: &Agent) -> &'static str {
    if !app.icons {
        return "";
    }
    match agent.state {
        AgentState::Blocked => "\u{f033e}",
        AgentState::Error => "\u{f0159}",
        AgentState::Done => "\u{f05e0}",
        AgentState::Working => "\u{f0954}",
        AgentState::Idle => "\u{f0954}",
        AgentState::Unknown => "\u{f02d7}",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, HostRuntime};
    use crate::domain::{Agent, AgentState, Host, SortKeys};

    pub(crate) fn test_agent(title: &str) -> Agent {
        Agent {
            id: "local|s1|b1".into(),
            host_id: "local".into(),
            host_label: "laptop".into(),
            local: true,
            session_id: "s1".into(),
            session_label: "session".into(),
            window_id: "w1".into(),
            window_label: String::new(),
            block_id: "b1".into(),
            block_label: String::new(),
            project: "project".into(),
            context: String::new(),
            branch: String::new(),
            branch_changes: 0,
            agent: "codex".into(),
            title: title.into(),
            state: AgentState::Idle,
            kind: String::new(),
            progress: None,
            msg: String::new(),
            updated_at: String::new(),
            is_current: false,
            search_key: "project codex idle laptop".into(),
            sort: SortKeys {
                state_priority: 5,
                local: true,
                session_idx: 0,
                window_idx: 0,
                block_idx: 0,
            },
        }
    }

    #[test]
    fn agents_header_aligns_with_host_header() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent("card")];
        let remote = HostRuntime::new(Host::remote("remote"));
        let app = App::new(vec![runtime, remote], true);
        let (lines, _) = render(&app, 100, 30);

        let left_edge = |line: &str| {
            let mut plain = String::new();
            let mut in_escape = false;
            for ch in line.chars() {
                if in_escape {
                    if ch == 'm' {
                        in_escape = false;
                    }
                    continue;
                }
                if ch == '\x1b' {
                    in_escape = true;
                    continue;
                }
                plain.push(ch);
            }
            plain
                .chars()
                .position(|ch| !ch.is_whitespace())
                .expect("line should not be blank")
        };

        let agents = lines.first().expect("Agents header");
        let host = lines
            .iter()
            .find(|line| line.contains("\u{f0322}") && !line.contains("All"))
            .expect("host header");
        assert_eq!(left_edge(agents), 1);
        assert_eq!(left_edge(host), 1);
    }

    #[test]
    fn header_first_line_keeps_the_agents_title() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent("card")];
        let app = App::new(vec![runtime], true);
        let (lines, _) = render(&app, 100, 30);
        assert!(
            lines[0].contains("Agents"),
            "first header line must keep the Agents title: {:?}",
            lines[0]
        );
    }

    #[test]
    fn host_session_project_and_cards_share_left_edge() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent("card")];
        let remote = HostRuntime::new(Host::remote("remote"));
        let app = App::new(vec![runtime, remote], true);
        let (lines, _) = render(&app, 100, 30);

        for needle in ["\u{f0322}", "session", "project", "╭"] {
            let line = lines
                .iter()
                .find(|line| line.contains(needle) && !line.contains("All"))
                .unwrap_or_else(|| panic!("missing line containing {}", needle));
            let plain = {
                let mut out = String::new();
                let mut in_escape = false;
                for ch in line.chars() {
                    if in_escape {
                        if ch == 'm' {
                            in_escape = false;
                        }
                        continue;
                    }
                    if ch == '\x1b' {
                        in_escape = true;
                        continue;
                    }
                    out.push(ch);
                }
                out
            };
            let left = plain
                .chars()
                .position(|ch| !ch.is_whitespace())
                .expect("line should not be blank");
            assert_eq!(left, 1, "line should start at column 1: {:?}", line);
        }
    }
}

#[cfg(test)]
mod border_tests {
    use super::*;
    use crate::app::HostRuntime;
    use crate::domain::Host;

    fn strip_ansi(line: &str) -> String {
        let mut out = String::new();
        let mut in_escape = false;
        for ch in line.chars() {
            if in_escape {
                if ch == 'm' {
                    in_escape = false;
                }
                continue;
            }
            if ch == '\x1b' {
                in_escape = true;
                continue;
            }
            out.push(ch);
        }
        out
    }

    #[test]
    fn card_lines_keep_their_right_border_inside_the_terminal() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![super::tests::test_agent("card")];
        let app = App::new(vec![runtime], false);
        let (lines, _) = render(&app, 80, 24);

        let card_lines = lines
            .iter()
            .filter(|line| {
                let plain = strip_ansi(line);
                plain.contains('╭') || plain.contains('│') || plain.contains('╰')
            })
            .collect::<Vec<_>>();
        assert!(!card_lines.is_empty());
        for line in card_lines {
            assert!(
                visible_width(line) < 80,
                "card should leave a right margin: {:?}",
                line
            );
            let plain = strip_ansi(line);
            assert!(
                plain.ends_with('│') || plain.ends_with('╮') || plain.ends_with('╯'),
                "card right border is missing: {:?}",
                line
            );
        }
    }
}

#[cfg(test)]
mod working_tests {
    use super::*;
    use crate::app::{App, HostRuntime};
    use crate::domain::Host;

    #[test]
    fn working_card_uses_the_current_spinner_frame() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        let mut agent = super::tests::test_agent("card");
        agent.state = AgentState::Working;
        runtime.agents = vec![agent];
        let mut app = App::new(vec![runtime], true);
        app.spinner = 3;
        let agent = &app.hosts[0].agents[0];
        let pill = state_pill(&app, agent);
        assert!(
            pill.contains(SPINNER[3]),
            "working card should use the current spinner frame: {:?}",
            pill
        );
    }
}

#[cfg(test)]
mod color_tests {
    use super::*;
    use crate::app::{App, HostRuntime};
    use crate::domain::Host;

    #[test]
    fn folder_icon_is_yellow_and_card_border_matches_go_dark_style() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        let first = super::tests::test_agent("card");
        let mut second = super::tests::test_agent("selected");
        second.id = "local|s1|b2".into();
        second.block_id = "b2".into();
        runtime.agents = vec![first, second];
        let mut app = App::new(vec![runtime], true);
        app.selected = 1;
        let (lines, _) = render(&app, 100, 30);

        let project = lines
            .iter()
            .find(|line| line.contains("project"))
            .expect("project line");
        assert!(
            project.contains("\x1b[38;5;220m"),
            "folder icon should be yellow: {:?}",
            project
        );

        let border = lines
            .iter()
            .find(|line| line.contains('╭'))
            .expect("card border");
        assert!(
            border.contains("\x1b[38;5;240m"),
            "neutral card border should match Go's dark style: {:?}",
            border
        );
    }
}

#[cfg(test)]
mod margin_tests {
    use super::*;
    use crate::app::{App, HostRuntime};
    use crate::domain::Host;

    #[test]
    fn aligned_elements_share_equal_left_and_right_margins() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![super::tests::test_agent("card")];
        let remote = HostRuntime::new(Host::remote("remote"));
        let app = App::new(vec![runtime, remote], true);
        let (lines, _) = render(&app, 100, 30);

        let header = lines.first().expect("Agents header");
        let separator = lines
            .iter()
            .find(|line| line.contains("╌╌╌"))
            .expect("host separator");
        let card = lines
            .iter()
            .find(|line| line.contains('╭'))
            .expect("card border");

        for line in [header, separator, card] {
            assert_eq!(
                visible_width(line),
                99,
                "aligned line should use one-column margins on both sides: {:?}",
                line
            );
        }
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;
    use crate::app::{App, HostRuntime};
    use crate::domain::Host;

    #[test]
    fn filter_mode_renders_a_search_box_under_the_tabs() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![super::tests::test_agent("card")];
        let mut app = App::new(vec![runtime], true);
        app.filter_mode = true;
        app.query = "rex".into();
        let (lines, _) = render(&app, 100, 30);

        assert!(lines[2].contains('╭'), "search box top border missing");
        assert!(lines[3].contains('│'), "search box side border missing");
        assert!(lines[3].contains("rex"), "search query missing");
        assert!(lines[4].contains('╰'), "search box bottom border missing");
        for line in &lines[2..=4] {
            assert_eq!(
                visible_width(line),
                99,
                "search box should share the same right alignment as other elements: {:?}",
                line
            );
        }
    }

    #[test]
    fn project_line_and_footer_use_middle_dot_separators() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        let mut agent = super::tests::test_agent("card");
        agent.branch = "main".into();
        runtime.agents = vec![agent];
        let app = App::new(vec![runtime], true);
        let (lines, _) = render(&app, 100, 30);

        let project = lines
            .iter()
            .find(|line| line.contains("project"))
            .expect("project line");
        assert!(project.contains(" · "), "project/branch separator missing");

        let footer = lines
            .iter()
            .find(|line| line.contains("j/k") && line.contains("move"))
            .expect("footer shortcuts");
        let plain = {
            let mut out = String::new();
            let mut in_escape = false;
            for ch in footer.chars() {
                if in_escape {
                    if ch == 'm' {
                        in_escape = false;
                    }
                    continue;
                }
                if ch == '\x1b' {
                    in_escape = true;
                    continue;
                }
                out.push(ch);
            }
            out
        };
        assert!(plain.contains(" · "), "footer separator missing");
        assert!(!plain.contains("r refresh"), "r refresh should be removed");
    }
}

#[cfg(test)]
mod duplicate_input_tests {
    use super::*;
    use crate::app::{App, HostRuntime};
    use crate::domain::Host;

    #[test]
    fn filter_mode_has_only_one_input_box() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![super::tests::test_agent("card")];
        let mut app = App::new(vec![runtime], true);
        app.filter_mode = true;
        app.query = "rex".into();
        let (lines, _) = render(&app, 100, 30);

        let input_boxes = lines.iter().filter(|line| line.contains('▏')).count();
        assert_eq!(
            input_boxes, 1,
            "filter mode should render exactly one search input: {:?}",
            lines
        );
    }
}

#[cfg(test)]
mod card_layout_tests {
    use super::*;
    use crate::app::{App, HostRuntime};
    use crate::domain::Host;

    fn plain(line: &str) -> String {
        let mut out = String::new();
        let mut in_escape = false;
        for ch in line.chars() {
            if in_escape {
                if ch == 'm' {
                    in_escape = false;
                }
                continue;
            }
            if ch == '\x1b' {
                in_escape = true;
                continue;
            }
            out.push(ch);
        }
        out
    }

    #[test]
    fn card_first_line_shows_agent_and_status_and_second_line_shows_title() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        let mut agent = super::tests::test_agent("custom title");
        agent.agent = "codex".into();
        agent.is_current = true;
        runtime.agents = vec![agent];
        let app = App::new(vec![runtime], true);
        let (lines, _) = render(&app, 100, 30);

        let top = lines
            .iter()
            .position(|line| plain(line).contains('╭'))
            .expect("card top border");
        let first = plain(&lines[top + 1]);
        let second = plain(&lines[top + 2]);

        assert!(
            first.contains("codex"),
            "first line missing agent name: {:?}",
            first
        );
        assert!(
            first.contains("here"),
            "first line missing here marker: {:?}",
            first
        );
        assert!(
            first.contains("Idle"),
            "first line missing status: {:?}",
            first
        );
        assert!(
            second.contains("custom title"),
            "second line missing title: {:?}",
            second
        );
    }
}
