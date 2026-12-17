use serde::Deserialize;
use std::collections::HashSet;
use std::time::Duration;

pub const EVENT_DEBOUNCE: Duration = Duration::from_millis(150);

#[derive(Debug, Deserialize)]
pub struct EventLine {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub event: Option<String>,
    pub payload: Option<EventPayload>,
}

#[derive(Debug, Deserialize)]
pub struct EventPayload {
    event: Option<InnerEvent>,
}

#[derive(Debug, Deserialize)]
struct InnerEvent {
    #[serde(rename = "type")]
    kind: Option<String>,
    payload: Option<BlockEventPayload>,
}

#[derive(Debug, Deserialize)]
struct BlockEventPayload {
    name: Option<String>,
}

pub fn should_refresh(line: &str) -> bool {
    match serde_json::from_str::<EventLine>(line) {
        Ok(event) => should_refresh_event(&event),
        Err(_) => false,
    }
}

pub fn should_refresh_event(event: &EventLine) -> bool {
    let raw_type = event
        .kind
        .as_deref()
        .filter(|value| !value.is_empty())
        .or(event.event.as_deref())
        .unwrap_or("");
    let event_type = raw_type.to_ascii_lowercase();
    if event_type.is_empty() || event_type.starts_with("client_") {
        return false;
    }
    if event_type != "session_event" {
        return true;
    }
    let Some(inner) = event
        .payload
        .as_ref()
        .and_then(|payload| payload.event.as_ref())
    else {
        return false;
    };
    let inner_type = inner
        .kind
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if inner_type.is_empty() || inner_type.starts_with("client_") {
        return false;
    }
    if inner_type == "block_event" {
        let name = inner
            .payload
            .as_ref()
            .and_then(|payload| payload.name.as_deref())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if ignored_block_events().contains(name.as_str()) {
            return false;
        }
    }
    true
}

pub fn ignored_block_events() -> &'static HashSet<&'static str> {
    static EVENTS: std::sync::OnceLock<HashSet<&'static str>> = std::sync::OnceLock::new();
    EVENTS.get_or_init(|| {
        HashSet::from([
            "size_changed",
            "selection_copied",
            "clipboard_written",
            "ports_changed",
            "url_clicked",
            "bell",
            "title_changed",
            "modes_changed",
        ])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_event_streams_without_value_parsing() {
        assert!(should_refresh(
            r#"{"type":"block_event","payload":{"name":"output_changed"}}"#
        ));
        assert!(!should_refresh(r#"{"type":"client_joined"}"#));
        assert!(!should_refresh(
            r#"{"type":"session_event","payload":{"event":{"type":"client_connected"}}}"#
        ));
        assert!(!should_refresh(
            r#"{"type":"session_event","payload":{"event":{"type":"block_event","payload":{"name":"title_changed"}}}}"#
        ));
        assert!(should_refresh(
            r#"{"type":"session_event","payload":{"event":{"type":"block_event","payload":{"name":"program_status_changed"}}}}"#
        ));
    }
}
