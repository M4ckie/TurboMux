pub mod hooks;
pub mod socket;

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum ClaudeActivity {
    Init,
    Thinking,
    Tool(String),
    Waiting,
    Done,
    AgentDone,
}

pub struct ClaudeActivityEntry {
    pub activity: ClaudeActivity,
    pub last_updated: std::time::Instant,
}

#[derive(Debug, Clone, Default)]
pub struct ClaudeMetrics {
    pub model: Option<String>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_creation_tokens: u64,
    pub context_length: u64,
    pub crew_member: Option<String>,
    pub session_start: Option<SystemTime>,
}

impl ClaudeMetrics {
    #[allow(dead_code)]
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }

    pub fn context_percent(&self) -> f64 {
        if self.context_length == 0 {
            return 0.0;
        }
        (self.input_tokens as f64 / self.context_length as f64) * 100.0
    }
}

const CREW_SUBAGENT_TYPES: &[&str] = &["planner", "fixer", "cleaner", "ghost", "librarian"];

pub fn find_latest_transcript() -> Option<std::path::PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let sessions_dir = std::path::Path::new(&home).join(".claude").join("sessions");
    if !sessions_dir.exists() { return None; }

    // Find most recently modified transcript in sessions/
    let mut latest: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
    if let Ok(entries) = std::fs::read_dir(&sessions_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let transcript = path.join("transcript.jsonl");
                if transcript.exists() {
                    if let Ok(meta) = transcript.metadata() {
                        if let Ok(modified) = meta.modified() {
                            if latest.as_ref().map_or(true, |(t, _)| modified > *t) {
                                latest = Some((modified, transcript));
                            }
                        }
                    }
                }
            }
        }
    }
    latest.map(|(_, p)| p)
}

pub fn start_poller(
    pane_id: crate::pty::PaneId,
    event_tx: crossbeam_channel::Sender<crate::event::AppEvent>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));

            if let Some(path) = find_latest_transcript() {
                if let Ok(metrics) = parse_transcript(&path) {
                    if event_tx.send(crate::event::AppEvent::ClaudeStatus {
                        pane_id,
                        metrics,
                    }).is_err() {
                        break; // Channel closed, app is shutting down
                    }
                }
            }
        }
    })
}

pub fn parse_transcript(path: &Path) -> Result<ClaudeMetrics, Box<dyn std::error::Error>> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);

    let mut metrics = ClaudeMetrics::default();
    let mut first_entry = true;

    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let entry: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };

        // Skip sidechain entries
        if entry.get("isSidechain").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }

        // Capture session_start from the first non-sidechain entry
        if first_entry {
            first_entry = false;
            if let Some(ts_str) = entry.get("timestamp").and_then(|v| v.as_str()) {
                if let Ok(st) = parse_iso8601(ts_str) {
                    metrics.session_start = Some(st);
                }
            }
        }

        // Accumulate token counts from message.usage
        if let Some(usage) = entry.pointer("/message/usage") {
            if let Some(n) = usage.get("input_tokens").and_then(|v| v.as_u64()) {
                metrics.input_tokens += n;
            }
            if let Some(n) = usage.get("output_tokens").and_then(|v| v.as_u64()) {
                metrics.output_tokens += n;
            }
            if let Some(n) = usage.get("cache_read_input_tokens").and_then(|v| v.as_u64()) {
                metrics.cache_read_tokens += n;
            }
            if let Some(n) = usage.get("cache_creation_input_tokens").and_then(|v| v.as_u64()) {
                metrics.cache_creation_tokens += n;
            }
        }

        // Track the most recent model name
        if let Some(model) = entry.pointer("/message/model").and_then(|v| v.as_str()) {
            metrics.model = Some(model.to_string());
        }

        // Scan content blocks for tool_use Agent calls with crew subagent_type
        if let Some(content) = entry.pointer("/message/content").and_then(|v| v.as_array()) {
            for block in content {
                if block.get("type").and_then(|v| v.as_str()) != Some("tool_use") {
                    continue;
                }
                if block.get("name").and_then(|v| v.as_str()) != Some("Agent") {
                    continue;
                }
                if let Some(subagent_type) =
                    block.pointer("/input/subagent_type").and_then(|v| v.as_str())
                {
                    if CREW_SUBAGENT_TYPES.contains(&subagent_type) {
                        metrics.crew_member = Some(subagent_type.to_string());
                    }
                }
            }
        }
    }

    Ok(metrics)
}

/// Parse an ISO 8601 / RFC 3339 timestamp string into a SystemTime.
/// Handles the common `2026-03-27T10:00:00Z` form only — exotic offsets are
/// treated as UTC for simplicity.
fn parse_iso8601(s: &str) -> Result<SystemTime, Box<dyn std::error::Error>> {
    // Minimal hand-rolled parser: "YYYY-MM-DDTHH:MM:SSZ" or with fractional seconds.
    // We only need seconds-level precision for the session_start display field.
    let s = s.trim_end_matches('Z').split('+').next().unwrap_or(s);
    // Drop fractional seconds if present
    let s = if let Some(dot_pos) = s.find('.') {
        &s[..dot_pos]
    } else {
        s
    };

    // Expected: "YYYY-MM-DDTHH:MM:SS"
    let parts: Vec<&str> = s.splitn(2, 'T').collect();
    if parts.len() != 2 {
        return Err(format!("cannot parse timestamp: {}", s).into());
    }
    let date_parts: Vec<u64> = parts[0]
        .split('-')
        .map(|p| p.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()?;
    let time_parts: Vec<u64> = parts[1]
        .split(':')
        .map(|p| p.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()?;

    if date_parts.len() != 3 || time_parts.len() != 3 {
        return Err(format!("malformed timestamp: {}", s).into());
    }

    let year = date_parts[0];
    let month = date_parts[1];
    let day = date_parts[2];
    let hour = time_parts[0];
    let min = time_parts[1];
    let sec = time_parts[2];

    // Days since Unix epoch (1970-01-01) — good enough for session display.
    let epoch_days = days_since_epoch(year, month, day)?;
    let epoch_secs =
        epoch_days * 86400 + hour * 3600 + min * 60 + sec;

    Ok(UNIX_EPOCH + Duration::from_secs(epoch_secs))
}

/// Compute days since 1970-01-01 for a given (year, month, day).
fn days_since_epoch(year: u64, month: u64, day: u64) -> Result<u64, Box<dyn std::error::Error>> {
    if month < 1 || month > 12 || day < 1 || day > 31 {
        return Err(format!("invalid date {}-{}-{}", year, month, day).into());
    }

    // Days in each month (non-leap year)
    const DAYS_IN_MONTH: [u64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

    let is_leap = |y: u64| (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);

    let mut days: u64 = 0;

    // Count full years from 1970 to year-1
    for y in 1970..year {
        days += if is_leap(y) { 366 } else { 365 };
    }

    // Count full months in the current year
    for m in 1..month {
        let idx = (m - 1) as usize;
        days += DAYS_IN_MONTH[idx];
        if m == 2 && is_leap(year) {
            days += 1;
        }
    }

    days += day - 1;
    Ok(days)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn write_temp(lines: &[&str]) -> NamedTempFile {
        let mut f = NamedTempFile::new().expect("tempfile");
        for line in lines {
            writeln!(f, "{}", line).expect("write");
        }
        f
    }

    #[test]
    fn empty_file_returns_default_metrics() {
        let f = write_temp(&[]);
        let m = parse_transcript(f.path()).expect("parse");
        assert_eq!(m.input_tokens, 0);
        assert_eq!(m.output_tokens, 0);
        assert_eq!(m.cache_read_tokens, 0);
        assert_eq!(m.cache_creation_tokens, 0);
        assert!(m.model.is_none());
        assert!(m.session_start.is_none());
    }

    #[test]
    fn single_valid_entry_extracts_tokens() {
        let line = r#"{"timestamp":"2026-03-27T10:00:00Z","message":{"model":"claude-opus-4","usage":{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":20,"cache_creation_input_tokens":10},"content":[]}}"#;
        let f = write_temp(&[line]);
        let m = parse_transcript(f.path()).expect("parse");
        assert_eq!(m.input_tokens, 100);
        assert_eq!(m.output_tokens, 50);
        assert_eq!(m.cache_read_tokens, 20);
        assert_eq!(m.cache_creation_tokens, 10);
        assert_eq!(m.model.as_deref(), Some("claude-opus-4"));
        assert!(m.session_start.is_some());
    }

    #[test]
    fn multiple_entries_accumulate_tokens() {
        let line1 = r#"{"timestamp":"2026-03-27T10:00:00Z","message":{"usage":{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[]}}"#;
        let line2 = r#"{"timestamp":"2026-03-27T10:01:00Z","message":{"usage":{"input_tokens":200,"output_tokens":75,"cache_read_input_tokens":5,"cache_creation_input_tokens":3},"content":[]}}"#;
        let f = write_temp(&[line1, line2]);
        let m = parse_transcript(f.path()).expect("parse");
        assert_eq!(m.input_tokens, 300);
        assert_eq!(m.output_tokens, 125);
        assert_eq!(m.cache_read_tokens, 5);
        assert_eq!(m.cache_creation_tokens, 3);
    }

    #[test]
    fn malformed_line_is_skipped_without_error() {
        let valid = r#"{"timestamp":"2026-03-27T10:00:00Z","message":{"usage":{"input_tokens":42,"output_tokens":7,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[]}}"#;
        let f = write_temp(&["{not valid json{{", valid, "also bad"]);
        let m = parse_transcript(f.path()).expect("parse");
        assert_eq!(m.input_tokens, 42);
        assert_eq!(m.output_tokens, 7);
    }

    #[test]
    fn sidechain_entries_are_excluded() {
        let sidechain = r#"{"isSidechain":true,"timestamp":"2026-03-27T10:00:00Z","message":{"usage":{"input_tokens":999,"output_tokens":999,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[]}}"#;
        let normal = r#"{"timestamp":"2026-03-27T10:01:00Z","message":{"usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[]}}"#;
        let f = write_temp(&[sidechain, normal]);
        let m = parse_transcript(f.path()).expect("parse");
        assert_eq!(m.input_tokens, 10);
        assert_eq!(m.output_tokens, 5);
    }

    #[test]
    fn sidechain_false_is_not_excluded() {
        let entry = r#"{"isSidechain":false,"timestamp":"2026-03-27T10:00:00Z","message":{"usage":{"input_tokens":8,"output_tokens":4,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[]}}"#;
        let f = write_temp(&[entry]);
        let m = parse_transcript(f.path()).expect("parse");
        assert_eq!(m.input_tokens, 8);
    }

    #[test]
    fn total_tokens_sums_input_and_output() {
        let m = ClaudeMetrics {
            input_tokens: 300,
            output_tokens: 125,
            ..Default::default()
        };
        assert_eq!(m.total_tokens(), 425);
    }

    #[test]
    fn context_percent_zero_when_context_length_zero() {
        let m = ClaudeMetrics {
            input_tokens: 100,
            context_length: 0,
            ..Default::default()
        };
        assert_eq!(m.context_percent(), 0.0);
    }

    #[test]
    fn context_percent_computes_correctly() {
        let m = ClaudeMetrics {
            input_tokens: 500,
            context_length: 2000,
            ..Default::default()
        };
        let pct = m.context_percent();
        assert!((pct - 25.0).abs() < f64::EPSILON, "expected 25.0, got {}", pct);
    }

    #[test]
    fn crew_member_extracted_from_agent_tool_use() {
        let line = r#"{"timestamp":"2026-03-27T10:00:00Z","message":{"usage":{"input_tokens":1,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[{"type":"tool_use","name":"Agent","input":{"subagent_type":"fixer"}}]}}"#;
        let f = write_temp(&[line]);
        let m = parse_transcript(f.path()).expect("parse");
        assert_eq!(m.crew_member.as_deref(), Some("fixer"));
    }

    #[test]
    fn crew_member_not_set_for_unknown_subagent_type() {
        let line = r#"{"timestamp":"2026-03-27T10:00:00Z","message":{"usage":{"input_tokens":1,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[{"type":"tool_use","name":"Agent","input":{"subagent_type":"unknown_role"}}]}}"#;
        let f = write_temp(&[line]);
        let m = parse_transcript(f.path()).expect("parse");
        assert!(m.crew_member.is_none());
    }

    #[test]
    fn model_reflects_most_recent_entry() {
        let line1 = r#"{"timestamp":"2026-03-27T10:00:00Z","message":{"model":"claude-3-5-sonnet","usage":{"input_tokens":1,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[]}}"#;
        let line2 = r#"{"timestamp":"2026-03-27T10:01:00Z","message":{"model":"claude-opus-4","usage":{"input_tokens":1,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[]}}"#;
        let f = write_temp(&[line1, line2]);
        let m = parse_transcript(f.path()).expect("parse");
        assert_eq!(m.model.as_deref(), Some("claude-opus-4"));
    }

    #[test]
    fn claude_activity_variants_construct_and_compare() {
        assert_eq!(ClaudeActivity::Init, ClaudeActivity::Init);
        assert_eq!(ClaudeActivity::Thinking, ClaudeActivity::Thinking);
        assert_eq!(ClaudeActivity::Tool("Bash".to_string()), ClaudeActivity::Tool("Bash".to_string()));
        assert_ne!(ClaudeActivity::Tool("Bash".to_string()), ClaudeActivity::Tool("Edit".to_string()));
        assert_eq!(ClaudeActivity::Waiting, ClaudeActivity::Waiting);
        assert_eq!(ClaudeActivity::Done, ClaudeActivity::Done);
        assert_eq!(ClaudeActivity::AgentDone, ClaudeActivity::AgentDone);
        assert_ne!(ClaudeActivity::Thinking, ClaudeActivity::Done);
    }

    #[test]
    fn claude_activity_entry_tracks_timestamp() {
        let entry = ClaudeActivityEntry {
            activity: ClaudeActivity::Thinking,
            last_updated: std::time::Instant::now(),
        };
        assert_eq!(entry.activity, ClaudeActivity::Thinking);
        // last_updated should be very recent
        assert!(entry.last_updated.elapsed().as_secs() < 1);
    }

    #[test]
    fn session_start_comes_from_first_non_sidechain_entry() {
        let sidechain = r#"{"isSidechain":true,"timestamp":"2020-01-01T00:00:00Z","message":{"usage":{"input_tokens":0,"output_tokens":0,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[]}}"#;
        let normal = r#"{"timestamp":"2026-03-27T10:00:00Z","message":{"usage":{"input_tokens":1,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},"content":[]}}"#;
        let f = write_temp(&[sidechain, normal]);
        let m = parse_transcript(f.path()).expect("parse");
        // session_start should correspond to 2026-03-27, not 2020-01-01
        let secs = m
            .session_start
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        // 2026-03-27T10:00:00Z == 1774605600
        assert_eq!(secs, 1774605600);
    }
}
