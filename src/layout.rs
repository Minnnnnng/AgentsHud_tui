use crate::app::{App, BoardLane, HostRuntime, ViewMode};
use crate::domain::{Agent, AgentState, HostStatus};
use crate::settings::FALLBACK_AGENT_ICON;
use unicode_width::UnicodeWidthChar;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const CARD_BORDER_COLOR: &str = "\x1b[38;5;240m";

const BOARD_MIN_CARD_WIDTH: usize = 30;
const BOARD_COLLAPSED_WIDTH: usize = 6;
const BOARD_COLUMN_GAP: usize = 2;
const BOARD_LANE_COUNT: usize = 4;

struct BoardProject<'a> {
    project: &'a str,
    branch: &'a str,
    changes: usize,
    remote: bool,
    agents: Vec<&'a Agent>,
}

struct BoardLaneData<'a> {
    lane: BoardLane,
    projects: Vec<BoardProject<'a>>,
}

#[derive(Clone, Copy)]
struct SelectionSpan {
    start: usize,
    end: usize,
    context_start: usize,
}

struct BoardColumnRender {
    width: usize,
    header_lines: [String; 2],
    body_lines: Vec<String>,
    card_spans: Vec<(usize, usize)>,
    selected_span: Option<SelectionSpan>,
    count: usize,
    expanded: bool,
    active: bool,
    lane: BoardLane,
}

fn adjust_scroll(
    prev_scroll: usize,
    span: Option<SelectionSpan>,
    total: usize,
    window: usize,
) -> usize {
    if window == 0 || total <= window {
        return 0;
    }
    let max_scroll = total.saturating_sub(window);
    let mut scroll = prev_scroll.min(max_scroll);
    if let Some(sp) = span {
        let target_start = if sp.end.saturating_sub(sp.context_start) <= window {
            sp.context_start
        } else {
            sp.start
        };
        if target_start < scroll {
            scroll = target_start;
        }
        if sp.end > scroll + window {
            scroll = sp.end.saturating_sub(window);
        }
        scroll = scroll.min(max_scroll);
    }
    scroll
}

fn format_overflow_indicator(up: bool, count: usize, width: usize, compact: bool) -> String {
    let arrow = if up { "↑" } else { "↓" };
    let text = if count == 0 {
        if compact || width < 14 {
            format!(" {}", arrow)
        } else {
            format!(" {} more", arrow)
        }
    } else if compact || width < 14 {
        format!(" {} {}", arrow, count)
    } else {
        format!(" {} {} more", arrow, count)
    };
    truncate_line(&styled(&text, "\x1b[38;5;245m"), width)
}

fn slice_viewport(
    body_lines: Vec<String>,
    card_spans: &[(usize, usize)],
    prev_scroll: usize,
    span: Option<SelectionSpan>,
    available: usize,
    width: usize,
    compact_indicator: bool,
) -> (Vec<String>, usize, bool) {
    let total = body_lines.len();
    if available == 0 {
        return (Vec::new(), 0, total > 0);
    }
    if total <= available {
        let visible = body_lines
            .into_iter()
            .map(|line| truncate_line_owned(line, width))
            .collect();
        return (visible, 0, false);
    }
    if available <= 3 {
        let scroll = adjust_scroll(prev_scroll, span, total, available);
        let visible = body_lines
            .into_iter()
            .skip(scroll)
            .take(available)
            .map(|line| truncate_line_owned(line, width))
            .collect();
        return (visible, scroll, true);
    }

    let mut scroll = adjust_scroll(prev_scroll, span, total, available.saturating_sub(1));
    let mut top_ind = usize::from(scroll > 0);
    let mut window = available.saturating_sub(top_ind);
    let mut bottom_ind = usize::from(scroll + window < total);
    window = available.saturating_sub(top_ind + bottom_ind);

    scroll = adjust_scroll(scroll, span, total, window);
    top_ind = usize::from(scroll > 0);
    let rem = available.saturating_sub(top_ind);
    bottom_ind = usize::from(scroll + rem < total);
    window = available.saturating_sub(top_ind + bottom_ind);
    scroll = adjust_scroll(scroll, span, total, window);

    let mut out = Vec::with_capacity(available);
    if top_ind > 0 {
        let above_cards = card_spans
            .iter()
            .filter(|&&(start, _)| start < scroll)
            .count();
        out.push(format_overflow_indicator(
            true,
            above_cards,
            width,
            compact_indicator,
        ));
    }
    out.extend(
        body_lines
            .into_iter()
            .skip(scroll)
            .take(window)
            .map(|line| truncate_line_owned(line, width)),
    );
    if bottom_ind > 0 {
        let below_cards = card_spans
            .iter()
            .filter(|&&(_, end)| end > scroll + window)
            .count();
        out.push(format_overflow_indicator(
            false,
            below_cards,
            width,
            compact_indicator,
        ));
    }
    (out, scroll, true)
}

fn board_lanes<'a>(agents: &[&'a Agent]) -> Vec<BoardLaneData<'a>> {
    let mut lanes = Vec::new();
    for lane in [
        BoardLane::Working,
        BoardLane::Other,
        BoardLane::Done,
        BoardLane::Idle,
    ] {
        let mut projects: Vec<BoardProject<'_>> = Vec::new();
        for agent in agents
            .iter()
            .copied()
            .filter(|agent| lane.contains(agent.state))
        {
            let project = if agent.project.is_empty() {
                "unknown"
            } else {
                agent.project.as_str()
            };
            let changes = agent.branch_changes;
            if let Some(group) = projects.iter_mut().find(|group| group.project == project) {
                group.changes = group.changes.max(changes);
                group.remote = group.remote || !agent.local;
                if group.branch.is_empty() {
                    group.branch = agent.branch.as_str();
                }
                group.agents.push(agent);
            } else {
                projects.push(BoardProject {
                    project,
                    branch: agent.branch.as_str(),
                    changes,
                    remote: !agent.local,
                    agents: vec![agent],
                });
            }
        }
        lanes.push(BoardLaneData { lane, projects });
    }
    lanes
}

fn board_lane_icon(app: &App, lane: BoardLane) -> &'static str {
    if !app.icons {
        return match lane {
            BoardLane::Working => "w",
            BoardLane::Other => "!",
            BoardLane::Done => "v",
            BoardLane::Idle => "-",
        };
    }

    match lane {
        BoardLane::Working => "\u{f0954}",
        BoardLane::Other => "\u{f0159}",
        BoardLane::Done => "\u{f05e0}",
        BoardLane::Idle => "\u{f0954}",
    }
}

fn board_lane_label(lane: BoardLane) -> &'static str {
    match lane {
        BoardLane::Working => "Working",
        BoardLane::Other => "Other",
        BoardLane::Done => "Done",
        BoardLane::Idle => "Idle",
    }
}

fn board_lane_color(lane: BoardLane) -> &'static str {
    match lane {
        BoardLane::Working => "\x1b[38;5;39m\x1b[1m",
        BoardLane::Other => "\x1b[38;5;203m\x1b[1m",
        BoardLane::Done => "\x1b[38;5;42m",
        BoardLane::Idle => "\x1b[38;5;245m",
    }
}

fn board_lane_header(
    app: &App,
    lane: BoardLane,
    count: usize,
    expanded: bool,
    width: usize,
    badge: Option<&str>,
) -> String {
    let icon = board_lane_icon(app, lane);
    let text = if expanded {
        format!("{} {} ({})", icon, board_lane_label(lane), count)
    } else {
        format!("{} ({})", icon, count)
    };
    let left = format!(" {}", styled(&text, board_lane_color(lane)));
    match (expanded, badge) {
        (true, Some(badge)) => two_column(
            &left,
            &styled(badge, "\x1b[38;5;245m"),
            width.saturating_sub(1),
        ),
        _ => left,
    }
}

fn board_lane_separator(lane: BoardLane, active: bool, expanded: bool, width: usize) -> String {
    let separator_width = if expanded {
        width.saturating_sub(2).max(1)
    } else {
        width.max(1)
    };
    let separator = if active { "=" } else { "-" }.repeat(separator_width);
    let color = if active {
        board_lane_color(lane)
    } else {
        "\x1b[38;5;245m"
    };
    format!(" {}", styled(&separator, color))
}

fn board_project_icon(app: &App, remote: bool) -> &'static str {
    if remote {
        host_icon(app, false, HostStatus::Online)
    } else if app.icons {
        "\u{f07c}"
    } else {
        ">"
    }
}

fn board_project_icon_color(remote: bool) -> &'static str {
    if remote {
        "\x1b[38;5;39m\x1b[1m"
    } else {
        "\x1b[38;5;220m"
    }
}

fn board_project_header(app: &App, project: &str, remote: bool, width: usize) -> String {
    let icon = board_project_icon(app, remote);
    let text = format!(
        " {} {}",
        styled(icon, board_project_icon_color(remote)),
        styled(project, "\x1b[1m")
    );
    truncate_line(&text, width)
}

fn board_project_footer(app: &App, branch: &str, changes: usize, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if branch.is_empty() {
        return " ".repeat(width);
    }

    let icon = if app.icons { "\u{f062c}" } else { "⎇" };
    let marker = format!("±{}", changes);
    let marker_width = visible_width(&marker);
    let prefix_width = 1 + visible_width(icon) + 1 + 1;
    let branch_width = width.saturating_sub(prefix_width + marker_width);
    let branch = truncate_title(branch, branch_width);

    format!(
        " {} {} {}",
        styled(icon, "\x1b[38;5;245m"),
        styled(&branch, "\x1b[38;5;245m"),
        styled(&marker, "\x1b[38;5;214m")
    )
}

fn board_state_marker(app: &App, agent: &Agent) -> String {
    match agent.state {
        AgentState::Blocked => blocked_pill(app, "Blocked"),
        AgentState::Working => styled(SPINNER[app.spinner], "\x1b[38;5;39m\x1b[1m"),
        AgentState::Error => styled("ERR", "\x1b[38;5;203m\x1b[1m"),
        AgentState::Unknown => styled("UNK", "\x1b[38;5;240m"),
        AgentState::Done | AgentState::Idle => String::new(),
    }
}

fn board_title_lines(title: &str, width: usize) -> (String, String) {
    if width == 0 {
        return (String::new(), String::new());
    }
    if visible_width(title) <= width {
        return (title.to_string(), String::new());
    }

    let mut first = String::new();
    let mut visible = 0;
    let mut index = 0;
    for (idx, ch) in title.char_indices() {
        let ch_width = ch.width().unwrap_or(0);
        if visible + ch_width > width {
            break;
        }
        first.push(ch);
        visible += ch_width;
        index = idx + ch.len_utf8();
    }

    let remainder = &title[index..];
    if visible_width(remainder) <= width {
        return (first, remainder.to_string());
    }

    let second = truncate_title(remainder, width.saturating_sub(1));
    let second = if visible_width(&second) < width {
        format!("{}…", second)
    } else {
        second
    };
    (first, second)
}

fn board_card(app: &App, agent: &Agent, selected: bool, card_width: usize) -> Vec<String> {
    let inner_width = card_width.saturating_sub(5);
    let name = display_agent(&agent.agent);
    let header_left = match agent_icon(app, &agent.agent) {
        Some(icon) => styled(&format!("{} {}", icon, name), "\x1b[1m"),
        None => styled(name, "\x1b[1m"),
    };
    let header_right = board_state_marker(app, agent);
    let header = two_column(&header_left, &header_right, inner_width);
    let (title1, title2) = board_title_lines(&agent.title, inner_width);

    let border = if selected {
        "\x1b[1;38;5;39m"
    } else {
        CARD_BORDER_COLOR
    };

    let top = styled(&format!("╭{}╮", "─".repeat(inner_width + 2)), border);
    let bottom = styled(&format!("╰{}╯", "─".repeat(inner_width + 2)), border);
    let side = styled("│", border);

    vec![
        format!(" {}", top),
        format!(" {} {} {}", side, pad_to_width(&header, inner_width), side),
        format!(" {} {} {}", side, pad_to_width(&title1, inner_width), side),
        format!(" {} {} {}", side, pad_to_width(&title2, inner_width), side),
        format!(" {}", bottom),
    ]
}

fn board_compact_card(app: &App, agent: &Agent, selected: bool, card_width: usize) -> String {
    let inner_width = card_width.saturating_sub(2).max(8);
    let prefix = if selected { "▸" } else { " " };
    let marker = board_state_marker(app, agent);
    let marker_w = visible_width(&marker);
    let title_budget = inner_width.saturating_sub(marker_w + 3).max(4);
    let label = format!(
        "{} {} · {}",
        prefix,
        display_agent(&agent.agent),
        agent.title
    );
    let left = truncate_title(&label, title_budget);
    let row = two_column(&left, &marker, inner_width);
    if selected {
        format!(" {}", styled(&row, "\x1b[1;38;5;39m"))
    } else {
        format!(" {}", row)
    }
}

fn board_column(
    app: &App,
    lane_data: &BoardLaneData<'_>,
    selected_agent: Option<&Agent>,
    active: bool,
    expanded: bool,
    card_width: usize,
    compact_cards: bool,
) -> BoardColumnRender {
    let width = if expanded {
        card_width
    } else {
        BOARD_COLLAPSED_WIDTH
    };
    let count = lane_data
        .projects
        .iter()
        .map(|project| project.agents.len())
        .sum();

    let header_lines = [
        board_lane_header(app, lane_data.lane, count, expanded, width, None),
        board_lane_separator(lane_data.lane, active, expanded, width),
    ];
    let mut body_lines = Vec::new();
    let mut card_spans = Vec::new();
    let mut selected_span = None;

    if expanded {
        for (project_idx, project) in lane_data.projects.iter().enumerate() {
            let group_start = body_lines.len();
            if !compact_cards {
                body_lines.push(String::new());
            }
            let header_start = body_lines.len();
            body_lines.push(board_project_header(
                app,
                project.project,
                project.remote,
                width,
            ));
            for (idx, agent) in project.agents.iter().enumerate() {
                let selected = selected_agent
                    .map(|selected| selected.id == agent.id)
                    .unwrap_or(false);
                let start = body_lines.len();
                if compact_cards {
                    body_lines.push(board_compact_card(app, agent, selected, card_width));
                } else {
                    body_lines.extend(board_card(app, agent, selected, card_width));
                }
                let end = body_lines.len();
                card_spans.push((start, end));
                if selected {
                    let context_start = if idx == 0 {
                        if project_idx == 0 {
                            group_start
                        } else {
                            header_start
                        }
                    } else {
                        start
                    };
                    selected_span = Some(SelectionSpan {
                        start,
                        end,
                        context_start,
                    });
                }
            }
            if !compact_cards {
                body_lines.push(board_project_footer(
                    app,
                    project.branch,
                    project.changes,
                    width,
                ));
            }
        }
        if count == 0 {
            if !compact_cards {
                body_lines.push(String::new());
            }
            body_lines.push(format!(" {}", styled("No agents", "\x1b[38;5;245m")));
        }
    }

    BoardColumnRender {
        width,
        header_lines,
        body_lines,
        card_spans,
        selected_span,
        count,
        expanded,
        active,
        lane: lane_data.lane,
    }
}

fn board_card_width(width: usize) -> usize {
    let four_lane_minimum =
        BOARD_MIN_CARD_WIDTH * BOARD_LANE_COUNT + BOARD_COLUMN_GAP * (BOARD_LANE_COUNT - 1);
    if width >= four_lane_minimum {
        (width - BOARD_COLUMN_GAP * (BOARD_LANE_COUNT - 1)) / BOARD_LANE_COUNT
    } else {
        BOARD_MIN_CARD_WIDTH
    }
}

fn board_expanded_count(width: usize, card_width: usize) -> usize {
    let mut expanded = 1;
    for count in 1..=BOARD_LANE_COUNT {
        let total = card_width * count
            + BOARD_COLLAPSED_WIDTH * (BOARD_LANE_COUNT - count)
            + BOARD_COLUMN_GAP * (BOARD_LANE_COUNT - 1);
        if total <= width {
            expanded = count;
        }
    }
    expanded
}

fn board_lane_agent_count(lanes: &[BoardLaneData<'_>], lane: BoardLane) -> usize {
    lanes
        .iter()
        .find(|lane_data| lane_data.lane == lane)
        .map(|lane_data| {
            lane_data
                .projects
                .iter()
                .map(|project| project.agents.len())
                .sum()
        })
        .unwrap_or(0)
}

fn expanded_board_lanes(
    lanes: &[BoardLaneData<'_>],
    active: BoardLane,
    max_count: usize,
) -> Vec<BoardLane> {
    if max_count >= BOARD_LANE_COUNT {
        return vec![
            BoardLane::Working,
            BoardLane::Other,
            BoardLane::Done,
            BoardLane::Idle,
        ];
    }

    let mut expanded = vec![active];
    if max_count <= 1 {
        return expanded;
    }

    for offset in 1..BOARD_LANE_COUNT {
        let lane = BoardLane::from_index(active.index() + offset);
        if expanded.contains(&lane) {
            continue;
        }
        if board_lane_agent_count(lanes, lane) > 0 {
            expanded.push(lane);
            if expanded.len() == max_count {
                break;
            }
        }
    }

    expanded
}

fn render_board(app: &App, width: usize, height: usize) -> (Vec<String>, usize) {
    let width = width.max(20);
    let height = height.max(6);
    let compact_search = app.search_active() && height <= 7;
    let mut header = header_lines_with_options(app, width, compact_search, None);
    let footer = footer_lines(app);
    let pinned_lane_rows = 2;
    let available = height.saturating_sub(header.len() + pinned_lane_rows + footer.len());
    let compact_cards = available < 6;

    let agents = app.visible_agents();
    let lanes = board_lanes(&agents);
    let selected_agent = app.selected_agent();
    let card_width = board_card_width(width);
    let expanded_count = board_expanded_count(width, card_width);
    let expanded_lanes = expanded_board_lanes(&lanes, app.board_lane, expanded_count);

    let mut columns = Vec::new();
    let mut selected_line = None;
    let mut scrolls = app.board_scrolls.get();

    for lane_data in &lanes {
        let expanded = expanded_lanes.contains(&lane_data.lane);
        let active = lane_data.lane == app.board_lane;
        let selected_in_lane = if active { selected_agent } else { None };
        let mut column = board_column(
            app,
            lane_data,
            selected_in_lane,
            active,
            expanded,
            card_width,
            compact_cards,
        );
        if column.selected_span.is_some() {
            selected_line = column.selected_span.map(|span| span.start);
        }
        let lane_idx = column.lane.index();
        let (visible_col, new_scroll, overflowed) = if column.expanded {
            let body_lines = std::mem::take(&mut column.body_lines);
            slice_viewport(
                body_lines,
                &column.card_spans,
                scrolls[lane_idx],
                column.selected_span,
                available,
                column.width,
                true,
            )
        } else {
            (Vec::new(), 0, false)
        };
        scrolls[lane_idx] = new_scroll;

        if available <= 3 && overflowed && column.expanded {
            let badge = if column.active && column.count > 0 {
                let pos = app.selected.min(column.count.saturating_sub(1)) + 1;
                Some(format!("{}/{}", pos, column.count))
            } else if column.count > 0 {
                Some(format!("+{}", column.count))
            } else {
                None
            };
            if let Some(badge) = badge {
                column.header_lines[0] = board_lane_header(
                    app,
                    column.lane,
                    column.count,
                    column.expanded,
                    column.width,
                    Some(&badge),
                );
            }
        }

        column.body_lines = visible_col;
        columns.push(column);
    }
    app.board_scrolls.set(scrolls);

    let mut pinned_rows = Vec::with_capacity(pinned_lane_rows + available);
    for row in 0..pinned_lane_rows {
        let mut line = String::with_capacity(width);
        for (idx, column) in columns.iter().enumerate() {
            if idx > 0 {
                for _ in 0..BOARD_COLUMN_GAP {
                    line.push(' ');
                }
            }
            push_padded(&mut line, &column.header_lines[row], column.width);
        }
        pinned_rows.push(truncate_line(&line, width));
    }
    for row in 0..available {
        let mut line = String::with_capacity(width);
        for (idx, column) in columns.iter().enumerate() {
            if idx > 0 {
                for _ in 0..BOARD_COLUMN_GAP {
                    line.push(' ');
                }
            }
            if let Some(content) = column.body_lines.get(row) {
                push_padded(&mut line, content, column.width);
            } else {
                for _ in 0..column.width {
                    line.push(' ');
                }
            }
        }
        pinned_rows.push(truncate_line(&line, width));
    }

    header.extend(pinned_rows);
    while header.len() + footer.len() < height {
        header.push(String::new());
    }
    for line in footer {
        header.push(truncate_line(&line, width));
    }
    header.truncate(height);
    (header, selected_line.unwrap_or(0))
}

pub fn render(app: &App, width: usize, height: usize) -> (Vec<String>, usize) {
    if app.view_mode == ViewMode::Board {
        return render_board(app, width, height);
    }

    let width = width.max(20);
    let height = height.max(6);
    let compact_search = app.search_active() && height <= 7;
    let base_header = header_lines_with_options(app, width, compact_search, None);
    let footer = footer_lines(app);
    let available = height.saturating_sub(base_header.len() + footer.len());
    let compact_cards = available < 6;

    let selected_agent = app.selected_agent();
    let mut body = Vec::new();
    let mut card_spans = Vec::new();
    let mut selected_span = None;

    let hosts = {
        let host_tab = app.host_tab;
        app.hosts
            .iter()
            .enumerate()
            .filter(move |(idx, _)| host_tab < 0 || host_tab as usize == *idx)
            .map(|(_, runtime)| runtime)
    };

    if app.search_has_no_results() {
        push_search_empty_cat(&mut body, app, width);
    } else {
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
            let host_start = body.len();
            if show_header {
                body.push(host_header(app, runtime, width));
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
                if app.query.trim().is_empty() {
                    body.push(" ● No coding agents running".into());
                    body.push("   Launch pi, claude, or codex in any Rex pane.".into());
                }
                continue;
            }

            for (session_idx, session) in group_sessions(&agents).into_iter().enumerate() {
                let session_start = body.len();
                body.push(format!(" {}", styled(session.label, "\x1b[38;5;245m")));
                for (project_idx, project) in session.projects.into_iter().enumerate() {
                    let project_start = body.len();
                    body.push(format!(
                        " {} {}",
                        styled(project_icon(app), "\x1b[38;5;220m"),
                        project_line(&project)
                    ));
                    for (agent_idx, agent) in project.agents.into_iter().enumerate() {
                        let start = body.len();
                        if compact_cards {
                            render_compact_list_card(app, agent, selected_agent, width, &mut body);
                        } else {
                            render_agent_card(app, agent, selected_agent, width, &mut body);
                        }
                        let end = body.len();
                        card_spans.push((start, end));
                        if selected_agent.is_some_and(|selected| selected.id == agent.id) {
                            let context_start = if agent_idx == 0 {
                                if project_idx == 0 && session_idx == 0 && show_header {
                                    host_start
                                } else if project_idx == 0 {
                                    session_start
                                } else {
                                    project_start
                                }
                            } else {
                                start
                            };
                            selected_span = Some(SelectionSpan {
                                start,
                                end,
                                context_start,
                            });
                        }
                    }
                }
            }
        }
    }

    let (visible_body, new_scroll, overflowed) = slice_viewport(
        body,
        &card_spans,
        app.list_scroll.get(),
        selected_span,
        available,
        width,
        false,
    );
    app.list_scroll.set(new_scroll);

    let total_agents = app.active_agent_count();
    let position_badge = if available <= 3 && overflowed && total_agents > 0 {
        let pos = app.selected.min(total_agents.saturating_sub(1)) + 1;
        Some(format!("{}/{}", pos, total_agents))
    } else {
        None
    };

    let mut header = if position_badge.is_some() {
        header_lines_with_options(app, width, compact_search, position_badge.as_deref())
    } else {
        base_header
    };
    header.extend(visible_body);
    while header.len() + footer.len() < height {
        header.push(String::new());
    }
    for line in footer {
        header.push(truncate_line(&line, width));
    }
    header.truncate(height);
    (header, selected_span.map(|span| span.start).unwrap_or(0))
}

fn push_search_empty_cat(body: &mut Vec<String>, app: &App, width: usize) {
    let frame = app.search_empty_frame % 2;
    let cat: [&str; 5] = if frame == 0 {
        [
            r"                       /)",
            r"              /\___/\ ((",
            r"              \`@_@'/  ))",
            r"              {_:Y:.}_//",
            r"   ----------{_}^-'{_}----------",
        ]
    } else {
        [
            r"         (\",
            r"          ))  /\___/\",
            r"          ((  \`o_o'/",
            r"           \\_{_:Y:.}",
            r"   ----------{_}^-'{_}----------",
        ]
    };

    let cat_width = cat
        .iter()
        .map(|line| visible_width(line))
        .max()
        .unwrap_or(0);
    let left_padding = width.saturating_sub(cat_width) / 2;
    let padding = " ".repeat(left_padding);
    let white = "\x1b[38;5;231m\x1b[1m";
    for line in cat {
        body.push(format!("{}{}", padding, styled(line, white)));
    }

    push_centered_text(body, "(404: No matching agents)", width);
    push_centered_text(body, app.search_empty_joke_line(), width);
}

fn push_centered_text(body: &mut Vec<String>, text: &str, width: usize) {
    let padding = " ".repeat(width.saturating_sub(visible_width(text)) / 2);
    body.push(format!("{}{}", padding, text));
}

fn header_lines_with_options(
    app: &App,
    width: usize,
    compact_search: bool,
    position_badge: Option<&str>,
) -> Vec<String> {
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
    let left = format!(
        " {} {}",
        if app.icons { "\u{f06a9}" } else { "*" },
        styled("AgentsHUD", "\x1b[1m")
    );
    let right = match position_badge {
        Some(badge) => format!(
            "{}  {}",
            counters.join("  "),
            styled(badge, "\x1b[38;5;245m")
        ),
        None => counters.join("  "),
    };
    let first = two_column(&left, &right, width.saturating_sub(1));
    let mut lines = vec![first];

    if app.view_mode != ViewMode::Board {
        lines.push(format!(" {}", tabs_line(app)));
    }
    if app.search_active() {
        if compact_search {
            lines.push(compact_search_line(app, width));
        } else {
            lines.extend(search_box_lines(app, width));
        }
    }
    lines
}

fn compact_search_line(app: &App, width: usize) -> String {
    let input_focused = app.search_input_focused();
    let border = if input_focused {
        "\x1b[38;5;39m\x1b[1m"
    } else {
        "\x1b[38;5;245m"
    };
    let magnify = if app.icons { "\u{f0349}" } else { "/" };
    let cursor = if input_focused {
        styled("▏", border)
    } else {
        String::new()
    };
    let query_width = width
        .saturating_sub(visible_width(magnify) + 4 + usize::from(input_focused))
        .max(1);
    let query = truncate_title(&app.query, query_width);
    let line = format!(
        " {} {}{}",
        styled(magnify, border),
        styled(&query, border),
        cursor
    );
    truncate_line(&line, width)
}

fn search_box_lines(app: &App, width: usize) -> Vec<String> {
    let inner_width = width.saturating_sub(6).max(10);
    let input_focused = app.search_input_focused();
    let border = if input_focused {
        "\x1b[38;5;39m\x1b[1m"
    } else {
        "\x1b[38;5;245m"
    };
    let top = styled(&format!("╭{}╮", "─".repeat(inner_width + 2)), border);
    let magnify = if app.icons { "\u{f0349}" } else { "/" };
    let cursor_width = usize::from(input_focused);
    let query_width = inner_width
        .saturating_sub(visible_width(magnify) + 1 + cursor_width)
        .max(1);
    let query = truncate_title(&app.query, query_width);
    let cursor = if input_focused {
        styled("▏", border)
    } else {
        String::new()
    };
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
    let total_agents = app
        .hosts
        .iter()
        .map(|runtime| runtime.agents.len())
        .sum::<usize>();
    let all_label = format!("All({})", total_agents);
    if app.hosts.is_empty() {
        return styled(&all_label, "\x1b[48;5;231m\x1b[38;5;16m\x1b[1m");
    }
    let mut tabs = Vec::new();
    for (idx, label) in std::iter::once(all_label)
        .chain(app.hosts.iter().map(|runtime| {
            format!(
                "{} {}({})",
                host_icon(app, runtime.host.local, runtime.host.status),
                runtime.host.label,
                runtime.agents.len()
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

fn host_header(app: &App, runtime: &HostRuntime, width: usize) -> String {
    let label_color = match runtime.host.status {
        HostStatus::Online => "\x1b[38;5;39m\x1b[1m",
        HostStatus::Connecting => "\x1b[38;5;245m\x1b[1m",
        HostStatus::Offline => "\x1b[38;5;203m\x1b[1m",
    };
    let icon = host_icon(app, runtime.host.local, runtime.host.status);
    let mut label = styled(&format!("{} {}", icon, runtime.host.label), label_color);
    let total = width.saturating_sub(1);
    let max_label_width = total.saturating_sub(2);
    if visible_width(&label) > max_label_width {
        label = truncate_line(&label, max_label_width);
    }
    let rule_width = total.saturating_sub(visible_width(&label) + 2);
    format!(
        " {} {}",
        label,
        styled(&"─".repeat(rule_width), CARD_BORDER_COLOR)
    )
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

    let shortcuts = if app.view_mode == ViewMode::Board {
        if app.search_input_focused() && app.search_has_no_results() {
            format!(
                "{} {} · {} {} · {} {}",
                key("esc"),
                gray("exit"),
                key("ctrl-u"),
                gray("clear"),
                key("tab"),
                gray("lane")
            )
        } else if app.search_input_focused() {
            format!(
                "{} {} · {} {} · {} {} · {} {}",
                key("enter"),
                gray("search"),
                key("esc"),
                gray("exit"),
                key("ctrl-u"),
                gray("clear"),
                key("tab"),
                gray("lane")
            )
        } else if app.search_results_focused() {
            format!(
                "{} {} · {} {} · {} {} · {} {} · {} {} · {} {}",
                key("j/k"),
                gray("move"),
                key("enter"),
                gray("jump"),
                key("h/l"),
                gray("lane"),
                key("/"),
                gray("search"),
                key("esc"),
                gray("exit"),
                key("v"),
                gray("list")
            )
        } else {
            format!(
                "{} {} · {} {} · {} {} · {} {} · {} {} · {} {}",
                key("j/k"),
                gray("move"),
                key("h/l"),
                gray("lane"),
                key("enter"),
                gray("jump"),
                key("/"),
                gray("filter"),
                key("v"),
                gray("list"),
                key("q"),
                gray("quit")
            )
        }
    } else if app.search_input_focused() && app.search_has_no_results() {
        format!(
            "{} {} · {} {} · {} {}",
            key("esc"),
            gray("exit"),
            key("ctrl-u"),
            gray("clear"),
            key("tab"),
            gray("host")
        )
    } else if app.search_input_focused() {
        format!(
            "{} {} · {} {} · {} {} · {} {}",
            key("enter"),
            gray("search"),
            key("esc"),
            gray("exit"),
            key("ctrl-u"),
            gray("clear"),
            key("tab"),
            gray("host")
        )
    } else if app.search_results_focused() {
        format!(
            "{} {} · {} {} · {} {} · {} {} · {} {}",
            key("j/k"),
            gray("move"),
            key("enter"),
            gray("jump"),
            key("/"),
            gray("search"),
            key("esc"),
            gray("exit"),
            key("tab"),
            gray("host")
        )
    } else {
        format!(
            "{} {} · {} {} · {} {} · {} {} · {} {} · {} {}",
            key("j/k"),
            gray("move"),
            key("enter"),
            gray("jump"),
            key("/"),
            gray("filter"),
            key("v"),
            gray("board"),
            key("tab"),
            gray("host"),
            key("q"),
            gray("quit")
        )
    };
    lines.push(shortcuts);
    lines
}

struct ProjectGroup<'a> {
    project: &'a str,
    branch: &'a str,
    changes: usize,
    agents: Vec<&'a Agent>,
}

struct SessionGroup<'a> {
    id: &'a str,
    label: &'a str,
    projects: Vec<ProjectGroup<'a>>,
}

fn group_sessions<'a>(agents: &[&'a Agent]) -> Vec<SessionGroup<'a>> {
    let mut sessions = Vec::new();
    for agent in agents.iter().copied() {
        let session_pos = sessions
            .iter()
            .position(|session: &SessionGroup<'_>| session.id == agent.session_id.as_str());
        let session_pos = match session_pos {
            Some(pos) => pos,
            None => {
                sessions.push(SessionGroup {
                    id: agent.session_id.as_str(),
                    label: agent.session_label.as_str(),
                    projects: Vec::new(),
                });
                sessions.len() - 1
            }
        };
        let session = &mut sessions[session_pos];
        let project_pos = session
            .projects
            .iter()
            .position(|project| project.project == agent.project.as_str());
        let project_pos = match project_pos {
            Some(pos) => pos,
            None => {
                session.projects.push(ProjectGroup {
                    project: agent.project.as_str(),
                    branch: agent.branch.as_str(),
                    changes: agent.branch_changes,
                    agents: Vec::new(),
                });
                session.projects.len() - 1
            }
        };
        let project = &mut session.projects[project_pos];
        if project.branch.is_empty() {
            project.branch = agent.branch.as_str();
        }
        project.changes = project.changes.max(agent.branch_changes);
        project.agents.push(agent);
    }
    sessions
}

fn project_line(project: &ProjectGroup<'_>) -> String {
    let name = styled(project.project, "\x1b[1m");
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

fn render_compact_list_card(
    app: &App,
    agent: &Agent,
    selected: Option<&Agent>,
    width: usize,
    body: &mut Vec<String>,
) {
    let is_selected = selected.is_some_and(|selected| selected.id == agent.id);
    let inner_width = width.saturating_sub(3).max(10);
    let prefix = if is_selected { "▸" } else { " " };
    let marker = board_state_marker(app, agent);
    let marker_w = visible_width(&marker);
    let name = display_agent(&agent.agent);
    let left_budget = inner_width.saturating_sub(marker_w + 2).max(6);
    let left = truncate_title(
        &format!("{} {} · {}", prefix, name, agent.title),
        left_budget,
    );
    let row = two_column(&left, &marker, inner_width);
    if is_selected {
        body.push(format!(" {}", styled(&row, "\x1b[1;38;5;39m")));
    } else {
        body.push(format!(" {}", row));
    }
}

fn render_agent_card(
    app: &App,
    agent: &Agent,
    selected: Option<&Agent>,
    width: usize,
    body: &mut Vec<String>,
) {
    let is_selected = selected.is_some_and(|selected| selected.id == agent.id);
    let inner_width = width.saturating_sub(6).max(10);
    let mut name = match agent_icon(app, &agent.agent) {
        Some(icon) => format!("{} {}", icon, display_agent(&agent.agent)),
        None => display_agent(&agent.agent).to_string(),
    };
    if agent.is_current {
        name = format!("{} {}", name, styled("· here", "\x1b[38;5;42m"));
    }
    let first_line = two_column(
        &styled(&name, "\x1b[1m"),
        &state_pill(app, agent),
        inner_width,
    );
    let second_line = styled(&truncate_title(&agent.title, inner_width), "\x1b[1m");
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
        CARD_BORDER_COLOR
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

fn display_agent(agent: &str) -> &str {
    if agent == "pi" {
        "Pi"
    } else {
        agent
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
        "\u{f07c}"
    } else {
        ">"
    }
}

fn agent_icon<'a>(app: &'a App, name: &str) -> Option<&'a str> {
    if !app.icons {
        return Some("*");
    }
    match app.agent_icons.get(name) {
        Some(Some(icon)) if icon.is_empty() => None,
        Some(Some(icon)) => Some(icon),
        _ => Some(FALLBACK_AGENT_ICON),
    }
}

fn truncate_line(line: &str, width: usize) -> String {
    let mut visible = 0;
    let mut in_escape = false;
    let mut has_ansi = false;
    for (idx, ch) in line.char_indices() {
        if in_escape {
            if ch == 'm' {
                in_escape = false;
            }
            continue;
        }
        if ch == '\x1b' {
            in_escape = true;
            has_ansi = true;
            continue;
        }
        let char_width = ch.width().unwrap_or(0);
        if visible + char_width > width {
            let mut result = String::with_capacity(idx + 4);
            result.push_str(&line[..idx]);
            if has_ansi && !result.ends_with("\x1b[0m") {
                result.push_str("\x1b[0m");
            }
            return result;
        }
        visible += char_width;
    }
    if !has_ansi {
        return line.to_string();
    }
    let mut result = String::with_capacity(line.len() + 4);
    result.push_str(line);
    if !result.ends_with("\x1b[0m") {
        result.push_str("\x1b[0m");
    }
    result
}

/// Same as `truncate_line` but returns the owned line untouched when it already fits.
fn truncate_line_owned(mut line: String, width: usize) -> String {
    let mut visible = 0;
    let mut in_escape = false;
    let mut has_ansi = false;
    for ch in line.chars() {
        if in_escape {
            if ch == 'm' {
                in_escape = false;
            }
            continue;
        }
        if ch == '\x1b' {
            in_escape = true;
            has_ansi = true;
            continue;
        }
        let char_width = ch.width().unwrap_or(0);
        if visible + char_width > width {
            return truncate_line(&line, width);
        }
        visible += char_width;
    }
    if has_ansi && !line.ends_with("\x1b[0m") {
        line.push_str("\x1b[0m");
    }
    line
}

fn two_column(left: &str, right: &str, width: usize) -> String {
    let right_width = visible_width(right);
    let left_width = width.saturating_sub(right_width + 3);
    let left = truncate_line(left, left_width);
    let padding = width
        .saturating_sub(visible_width(&left))
        .saturating_sub(right_width);
    let mut out = String::with_capacity(left.len() + padding + right.len());
    out.push_str(&left);
    for _ in 0..padding {
        out.push(' ');
    }
    out.push_str(right);
    out
}

fn truncate_title(title: &str, width: usize) -> String {
    if visible_width(title) <= width {
        return title.to_string();
    }
    if width == 0 {
        return String::new();
    }
    if width == 1 {
        return "…".to_string();
    }

    let limit = width - 1;
    let mut result = String::new();
    let mut visible = 0;
    for ch in title.chars() {
        let char_width = ch.width().unwrap_or(0);
        if visible + char_width > limit {
            break;
        }
        result.push(ch);
        visible += char_width;
    }
    result.push('…');
    result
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
    let mut out = String::with_capacity(width.max(line.len()));
    push_padded(&mut out, line, width);
    out
}

fn push_padded(out: &mut String, line: &str, width: usize) {
    let current = visible_width(line);
    if current >= width {
        out.push_str(&truncate_line(line, width));
    } else {
        out.push_str(line);
        for _ in 0..width - current {
            out.push(' ');
        }
    }
}

fn styled(text: &str, color: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(color.len() + text.len() + 4);
    out.push_str(color);
    out.push_str(text);
    out.push_str("\x1b[0m");
    out
}

fn state_pill(app: &App, agent: &Agent) -> String {
    let icon = if agent.state == AgentState::Working {
        SPINNER[app.spinner]
    } else {
        state_icon(app, agent)
    };
    let progress = if agent.state == AgentState::Working {
        agent.progress.map(|progress| format!("{}%", progress))
    } else {
        None
    };
    let text: &str = match agent.state {
        AgentState::Blocked => "Blocked",
        AgentState::Error => "Error",
        AgentState::Done => "Done",
        AgentState::Working => progress.as_deref().unwrap_or("Working"),
        AgentState::Idle => "Idle",
        AgentState::Unknown => "Unknown",
    };
    let label = if icon.is_empty() {
        text.to_string()
    } else {
        format!("{} {}", icon, text)
    };
    match agent.state {
        AgentState::Blocked => blocked_pill(app, &label),
        AgentState::Error => styled(&label, "\x1b[38;5;203m\x1b[1m"),
        AgentState::Done => styled(&label, "\x1b[38;5;42m"),
        AgentState::Working => styled(&label, "\x1b[38;5;39m\x1b[1m"),
        AgentState::Idle => styled(&label, "\x1b[38;5;245m"),
        AgentState::Unknown => styled(&label, "\x1b[38;5;240m"),
    }
}

fn blocked_pill(app: &App, label: &str) -> String {
    let body = styled(
        &format!(" {} ", label),
        "\x1b[48;5;214m\x1b[38;5;16m\x1b[1m",
    );
    if app.icons {
        format!(
            "{}{}{}",
            styled("\u{e0b6}", "\x1b[38;5;214m"),
            body,
            styled("\u{e0b4}", "\x1b[38;5;214m")
        )
    } else {
        body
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
    use crate::app::{App, HostRuntime, SearchFocus};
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

        let agents = lines.first().expect("AgentsHUD header");
        let host = lines
            .iter()
            .find(|line| line.contains("\u{f0322}") && !line.contains("All"))
            .expect("host header");
        assert_eq!(left_edge(agents), 1);
        assert_eq!(left_edge(host), 1);
    }

    #[test]
    fn list_tabs_show_agent_counts() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent("card")];
        let mut remote = HostRuntime::new(Host::remote("remote"));
        remote.agents = vec![test_agent("remote card")];
        let app = App::new(vec![runtime, remote], true);
        let (lines, _) = render(&app, 120, 30);

        assert!(
            lines[1].contains("All(2)")
                && lines[1].contains("laptop(1)")
                && lines[1].contains("remote(1)"),
            "list tabs should show agent counts: {:?}",
            lines[1]
        );
    }

    #[test]
    fn list_project_icon_matches_board_folder_icon() {
        let app = App::new(Vec::new(), true);

        assert_eq!(project_icon(&app), "\u{f07c}");
    }

    #[test]
    fn header_first_line_keeps_the_agents_title() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent("card")];
        let app = App::new(vec![runtime], true);
        let (lines, _) = render(&app, 100, 30);
        assert!(
            lines[0].contains("AgentsHUD"),
            "first header line must keep the AgentsHUD title: {:?}",
            lines[0]
        );
    }

    #[test]
    fn shortcuts_stay_on_the_last_line_when_content_is_short() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent("card")];
        let app = App::new(vec![runtime], true);
        let (lines, _) = render(&app, 100, 30);

        assert_eq!(lines.len(), 30);
        assert!(
            lines
                .last()
                .is_some_and(|line| line.contains("j/k") && line.contains("quit")),
            "shortcuts should be pinned to the final line: {:?}",
            lines.last()
        );
    }

    #[test]
    fn shortcuts_stay_on_the_last_line_in_minimum_height_filter_mode() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent("card")];
        let mut app = App::new(vec![runtime], true);
        app.search_focus = Some(SearchFocus::Input);
        let (lines, _) = render(&app, 100, 6);

        assert_eq!(lines.len(), 6);
        assert!(
            lines
                .last()
                .is_some_and(|line| line.contains("enter") && line.contains("search")),
            "search-input shortcuts should remain visible at minimum height: {:?}",
            lines.last()
        );
    }

    #[test]
    fn long_card_titles_are_truncated_to_one_line() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent(&"x".repeat(200))];
        let app = App::new(vec![runtime], true);
        let (lines, _) = render(&app, 60, 20);

        let top = lines
            .iter()
            .position(|line| line.contains('╭'))
            .expect("card top border");
        let second = &lines[top + 2];
        assert_eq!(
            visible_width(second),
            59,
            "long title should be truncated without changing the card width: {:?}",
            second
        );
        assert!(
            second.contains('…'),
            "long title should end with an ellipsis"
        );
    }

    #[test]
    fn host_headers_use_the_card_border_rule_without_host_separator() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent("card")];
        let remote = HostRuntime::new(Host::remote("remote"));
        let app = App::new(vec![runtime, remote], true);
        let (lines, _) = render(&app, 100, 30);

        assert!(
            !lines.iter().any(|line| line.contains("8<----[ cut here ]")),
            "host separator should be removed"
        );
        let host_rules = lines
            .iter()
            .filter(|line| line.contains("\u{f0322}") && line.contains('─'));
        for line in host_rules {
            assert_eq!(visible_width(line), 99);
            assert!(
                line.contains(CARD_BORDER_COLOR),
                "host rule should match the card border color: {:?}",
                line
            );
        }
    }

    #[test]
    fn session_name_has_no_trailing_rule() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![test_agent("card")];
        let app = App::new(vec![runtime], true);
        let (lines, _) = render(&app, 100, 30);

        let session = lines
            .iter()
            .find(|line| line.contains("session"))
            .expect("session label");
        assert!(
            !session.contains('-') && !session.contains('─'),
            "session should not have a trailing rule: {:?}",
            session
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

    pub(super) fn strip_ansi(line: &str) -> String {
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
    fn blocked_card_uses_a_padded_capsule_with_powerline_caps() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        let mut agent = super::tests::test_agent("blocked");
        agent.state = AgentState::Blocked;
        runtime.agents = vec![agent];
        let app = App::new(vec![runtime], true);
        let agent = &app.hosts[0].agents[0];
        let pill = state_pill(&app, agent);

        assert!(
            pill.contains("\x1b[48;5;214m\x1b[38;5;16m\x1b[1m \u{f033e} Blocked "),
            "blocked pill should have padded background: {:?}",
            pill
        );
        assert!(
            pill.contains("\u{e0b6}") && pill.contains("\u{e0b4}"),
            "blocked pill should use rounded powerline caps: {:?}",
            pill
        );
    }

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

        let header = lines.first().expect("AgentsHUD header");
        let separator = lines
            .iter()
            .find(|line| line.contains("\u{f0322}") && !line.contains("All"))
            .expect("host header rule");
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
    use crate::app::{App, HostRuntime, SearchFocus, SEARCH_EMPTY_JOKES};
    use crate::domain::Host;

    #[test]
    fn filter_mode_renders_a_search_box_under_the_tabs() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![super::tests::test_agent("card")];
        let mut app = App::new(vec![runtime], true);
        app.search_focus = Some(SearchFocus::Input);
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
    fn committed_search_keeps_box_without_cursor_and_shows_result_shortcuts() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![super::tests::test_agent("card")];
        let mut app = App::new(vec![runtime], true);
        app.search_focus = Some(SearchFocus::Results);
        app.query = "rex".into();
        let (lines, _) = render(&app, 100, 30);

        assert!(
            lines[3].contains("rex"),
            "committed query should remain visible"
        );
        assert!(
            !lines[3].contains('▏'),
            "unfocused search box should not show a cursor"
        );
        assert!(lines
            .last()
            .is_some_and(|line| line.contains("j/k") && line.contains("jump")));
    }

    #[test]
    fn empty_search_renders_one_global_empty_prompt() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        runtime.agents = vec![super::tests::test_agent("card")];
        let mut app = App::new(vec![runtime], true);
        app.search_focus = Some(SearchFocus::Input);
        app.query = "missing".into();
        let (lines, _) = render(&app, 100, 30);

        let empty_count = lines
            .iter()
            .filter(|line| line.contains("No matching agents"))
            .count();
        assert_eq!(
            empty_count, 1,
            "search empty prompt should be global: {:?}",
            lines
        );
        let footer = lines.last().expect("footer");
        assert!(footer.contains("esc") && footer.contains("exit"));
        assert!(footer.contains("ctrl-u") && footer.contains("clear"));
        assert!(
            !footer.contains("enter"),
            "empty search cannot commit a result"
        );
    }

    #[test]
    fn empty_search_uses_centered_white_cat_random_joke_and_two_tail_frames() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        runtime.agents = vec![super::tests::test_agent("card")];
        let mut app = App::new(vec![runtime], true);
        app.search_focus = Some(SearchFocus::Input);
        app.query = "missing".into();
        let (first, _) = render(&app, 100, 30);

        let head = first
            .iter()
            .find(|line| line.contains(r"/\___/\ ("))
            .expect("right-tail cat head");
        assert!(head.contains("\x1b[38;5;231m"));
        assert!(head.starts_with(&" ".repeat(34)));
        let eye = first
            .iter()
            .find(|line| line.contains("@_@"))
            .expect("cat eyes");
        assert!(eye.starts_with(&" ".repeat(34)));
        assert!(first.iter().any(|line| line.contains("No matching agents")));
        assert!(SEARCH_EMPTY_JOKES.contains(&app.search_empty_joke_line()));

        app.search_empty_frame = 1;
        let (second, _) = render(&app, 100, 30);
        let head = second
            .iter()
            .find(|line| line.contains(r"))  /\___/\"))
            .expect("left-tail cat head");
        assert!(head.contains("\x1b[38;5;231m"));
        assert!(head.starts_with(&" ".repeat(34)));
        let eye = second
            .iter()
            .find(|line| line.contains("o_o"))
            .expect("cat eyes");
        assert!(eye.starts_with(&" ".repeat(34)));
    }

    #[test]
    fn list_footer_shows_view_toggle_shortcut() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![super::tests::test_agent("card")];
        let app = App::new(vec![runtime], true);
        let (lines, _) = render(&app, 100, 30);

        let footer = lines.last().expect("footer");
        assert!(footer.contains("v") && footer.contains("board"));
    }

    #[test]
    fn focused_search_shows_input_shortcuts_instead_of_navigation_shortcuts() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![super::tests::test_agent("card")];
        let mut app = App::new(vec![runtime], true);
        app.search_focus = Some(SearchFocus::Input);
        app.query = "rex".into();
        let (lines, _) = render(&app, 100, 30);

        let footer = lines.last().expect("footer");
        assert!(footer.contains("enter") && footer.contains("search"));
        assert!(footer.contains("ctrl-u") && footer.contains("clear"));
        assert!(!footer.contains("j/k"));
        assert!(!footer.contains("jump"));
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
    use crate::app::{App, HostRuntime, SearchFocus};
    use crate::domain::Host;

    #[test]
    fn filter_mode_has_only_one_input_box() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![super::tests::test_agent("card")];
        let mut app = App::new(vec![runtime], true);
        app.search_focus = Some(SearchFocus::Input);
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

#[cfg(test)]
mod board_layout_tests {
    use super::*;
    use crate::app::{App, BoardLane, HostRuntime, ViewMode};
    use crate::domain::{AgentState, Host};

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

    fn board_agent(title: &str, state: AgentState) -> crate::domain::Agent {
        let mut agent = crate::layout::tests::test_agent(title);
        agent.state = state;
        agent
    }

    fn board_app(agents: Vec<crate::domain::Agent>) -> App {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = agents;
        App::new(vec![runtime], false)
    }

    #[test]
    fn board_wide_layout_shows_all_lanes_without_page_header() {
        let mut app = board_app(vec![
            board_agent("working card", AgentState::Working),
            board_agent("blocked card", AgentState::Blocked),
            board_agent("error card", AgentState::Error),
            board_agent("done card", AgentState::Done),
            board_agent("idle card", AgentState::Idle),
        ]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 126, 40);
        let rendered = lines.iter().map(|line| plain(line)).collect::<Vec<_>>();
        let joined = rendered.join("\n");

        assert!(
            rendered[1].starts_with(" w Working (2)"),
            "first board lane should follow the AgentsHUD header: {:?}",
            rendered[1]
        );
        assert!(joined.contains("! Other (1)"));
        assert!(joined.contains("v Done (1)"));
        assert!(joined.contains("- Idle (1)"));
        assert!(joined.contains("working card"));
        assert!(joined.contains("blocked card"));
        assert!(joined.contains("error card"));
        assert!(joined.contains("done card"));
        assert!(joined.contains("idle card"));
        assert!(!joined.contains("BOARD  1/4"));
        assert!(!joined.contains("All "));
    }

    #[test]
    fn board_collapses_lanes_when_only_two_card_columns_fit() {
        let mut app = board_app(vec![
            board_agent("working card", AgentState::Working),
            board_agent("blocked card", AgentState::Blocked),
            board_agent("error card", AgentState::Error),
            board_agent("done card", AgentState::Done),
            board_agent("idle card", AgentState::Idle),
        ]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 78, 40);
        let joined = lines
            .iter()
            .map(|line| plain(line))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(joined.contains("w Working (2)"));
        assert!(joined.contains("! Other (1)"));
        assert!(joined.contains("v (1)"));
        assert!(joined.contains("- (1)"));
        assert!(!joined.contains("v Done"));
        assert!(!joined.contains("- Idle"));
        assert!(joined.contains("=========================="));
        assert!(joined.contains("--------------------------"));
    }

    #[test]
    fn board_does_not_expand_empty_lanes_to_fill_available_width() {
        let mut app = board_app(vec![
            board_agent("working card", AgentState::Working),
            board_agent("done card", AgentState::Done),
        ]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 102, 40);
        let joined = lines
            .iter()
            .map(|line| plain(line))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(joined.contains("w Working (1)"));
        assert!(joined.contains("v Done (1)"));
        assert!(joined.contains("! (0)"));
        assert!(joined.contains("- (0)"));
        assert!(!joined.contains("! Other"));
        assert!(!joined.contains("- Idle"));
    }

    #[test]
    fn board_collapses_empty_lanes_before_lanes_with_agents() {
        let mut app = board_app(vec![
            board_agent("working card", AgentState::Working),
            board_agent("done card", AgentState::Done),
        ]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 78, 40);
        let joined = lines
            .iter()
            .map(|line| plain(line))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(joined.contains("w Working (1)"));
        assert!(joined.contains("v Done (1)"));
        assert!(joined.contains("! (0)"));
        assert!(joined.contains("- (0)"));
        assert!(!joined.contains("! Other"));
        assert!(!joined.contains("- Idle"));
    }

    #[test]
    fn tabbing_to_a_collapsed_lane_expands_it_and_collapses_adjacent_lanes() {
        let mut app = board_app(vec![
            board_agent("working card", AgentState::Working),
            board_agent("blocked card", AgentState::Blocked),
            board_agent("error card", AgentState::Error),
            board_agent("done card", AgentState::Done),
            board_agent("idle card", AgentState::Idle),
        ]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Done;

        let (lines, _) = render(&app, 78, 40);
        let joined = lines
            .iter()
            .map(|line| plain(line))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(joined.contains("v Done (1)"));
        assert!(joined.contains("- Idle (1)"));
        assert!(joined.contains("w (2)"));
        assert!(joined.contains("! (1)"));
        assert!(!joined.contains("w Working"));
        assert!(!joined.contains("! Other"));
    }

    #[test]
    fn board_minimum_width_keeps_one_card_column_and_status_icons() {
        let mut app = board_app(vec![
            board_agent("working card", AgentState::Working),
            board_agent("blocked card", AgentState::Blocked),
            board_agent("error card", AgentState::Error),
            board_agent("done card", AgentState::Done),
            board_agent("idle card", AgentState::Idle),
        ]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 54, 40);
        let joined = lines
            .iter()
            .map(|line| plain(line))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(joined.contains("w Working (2)"));
        assert!(joined.contains("! (1)"));
        assert!(joined.contains("v (1)"));
        assert!(joined.contains("- (1)"));
        assert!(joined.contains("working card"));
    }

    #[test]
    fn board_project_branch_and_changes_appear_once_after_the_last_card() {
        let mut first = board_agent("first card", AgentState::Working);
        first.branch = "main".into();
        first.branch_changes = 3;
        let mut second = board_agent("second card", AgentState::Working);
        second.branch = "main".into();
        second.branch_changes = 3;
        let mut app = board_app(vec![first, second]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 126, 40);
        let rendered = lines.iter().map(|line| plain(line)).collect::<Vec<_>>();
        let joined = rendered.join("\n");

        assert_eq!(
            joined.matches("project").count(),
            1,
            "project should only appear in the project group header: {joined:?}"
        );
        assert_eq!(
            joined.matches("main").count(),
            1,
            "branch should only appear in the project group footer: {joined:?}"
        );
        assert_eq!(
            joined.matches("±3").count(),
            1,
            "branch changes should only appear in the project group footer: {joined:?}"
        );

        let footer_index = rendered
            .iter()
            .position(|line| line.contains("main") && line.contains("±3"))
            .expect("project group footer");
        let last_card_index = rendered
            .iter()
            .rposition(|line| line.contains("second card"))
            .expect("last board card");
        assert!(
            footer_index > last_card_index,
            "project footer should appear below the last card: {rendered:?}"
        );
    }

    #[test]
    fn board_cards_only_show_exception_state_markers() {
        let mut app = board_app(vec![
            board_agent("working card", AgentState::Working),
            board_agent("blocked card", AgentState::Blocked),
            board_agent("error card", AgentState::Error),
            board_agent("unknown card", AgentState::Unknown),
            board_agent("done card", AgentState::Done),
            board_agent("idle card", AgentState::Idle),
        ]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 126, 40);
        let joined = lines
            .iter()
            .map(|line| plain(line))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(joined.contains("Blocked"));
        assert!(joined.contains("ERR"));
        assert!(joined.contains("UNK"));
        assert!(!joined.contains("WORK"));
        assert!(!joined.contains("DONE"));
        assert!(!joined.contains("IDLE"));
    }

    #[test]
    fn board_working_card_uses_the_current_spinner_frame() {
        let mut app = board_app(vec![board_agent("working card", AgentState::Working)]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;
        app.spinner = 3;

        let (lines, _) = render(&app, 126, 40);
        let joined = lines
            .iter()
            .map(|line| plain(line))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(
            joined.contains(SPINNER[3]),
            "working board card should use the current spinner frame: {joined:?}"
        );
    }

    #[test]
    fn board_blocked_card_uses_a_rounded_capsule() {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![board_agent("blocked card", AgentState::Blocked)];
        let mut app = App::new(vec![runtime], true);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 126, 40);
        let joined = lines
            .iter()
            .map(|line| plain(line))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(joined.contains("Blocked"));
        assert!(
            joined.contains('\u{e0b6}') && joined.contains('\u{e0b4}'),
            "blocked board card should use rounded capsule caps: {joined:?}"
        );
    }

    #[test]
    fn non_selected_board_cards_use_the_same_gray_border() {
        let app = board_app(Vec::new());
        let states = [
            AgentState::Working,
            AgentState::Blocked,
            AgentState::Error,
            AgentState::Done,
            AgentState::Idle,
            AgentState::Unknown,
        ];

        for state in states {
            let agent = board_agent("card", state);
            let lines = board_card(&app, &agent, false, BOARD_MIN_CARD_WIDTH);
            assert!(
                lines.iter().all(|line| line.contains(CARD_BORDER_COLOR)),
                "non-selected {state:?} card should use the neutral gray border: {lines:?}"
            );
        }

        let agent = board_agent("selected card", AgentState::Working);
        let lines = board_card(&app, &agent, true, BOARD_MIN_CARD_WIDTH);
        assert!(
            lines.iter().all(|line| line.contains("\x1b[1;38;5;39m")),
            "selected board card should use the highlight border: {lines:?}"
        );
    }

    #[test]
    fn board_expands_all_four_lanes_when_width_allows() {
        let mut app = board_app(vec![
            board_agent("working card", AgentState::Working),
            board_agent("done card", AgentState::Done),
        ]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 126, 40);
        let joined = lines
            .iter()
            .map(|line| plain(line))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(joined.contains("w Working (1)"));
        assert!(joined.contains("! Other (0)"));
        assert!(joined.contains("v Done (1)"));
        assert!(joined.contains("- Idle (0)"));
        assert!(!joined.contains("! (0)"));
        assert!(!joined.contains("- (0)"));
    }

    #[test]
    fn board_cards_grow_after_all_four_lanes_fit() {
        assert_eq!(board_card_width(126), 30);
        assert_eq!(board_card_width(130), 31);
        assert_eq!(board_card_width(138), 33);

        let mut app = board_app(vec![board_agent("working card", AgentState::Working)]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let agent = board_agent("working card", AgentState::Working);
        let card = board_card(&app, &agent, false, board_card_width(130));
        assert_eq!(visible_width(card.first().expect("card top border")), 31);
    }

    #[test]
    fn board_titles_are_wrapped_to_two_lines_with_ellipsis() {
        let title = "Add board view and navigation without performance regressions";
        let (first, second) = board_title_lines(title, 25);

        assert!(visible_width(&first) <= 25);
        assert!(visible_width(&second) <= 25);
        assert!(first.starts_with("Add board view and"));
        assert!(
            second.ends_with('…'),
            "overflowing board titles should end with an ellipsis: {second:?}"
        );
    }

    #[test]
    fn board_project_footer_keeps_branch_and_change_count() {
        let app = board_app(Vec::new());
        let footer = board_project_footer(&app, "main", 3, BOARD_MIN_CARD_WIDTH);

        assert!(
            footer.contains("\x1b[38;5;214m±3\x1b[0m"),
            "± and its count should use the same color: {footer:?}"
        );
        let footer = plain(&footer);
        assert!(
            footer.contains("main") && footer.contains("±3"),
            "project footer should include branch and change count: {footer:?}"
        );
    }

    #[test]
    fn board_project_footer_keeps_a_blank_line_without_a_branch() {
        let app = board_app(Vec::new());
        let footer = board_project_footer(&app, "", 0, BOARD_MIN_CARD_WIDTH);
        let rendered = plain(&footer);

        assert_eq!(
            visible_width(&rendered),
            BOARD_MIN_CARD_WIDTH,
            "non-git project groups should keep a blank alignment line: {footer:?}"
        );
        assert!(
            rendered.trim().is_empty(),
            "non-git project groups should not show branch or change data: {footer:?}"
        );
    }

    #[test]
    fn board_project_header_uses_folder_icon_for_local_and_host_icon_for_remote() {
        let app = App::new(Vec::new(), true);
        let local = board_project_header(&app, "local-project", false, BOARD_MIN_CARD_WIDTH);
        let remote = board_project_header(&app, "remote-project", true, BOARD_MIN_CARD_WIDTH);

        assert!(
            local.contains("\u{f07c}") && local.contains("\x1b[38;5;220m"),
            "local board project should use the yellow folder icon: {local:?}"
        );
        assert!(
            remote.contains("\u{f048b}")
                && !remote.contains("\u{f07c}")
                && remote.contains("\x1b[38;5;39m\x1b[1m"),
            "remote board project should use the list host icon and color: {remote:?}"
        );
    }

    #[test]
    fn board_project_footer_truncates_branch_before_changes() {
        let app = board_app(Vec::new());
        let footer = board_project_footer(&app, &"x".repeat(100), 123, BOARD_MIN_CARD_WIDTH);
        let rendered = plain(&footer);

        assert!(
            rendered.ends_with("±123"),
            "change count should remain visible after branch truncation: {rendered:?}"
        );
        assert!(rendered.contains('…'));
        assert!(visible_width(&rendered) <= BOARD_MIN_CARD_WIDTH);
    }

    #[test]
    fn board_elements_align_with_the_agents_header() {
        let mut app = board_app(vec![board_agent("working card", AgentState::Working)]);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;

        let (lines, _) = render(&app, 126, 40);
        let rendered = lines.iter().map(|line| plain(line)).collect::<Vec<_>>();

        let left_edge = |line: &str| {
            line.chars()
                .position(|ch| !ch.is_whitespace())
                .unwrap_or(usize::MAX)
        };

        assert_eq!(left_edge(&rendered[0]), 1);
        assert_eq!(left_edge(&rendered[1]), 1);

        let project_line = rendered
            .iter()
            .find(|line| line.contains("project"))
            .expect("project header");
        assert_eq!(left_edge(project_line), 1);

        let card_line = rendered
            .iter()
            .find(|line| line.contains("working card"))
            .expect("board card");
        assert_eq!(left_edge(card_line), 1);
    }
}

#[cfg(test)]
mod agent_icon_tests {
    use super::*;
    use crate::app::{App, HostRuntime, ViewMode};
    use crate::domain::Host;
    use crate::settings::FALLBACK_AGENT_ICON;
    use std::collections::BTreeMap;

    fn app_with_icons(
        icons: bool,
        agent_icons: BTreeMap<String, Option<String>>,
        view_mode: ViewMode,
    ) -> App {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.agents = vec![tests::test_agent("icon card")];
        App::with_settings(vec![runtime], icons, agent_icons, view_mode)
    }

    fn rendered(app: &App) -> String {
        let (lines, _) = render(app, 100, 30);
        lines.join("\n")
    }

    #[test]
    fn configured_agent_icon_is_rendered() {
        let mut icons = BTreeMap::new();
        icons.insert("codex".to_string(), Some("Z".to_string()));
        let app = app_with_icons(true, icons, ViewMode::List);

        assert!(rendered(&app).contains("Z codex"));
    }

    #[test]
    fn missing_agent_icon_uses_robot_fallback() {
        let app = app_with_icons(true, BTreeMap::new(), ViewMode::List);
        let output = rendered(&app);

        assert!(output.contains(FALLBACK_AGENT_ICON));
        assert!(output.contains("codex"));
    }

    #[test]
    fn no_icons_ignores_configured_agent_icon() {
        let mut icons = BTreeMap::new();
        icons.insert("codex".to_string(), Some("Z".to_string()));
        let app = app_with_icons(false, icons, ViewMode::List);
        let output = rendered(&app);

        assert!(output.contains("* codex"));
        assert!(!output.contains("Z codex"));
    }

    #[test]
    fn empty_configured_icon_is_hidden() {
        let mut icons = BTreeMap::new();
        icons.insert("codex".to_string(), Some(String::new()));
        let app = app_with_icons(true, icons, ViewMode::List);
        let output = rendered(&app);

        let card_line = output
            .lines()
            .find(|line| line.contains("codex"))
            .expect("agent card");
        assert!(card_line.contains("Idle"));
        assert!(!card_line.contains(FALLBACK_AGENT_ICON));
    }
}

#[cfg(test)]
mod vertical_overflow_tests {
    use super::*;
    use crate::app::{App, HostRuntime, Key, ViewMode};
    use crate::domain::{Agent, AgentState, Host};

    fn make_agent(id: &str, title: &str, state: AgentState) -> Agent {
        let mut agent = tests::test_agent(title);
        agent.id = id.to_string();
        agent.state = state;
        agent
    }

    fn list_app(count: usize) -> App {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        runtime.agents = (1..=count)
            .map(|idx| {
                make_agent(
                    &format!("a{}", idx),
                    &format!("Agent task {}", idx),
                    AgentState::Working,
                )
            })
            .collect();
        App::new(vec![runtime], false)
    }

    fn board_app(working: usize, done: usize) -> App {
        let mut runtime = HostRuntime::new(Host::local("laptop"));
        runtime.loaded = true;
        for idx in 1..=working {
            runtime.agents.push(make_agent(
                &format!("w{}", idx),
                &format!("Work {}", idx),
                AgentState::Working,
            ));
        }
        for idx in 1..=done {
            runtime.agents.push(make_agent(
                &format!("d{}", idx),
                &format!("Done {}", idx),
                AgentState::Done,
            ));
        }
        let mut app = App::new(vec![runtime], false);
        app.view_mode = ViewMode::Board;
        app.board_lane = BoardLane::Working;
        app
    }

    fn plain_lines(lines: &[String]) -> Vec<String> {
        lines
            .iter()
            .map(|l| super::border_tests::strip_ansi(l))
            .collect()
    }

    #[test]
    fn list_overflow_keeps_full_selected_card_visible_and_shows_indicators() {
        let mut app = list_app(8);
        app.selected = 3;
        let (lines, _) = render(&app, 100, 16);
        let plain = plain_lines(&lines);
        let joined = plain.join("\n");

        assert!(
            joined.contains("Agent task 4"),
            "selected title missing: {joined}"
        );
        assert!(
            joined.contains("↓ 4 more"),
            "bottom overflow indicator should count hidden cards: {joined}"
        );

        let title_idx = plain
            .iter()
            .position(|l| l.contains("Agent task 4"))
            .expect("selected title row");
        assert!(
            plain[title_idx + 1].contains('╰'),
            "bottom border of selected card was clipped: {:?}",
            &plain[title_idx..]
        );

        // Moving up one card keeps smooth scroll without snapping to top
        app.handle_key(Key::Up, "");
        let (lines_up, _) = render(&app, 100, 16);
        let joined_up = plain_lines(&lines_up);
        assert!(joined_up.iter().any(|l| l.contains("Agent task 3")));
    }

    #[test]
    fn board_overflow_keeps_lane_headers_pinned_and_scrolls_columns_independently() {
        let mut app = board_app(6, 6);
        app.selected = 4;
        let (lines, _) = render(&app, 126, 18);
        let plain = plain_lines(&lines);

        assert!(plain[1].contains("Working (6)"));
        assert!(plain[1].contains("Done (6)"));
        assert!(plain[2].contains("===="));

        let joined = plain.join("\n");
        assert!(
            joined.contains("Work 5"),
            "selected board card missing: {joined}"
        );
        assert!(
            joined.contains("Done 1"),
            "inactive Done column should stay at top: {joined}"
        );
        assert!(
            joined.contains("↑ 3"),
            "active lane should count hidden cards above: {joined}"
        );
        assert!(
            joined.contains("↓ 1"),
            "active lane should count hidden cards below: {joined}"
        );
        assert!(
            joined.contains("↓ 4"),
            "inactive Done column should count hidden cards below: {joined}"
        );

        // Scrolling back to the first card resets scroll to 0 with no top indicator
        app.selected = 0;
        let (top_lines, _) = render(&app, 126, 18);
        let top_joined = plain_lines(&top_lines).join("\n");
        assert!(
            !top_joined.contains("↑"),
            "scrolling back to top card should not show top indicator: {top_joined}"
        );
    }

    #[test]
    fn list_and_board_switch_to_compact_single_line_cards_at_extreme_height() {
        let mut app = list_app(6);
        app.selected = 3;
        let (list_lines, _) = render(&app, 100, 8);
        let list_plain = plain_lines(&list_lines);
        let list_joined = list_plain.join("\n");
        assert!(
            list_joined.contains("▸ codex · Agent task 4"),
            "compact list card missing: {list_joined}"
        );
        assert!(
            !list_joined.contains("╭"),
            "compact mode should not draw 4-line boxes: {list_joined}"
        );
        assert!(list_plain.last().unwrap().contains("quit"));

        let mut b_app = board_app(6, 2);
        b_app.selected = 2;
        let (board_lines, _) = render(&b_app, 126, 8);
        let board_plain = plain_lines(&board_lines);
        let board_joined = board_plain.join("\n");
        assert!(
            board_joined.contains("▸ codex · Work 3"),
            "compact board card missing: {board_joined}"
        );
        assert!(
            !board_joined.contains("╭"),
            "compact board mode should not draw 5-line boxes: {board_joined}"
        );
        assert!(board_plain.last().unwrap().contains("quit"));
    }

    #[test]
    fn ultra_tight_height_uses_position_badge_and_compact_search() {
        let mut app = list_app(6);
        app.selected = 3;
        let (lines, _) = render(&app, 100, 6);
        let plain = plain_lines(&lines);
        assert!(
            plain[0].contains("4/6"),
            "ultra-tight list should show position badge: {:?}",
            plain
        );
        assert!(!plain[2..5]
            .iter()
            .any(|l| l.contains("↑") || l.contains("↓")));

        // Compact search at height = 6
        app.handle_key(Key::EnterFilter, "");
        app.handle_key(Key::Text, "Agent");
        let (search_lines, _) = render(&app, 100, 6);
        let search_plain = plain_lines(&search_lines);
        assert_eq!(search_plain.len(), 6);
        assert!(
            search_plain[2].contains("/ Agent"),
            "compact search line missing: {:?}",
            search_plain
        );
        assert!(
            search_plain[5].contains("host"),
            "footer must stay on last line: {:?}",
            search_plain
        );
    }
}
