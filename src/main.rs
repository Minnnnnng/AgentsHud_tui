use rex_agents_tui::app::{App, HostRuntime, Key, ViewMode};
use rex_agents_tui::cli::RexCli;
use rex_agents_tui::domain::{Agent, Host};
use rex_agents_tui::input::InputParser;
use rex_agents_tui::ipc::DirectIpc;
use rex_agents_tui::layout::render;
use rex_agents_tui::metadata::{AgyCache, ComputerName, GitCache};
use rex_agents_tui::resolve::resolve_agents;
use rex_agents_tui::runtime::{
    install_resize_handler, stdin_fd, take_resize, Reactor, ReactorEvent,
};
use rex_agents_tui::settings::{load_settings, DefaultView};
use rex_agents_tui::terminal::{encode_frame_diff, Terminal};
use std::collections::BTreeMap;
use std::io::Read;
use std::process::Command;
use std::time::{Duration, Instant};

struct Args {
    no_remote: bool,
    interval: Duration,
    no_icons: bool,
    no_events: bool,
    cli_only: bool,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{}", error);
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let settings = load_settings(None)?;
    let local_label = local_host_label();
    let mut git = GitCache::default();
    let mut agy = AgyCache::default();
    let mut computer_name = ComputerName::default();
    let cli = RexCli::locate();
    let mut direct_ipc = if args.cli_only {
        None
    } else {
        DirectIpc::connect(None).ok()
    };

    let mut hosts = vec![Host::local(local_label.clone())];
    if !args.no_remote {
        if let Some(cli) = &cli {
            if let Ok(discovered) = cli.hosts(&local_label) {
                hosts = discovered;
            }
        }
    }
    let runtimes = hosts.into_iter().map(HostRuntime::new).collect::<Vec<_>>();
    let default_view = match settings.default_view {
        DefaultView::List => ViewMode::List,
        DefaultView::Board => ViewMode::Board,
    };
    let agent_icons = if args.no_icons {
        BTreeMap::new()
    } else {
        settings.agent_icons
    };
    let mut app = App::with_settings(runtimes, !args.no_icons, agent_icons, default_view);
    let whitelist = settings.agents;

    collect_initial(
        &mut app,
        &mut direct_ipc,
        cli.as_ref(),
        &whitelist,
        &mut git,
        &mut agy,
    )?;
    if let Some(ipc) = direct_ipc.as_mut() {
        ipc.set_nonblocking(true)
            .map_err(|error| error.to_string())?;
    }

    let mut terminal = Terminal::new().map_err(|error| error.to_string())?;
    let mut reactor = Reactor::new()?;
    reactor.register_read(stdin_fd())?;
    install_resize_handler()?;
    let ipc_fd = if args.no_events {
        None
    } else {
        direct_ipc.as_ref().map(|ipc| ipc.as_raw_fd())
    };
    if let Some(fd) = ipc_fd {
        reactor.register_read(fd)?;
    }

    let mut size = terminal.size();
    let mut parser = InputParser::new();
    let mut previous = Vec::<String>::new();
    let mut frame_buf = Vec::<u8>::with_capacity(8192);
    let mut next_refresh = Instant::now() + args.interval;
    let mut event_debounce = None::<Instant>;
    let mut spinner_next = None::<Instant>;
    let mut search_empty_next = None::<Instant>;
    let mut force_refresh = false;

    if app.take_dirty() {
        let _ = app.take_force_repaint();
        draw(
            &mut terminal,
            &app,
            size,
            &mut previous,
            &mut frame_buf,
            true,
        )?;
    }

    loop {
        let mut deadline = Some(next_refresh);
        if let Some(deadline_value) = event_debounce {
            deadline = deadline.map(|value| value.min(deadline_value));
        }
        if let Some(deadline_value) = spinner_next {
            deadline = deadline.map(|value| value.min(deadline_value));
        }
        if let Some(deadline_value) = search_empty_next {
            deadline = deadline.map(|value| value.min(deadline_value));
        }
        if let Some(deadline_value) = app.notice_until {
            deadline = deadline.map(|value| value.min(deadline_value));
        }
        let events = reactor.wait(deadline)?;
        for event in events.iter().copied() {
            match event {
                ReactorEvent::Read(fd) if fd == stdin_fd() => {
                    let mut bytes = [0; 1024];
                    let read = std::io::stdin()
                        .read(&mut bytes)
                        .map_err(|error| format!("read stdin: {}", error))?;
                    if read == 0 {
                        app.quit = true;
                        continue;
                    }
                    for (key, text) in parser.feed(&bytes[..read], app.search_input_focused()) {
                        if key == Key::Confirm && app.should_jump_on_confirm() {
                            if let Some(agent) = app.selected_agent() {
                                let notice = jump(
                                    agent,
                                    direct_ipc.as_mut(),
                                    cli.as_ref(),
                                    &mut computer_name,
                                    local_label.clone(),
                                );
                                app.set_notice(
                                    &notice,
                                    notice.starts_with("Enable") || notice.starts_with("Could"),
                                    Some(6),
                                );
                            }
                            continue;
                        }
                        if key == Key::Refresh {
                            force_refresh = true;
                        }
                        app.handle_key(key, &text);
                    }
                }
                ReactorEvent::Read(fd) if Some(fd) == ipc_fd && !args.no_events => {
                    let Some(ipc) = direct_ipc.as_mut() else {
                        continue;
                    };
                    loop {
                        match ipc.try_next_refresh_event() {
                            Ok(true) => {
                                event_debounce =
                                    Some(Instant::now() + rex_agents_tui::events::EVENT_DEBOUNCE);
                            }
                            Ok(false) => break,
                            Err(error) => {
                                app.set_notice(&error.to_string(), true, Some(6));
                                direct_ipc = None;
                                break;
                            }
                        }
                    }
                }
                ReactorEvent::Read(fd) if Some(fd) == ipc_fd => {}
                ReactorEvent::Closed(fd) if Some(fd) == ipc_fd => {
                    direct_ipc = None;
                    app.set_notice("Rex connection lost; using interval refresh", true, Some(6));
                }
                _ => {}
            }
        }

        if take_resize() {
            size = terminal.size();
            previous.clear();
            app.dirty = true;
        }
        let now = Instant::now();
        if force_refresh || now >= next_refresh {
            refresh_all(
                &mut app,
                &mut direct_ipc,
                cli.as_ref(),
                &whitelist,
                &mut git,
                &mut agy,
            );
            force_refresh = false;
            next_refresh = Instant::now() + args.interval;
        }
        if event_debounce.is_some_and(|deadline_value| now >= deadline_value) {
            event_debounce = None;
            if direct_ipc.is_some() {
                refresh_local(&mut app, &mut direct_ipc, &whitelist, &mut git, &mut agy);
            }
        }
        if spinner_next.is_some_and(|deadline_value| now >= deadline_value) {
            app.advance_spinner();
            spinner_next = if app.has_working() {
                Some(Instant::now() + Duration::from_millis(100))
            } else {
                None
            };
        }
        if app.search_has_no_results() {
            if search_empty_next.is_none() {
                app.shuffle_search_empty_joke();
                search_empty_next = Some(now + Duration::from_millis(500));
            } else if now >= search_empty_next.unwrap() {
                app.advance_search_empty_animation();
                search_empty_next = Some(now + Duration::from_millis(500));
            }
        } else {
            search_empty_next = None;
            app.reset_search_empty_animation();
        }
        if !app.has_working() {
            spinner_next = None;
        } else if spinner_next.is_none() {
            spinner_next = Some(Instant::now() + Duration::from_millis(100));
        }
        if let Some(deadline_value) = app.notice_until {
            if now >= deadline_value {
                let seq = app.notice_seq;
                app.clear_notice(seq);
            }
        }
        if app.quit {
            break;
        }
        if app.take_dirty() {
            let force = app.take_force_repaint();
            draw(
                &mut terminal,
                &app,
                size,
                &mut previous,
                &mut frame_buf,
                force,
            )?;
        }
    }
    Ok(())
}

fn collect_initial(
    app: &mut App,
    direct_ipc: &mut Option<DirectIpc>,
    cli: Option<&RexCli>,
    whitelist: &BTreeMap<String, String>,
    git: &mut GitCache,
    agy: &mut AgyCache,
) -> Result<(), String> {
    refresh_all(app, direct_ipc, cli, whitelist, git, agy);
    Ok(())
}

fn refresh_all(
    app: &mut App,
    direct_ipc: &mut Option<DirectIpc>,
    cli: Option<&RexCli>,
    whitelist: &BTreeMap<String, String>,
    git: &mut GitCache,
    agy: &mut AgyCache,
) {
    for idx in 0..app.hosts.len() {
        let Some(runtime) = app.hosts.get(idx) else {
            continue;
        };
        let host_id = runtime.host.id.clone();
        let result = if runtime.host.local {
            match direct_ipc.as_mut() {
                Some(ipc) => collect_direct(ipc, &runtime.host, whitelist, git, agy),
                None => collect_cli(cli, &runtime.host, 4, whitelist, git, agy),
            }
        } else {
            let timeout = if runtime.cold { 15 } else { 6 };
            collect_cli(cli, &runtime.host, timeout, whitelist, git, agy)
        };
        match result {
            Ok(agents) => app.update_agents(&host_id, agents, None),
            Err(error) => app.update_agents(&host_id, Vec::new(), Some(error)),
        }
    }
}

fn refresh_local(
    app: &mut App,
    direct_ipc: &mut Option<DirectIpc>,
    whitelist: &BTreeMap<String, String>,
    git: &mut GitCache,
    agy: &mut AgyCache,
) {
    let Some(idx) = app.hosts.iter().position(|runtime| runtime.host.local) else {
        return;
    };
    let host_id = app.hosts[idx].host.id.clone();
    let Some(ipc) = direct_ipc.as_mut() else {
        return;
    };
    let result = {
        let host = &app.hosts[idx].host;
        collect_direct(ipc, host, whitelist, git, agy)
    };
    match result {
        Ok(agents) => app.update_agents(&host_id, agents, None),
        Err(error) => app.update_agents(&host_id, Vec::new(), Some(error.to_string())),
    }
}

fn collect_direct(
    ipc: &mut DirectIpc,
    host: &Host,
    whitelist: &BTreeMap<String, String>,
    git: &mut GitCache,
    agy: &mut AgyCache,
) -> Result<Vec<Agent>, String> {
    let output = ipc.collect().map_err(|error| error.to_string())?;
    Ok(resolve_agents(&output, host, Some(whitelist), git, agy))
}

fn collect_cli(
    cli: Option<&RexCli>,
    host: &Host,
    timeout_secs: u64,
    whitelist: &BTreeMap<String, String>,
    git: &mut GitCache,
    agy: &mut AgyCache,
) -> Result<Vec<Agent>, String> {
    let Some(cli) = cli else {
        return Err("rex CLI not found".into());
    };
    let output = cli.collect(host, timeout_secs)?;
    Ok(resolve_agents(&output, host, Some(whitelist), git, agy))
}

fn jump(
    agent: &Agent,
    direct_ipc: Option<&mut DirectIpc>,
    cli: Option<&RexCli>,
    computer_name: &mut ComputerName,
    local_label: String,
) -> String {
    let focus_result = if agent.local {
        match direct_ipc {
            Some(ipc) => ipc
                .focus_block(&agent.session_id, &agent.block_id)
                .map_err(|error| error.to_string()),
            None => focus_block_cli(cli, agent),
        }
    } else {
        focus_block_cli(cli, agent)
    };
    if let Err(error) = focus_result {
        return format!("Could not focus pane: {}", error);
    }
    if cfg!(target_os = "macos") {
        let _ = Command::new("open").arg("-a").arg("Rex").output();
    }
    let Some(cli) = cli else {
        return String::new();
    };
    let local_name = computer_name.get(local_label);
    let server = if agent.local {
        None
    } else {
        Some(agent.host_id.as_str())
    };
    let Some(client_id) = cli.resolve_mac_client(server, &local_name, !agent.local, 8) else {
        return String::new();
    };
    match cli.select_session(server, &client_id, &agent.session_id, &agent.window_id, 8) {
        Ok(()) => String::new(),
        Err(error) => error,
    }
}

fn focus_block_cli(cli: Option<&RexCli>, agent: &Agent) -> Result<(), String> {
    let Some(cli) = cli else {
        return Err("rex CLI not found".into());
    };
    let payload =
        serde_json::json!({"session_id": agent.session_id, "block_id": agent.block_id}).to_string();
    let mut command = Command::new(&cli.bin);
    command.arg("--timeout").arg("8s");
    if agent.host_id != "local" {
        command.arg("-S").arg(&agent.host_id);
    }
    command
        .arg("api")
        .arg("call")
        .arg("session.focus_block")
        .arg(payload);
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn draw(
    terminal: &mut Terminal,
    app: &App,
    size: (usize, usize),
    previous: &mut Vec<String>,
    output: &mut Vec<u8>,
    force: bool,
) -> Result<(), String> {
    let (lines, _) = render(app, size.0, size.1);
    encode_frame_diff(previous, &lines, force, output);
    *previous = lines;
    if output.is_empty() {
        return Ok(());
    }
    terminal
        .write(output)
        .map_err(|error| format!("write terminal: {}", error))?;
    terminal
        .flush()
        .map_err(|error| format!("flush terminal: {}", error))?;
    Ok(())
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        no_remote: false,
        interval: Duration::from_secs(5),
        no_icons: false,
        no_events: false,
        cli_only: false,
    };
    let mut values = std::env::args().skip(1);
    while let Some(arg) = values.next() {
        match arg.as_str() {
            "--no-remote" => args.no_remote = true,
            "--no-icons" => args.no_icons = true,
            "--no-events" => args.no_events = true,
            "--cli-only" => args.cli_only = true,
            "--interval" => {
                let Some(value) = values.next() else {
                    return Err("--interval requires a duration".into());
                };
                args.interval = parse_duration(&value)?;
            }
            _ => return Err(format!("unknown argument {}", arg)),
        }
    }
    Ok(args)
}

fn parse_duration(value: &str) -> Result<Duration, String> {
    if let Some(value) = value.strip_suffix("ms") {
        let millis: u64 = value
            .parse()
            .map_err(|_| format!("invalid duration {}", value))?;
        Ok(Duration::from_millis(millis))
    } else if let Some(value) = value.strip_suffix('s') {
        let seconds: u64 = value
            .parse()
            .map_err(|_| format!("invalid duration {}", value))?;
        Ok(Duration::from_secs(seconds))
    } else {
        Err(format!("invalid duration {}", value))
    }
}

fn local_host_label() -> String {
    let mut buffer = [0u8; 256];
    let result =
        unsafe { libc::gethostname(buffer.as_mut_ptr() as *mut libc::c_char, buffer.len()) };
    if result != 0 {
        return "local".into();
    }
    let end = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    let mut name = String::from_utf8_lossy(&buffer[..end]).trim().to_string();
    if let Some(stripped) = name.strip_suffix(".local") {
        name = stripped.to_string();
    }
    if name.is_empty() {
        "local".into()
    } else {
        name
    }
}
