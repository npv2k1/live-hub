use crate::error::AppError;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    collections::VecDeque,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager as _};
use tauri_specta::Event;

const MAX_SESSIONS: usize = 10;
const MAX_ENTRIES_PER_SESSION: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum LogDirection {
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Ok,
    Warn,
    Err,
}

#[derive(Clone, Debug, Deserialize, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct RequestLogEntry {
    pub id: u32,
    pub session_id: String,
    pub timestamp_ms: String,
    pub direction: LogDirection,
    pub kind: String,
    pub summary: String,
    pub bytes: u32,
    pub latency_ms: Option<u32>,
    pub level: LogLevel,
    pub payload_json: String,
}

#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LogSessionSummary {
    pub session_id: String,
    pub label: String,
    pub model: String,
    pub started_at: String,
    pub active: bool,
    pub total_events: u32,
    pub bytes_up: u32,
    pub bytes_down: u32,
    pub error_count: u32,
    pub reconnect_count: u32,
    pub avg_latency_ms: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RequestLogSnapshot {
    pub sessions: Vec<LogSessionSummary>,
    pub entries: Vec<RequestLogEntry>,
}

pub struct NewLogEntry {
    pub session_id: String,
    pub direction: LogDirection,
    pub kind: &'static str,
    pub summary: String,
    pub bytes: u32,
    pub latency_ms: Option<u32>,
    pub level: LogLevel,
    pub payload_json: String,
}

struct SessionBucket {
    summary: LogSessionSummary,
    latency_sum: u64,
    latency_count: u64,
    entries: VecDeque<RequestLogEntry>,
}

#[derive(Default)]
struct StoreInner {
    next_id: u32,
    sessions: VecDeque<SessionBucket>,
}

#[derive(Default)]
pub struct RequestLogs {
    inner: Mutex<StoreInner>,
}

pub fn now_ms_string() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().to_string())
        .unwrap_or_else(|_| "0".into())
}

pub fn directory(app: &AppHandle) -> Result<PathBuf, AppError> {
    app.path()
        .app_local_data_dir()
        .map(|p| p.join("logs"))
        .map_err(|_| AppError::Notes)
}

fn safe_session_file_id(session_id: Option<&str>) -> Result<String, AppError> {
    let Some(id) = session_id.filter(|s| !s.is_empty()) else {
        return Ok("all".into());
    };
    if id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(AppError::Notes);
    }
    Ok(id.to_owned())
}

impl RequestLogs {
    pub fn start_session(&self, session_id: &str, label: &str, model: &str, started_at: &str) {
        let Ok(mut store) = self.inner.lock() else {
            return;
        };
        store
            .sessions
            .retain(|bucket| bucket.summary.session_id != session_id);
        while store.sessions.len() >= MAX_SESSIONS {
            store.sessions.pop_back();
        }
        store.sessions.push_front(SessionBucket {
            summary: LogSessionSummary {
                session_id: session_id.to_owned(),
                label: label.to_owned(),
                model: model.to_owned(),
                started_at: started_at.to_owned(),
                active: true,
                total_events: 0,
                bytes_up: 0,
                bytes_down: 0,
                error_count: 0,
                reconnect_count: 0,
                avg_latency_ms: None,
            },
            latency_sum: 0,
            latency_count: 0,
            entries: VecDeque::with_capacity(64),
        });
    }

    pub fn end_session(&self, session_id: &str) {
        if let Ok(mut store) = self.inner.lock() {
            if let Some(bucket) = store
                .sessions
                .iter_mut()
                .find(|b| b.summary.session_id == session_id)
            {
                bucket.summary.active = false;
            }
        }
    }

    pub fn record_reconnect(&self, session_id: &str) {
        if let Ok(mut store) = self.inner.lock() {
            if let Some(bucket) = store
                .sessions
                .iter_mut()
                .find(|b| b.summary.session_id == session_id)
            {
                bucket.summary.reconnect_count = bucket.summary.reconnect_count.saturating_add(1);
            }
        }
    }

    fn insert(&self, new_entry: NewLogEntry) -> Option<RequestLogEntry> {
        let mut store = self.inner.lock().ok()?;
        store.next_id = store.next_id.wrapping_add(1).max(1);
        let entry = RequestLogEntry {
            id: store.next_id,
            session_id: new_entry.session_id,
            timestamp_ms: now_ms_string(),
            direction: new_entry.direction,
            kind: new_entry.kind.to_owned(),
            summary: new_entry.summary,
            bytes: new_entry.bytes,
            latency_ms: new_entry.latency_ms,
            level: new_entry.level,
            payload_json: new_entry.payload_json,
        };
        let bucket = store
            .sessions
            .iter_mut()
            .find(|b| b.summary.session_id == entry.session_id)?;
        bucket.summary.total_events = bucket.summary.total_events.saturating_add(1);
        match entry.direction {
            LogDirection::Up => {
                bucket.summary.bytes_up = bucket.summary.bytes_up.saturating_add(entry.bytes);
            }
            LogDirection::Down => {
                bucket.summary.bytes_down = bucket.summary.bytes_down.saturating_add(entry.bytes);
            }
        }
        if entry.level == LogLevel::Err {
            bucket.summary.error_count = bucket.summary.error_count.saturating_add(1);
        }
        if let Some(lat) = entry.latency_ms {
            bucket.latency_sum = bucket.latency_sum.saturating_add(u64::from(lat));
            bucket.latency_count = bucket.latency_count.saturating_add(1);
            bucket.summary.avg_latency_ms =
                Some((bucket.latency_sum / bucket.latency_count).min(u64::from(u32::MAX)) as u32);
        }
        while bucket.entries.len() >= MAX_ENTRIES_PER_SESSION {
            bucket.entries.pop_front();
        }
        bucket.entries.push_back(entry.clone());
        Some(entry)
    }

    pub fn push(&self, app: &AppHandle, new_entry: NewLogEntry) {
        if let Some(entry) = self.insert(new_entry) {
            if entry.emit(app).is_err() {
                tracing::debug!("Could not emit request log entry");
            }
        }
    }

    pub fn snapshot(&self, session_id: Option<&str>) -> RequestLogSnapshot {
        let Ok(store) = self.inner.lock() else {
            return RequestLogSnapshot {
                sessions: vec![],
                entries: vec![],
            };
        };
        let sessions: Vec<LogSessionSummary> =
            store.sessions.iter().map(|b| b.summary.clone()).collect();
        let target_id = session_id.or_else(|| sessions.first().map(|s| s.session_id.as_str()));
        let entries = target_id
            .and_then(|id| {
                store
                    .sessions
                    .iter()
                    .find(|b| b.summary.session_id == id)
                    .map(|b| b.entries.iter().cloned().collect())
            })
            .unwrap_or_default();
        RequestLogSnapshot { sessions, entries }
    }

    pub fn clear(&self, session_id: Option<&str>) {
        if let Ok(mut store) = self.inner.lock() {
            if let Some(id) = session_id {
                if let Some(bucket) = store
                    .sessions
                    .iter_mut()
                    .find(|b| b.summary.session_id == id)
                {
                    bucket.entries.clear();
                    bucket.summary.total_events = 0;
                    bucket.summary.bytes_up = 0;
                    bucket.summary.bytes_down = 0;
                    bucket.summary.error_count = 0;
                    bucket.summary.avg_latency_ms = None;
                    bucket.latency_sum = 0;
                    bucket.latency_count = 0;
                }
            } else {
                store.sessions.retain(|b| b.summary.active);
                if let Some(active) = store.sessions.front_mut() {
                    active.entries.clear();
                    active.summary.total_events = 0;
                    active.summary.bytes_up = 0;
                    active.summary.bytes_down = 0;
                    active.summary.error_count = 0;
                    active.summary.avg_latency_ms = None;
                    active.latency_sum = 0;
                    active.latency_count = 0;
                }
            }
        }
    }

    pub fn export_jsonl(&self, dir: &Path, session_id: Option<&str>) -> Result<PathBuf, AppError> {
        let safe_id = safe_session_file_id(session_id)?;
        let snapshot = self.snapshot(session_id);
        fs::create_dir_all(dir).map_err(|_| AppError::Notes)?;
        let stamp = now_ms_string();
        let path = dir.join(format!("request-log-{safe_id}-{stamp}.jsonl"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path).map_err(|_| AppError::Notes)?;
        for entry in snapshot.entries {
            let mut line = serde_json::to_vec(&entry).map_err(|_| AppError::Notes)?;
            line.push(b'\n');
            file.write_all(&line).map_err(|_| AppError::Notes)?;
        }
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_entry_bound_and_tracks_metrics() {
        let logs = RequestLogs::default();
        logs.start_session("s-1", "Phiên", "gemini-4-live-translate", "1700000000000");
        for i in 0..550u32 {
            let _ = logs.insert(NewLogEntry {
                session_id: "s-1".into(),
                direction: if i % 2 == 0 {
                    LogDirection::Up
                } else {
                    LogDirection::Down
                },
                kind: "realtimeInput",
                summary: format!("chunk {i}"),
                bytes: 100,
                latency_ms: (i % 10 == 0).then_some(400),
                level: if i == 549 {
                    LogLevel::Err
                } else {
                    LogLevel::Ok
                },
                payload_json: "{}".into(),
            });
        }
        let snap = logs.snapshot(Some("s-1"));
        assert_eq!(snap.entries.len(), MAX_ENTRIES_PER_SESSION);
        assert_eq!(snap.entries[0].summary, "chunk 50");
        assert_eq!(snap.entries.last().unwrap().summary, "chunk 549");
        assert_eq!(snap.sessions[0].total_events, 550);
        assert_eq!(snap.sessions[0].error_count, 1);
        assert_eq!(snap.sessions[0].avg_latency_ms, Some(400));

        logs.clear(Some("s-1"));
        assert!(logs.snapshot(Some("s-1")).entries.is_empty());
    }

    #[test]
    fn rejects_path_traversal_on_export() {
        assert!(safe_session_file_id(Some("../secret")).is_err());
        assert!(safe_session_file_id(Some("a/b")).is_err());
        assert!(safe_session_file_id(Some("1797695524870-000")).is_ok());
        assert!(safe_session_file_id(None).is_ok());
    }

    #[test]
    fn exports_sanitized_jsonl() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("livehub-log-{}-{unique}", std::process::id()));
        let logs = RequestLogs::default();
        logs.start_session(
            "1797695524870-000",
            "Phiên",
            "gemini-4-live-translate",
            "1797695524870",
        );
        let _ = logs.insert(NewLogEntry {
            session_id: "1797695524870-000".into(),
            direction: LogDirection::Up,
            kind: "setup",
            summary: "model gemini-4-live-translate".into(),
            bytes: 120,
            latency_ms: None,
            level: LogLevel::Ok,
            payload_json: r#"{"setup":{}}"#.into(),
        });
        let path = logs.export_jsonl(&root, Some("1797695524870-000")).unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("\"kind\":\"setup\""));
        fs::remove_dir_all(root).unwrap();
    }
}
