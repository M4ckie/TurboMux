use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use crossbeam_channel::Sender;

use crate::event::AppEvent;

pub struct HookListener {
    socket_path: String,
    shutdown: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl HookListener {
    pub fn start(event_tx: Sender<AppEvent>) -> std::io::Result<Self> {
        let socket_path = format!("/tmp/turbomux-{}.sock", std::process::id());
        Self::start_at(socket_path, event_tx)
    }

    pub fn start_at(socket_path: String, event_tx: Sender<AppEvent>) -> std::io::Result<Self> {
        // Clean up stale socket from a previous crash
        let _ = std::fs::remove_file(&socket_path);

        let listener = UnixListener::bind(&socket_path)?;
        listener.set_nonblocking(true)?;

        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_clone = shutdown.clone();
        let path_clone = socket_path.clone();

        let thread = thread::Builder::new()
            .name("hook-listener".to_string())
            .spawn(move || {
                Self::accept_loop(listener, event_tx, shutdown_clone);
                let _ = std::fs::remove_file(&path_clone);
            })?;

        Ok(Self {
            socket_path,
            shutdown,
            thread: Some(thread),
        })
    }

    fn accept_loop(listener: UnixListener, tx: Sender<AppEvent>, shutdown: Arc<AtomicBool>) {
        while !shutdown.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let tx = tx.clone();
                    thread::spawn(move || {
                        Self::handle_connection(stream, tx);
                    });
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(_) => break,
            }
        }
    }

    fn handle_connection(stream: UnixStream, tx: Sender<AppEvent>) {
        let reader = BufReader::with_capacity(65536, stream);
        for line in reader.lines() {
            let line = match line {
                Ok(l) => l,
                Err(_) => break,
            };
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(payload) = serde_json::from_str::<serde_json::Value>(&line) {
                let pane_id = payload
                    .get("pane_id")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0);
                let event_type = payload
                    .get("hook_event_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                if tx
                    .send(AppEvent::ClaudeHook {
                        pane_id,
                        event_type,
                        payload,
                    })
                    .is_err()
                {
                    break;
                }
            }
        }
    }

    pub fn socket_path(&self) -> &str {
        &self.socket_path
    }
}

impl Drop for HookListener {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        // Connect to unblock the accept loop
        let _ = UnixStream::connect(&self.socket_path);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

/// Called when turbomux is invoked as `turbomux --hook-send`.
/// Reads JSON from stdin, enriches with pane_id from env, writes to socket.
/// Always exits 0 to never block Claude Code.
pub fn hook_send() -> anyhow::Result<()> {
    let socket_path = match std::env::var("TURBOMUX_SOCKET") {
        Ok(p) => p,
        Err(_) => return Ok(()), // Not running inside turbomux
    };
    let pane_id = std::env::var("TURBOMUX_PANE_ID").unwrap_or_default();

    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return Ok(());
    }

    let mut payload: serde_json::Value = match serde_json::from_str(&input) {
        Ok(v) => v,
        Err(_) => return Ok(()),
    };

    if let Some(obj) = payload.as_object_mut() {
        obj.insert(
            "pane_id".to_string(),
            serde_json::Value::String(pane_id),
        );
    }

    let stream = match UnixStream::connect(&socket_path) {
        Ok(s) => s,
        Err(_) => return Ok(()),
    };

    let mut writer = std::io::BufWriter::new(stream);
    let _ = serde_json::to_writer(&mut writer, &payload);
    let _ = writer.write_all(b"\n");
    let _ = writer.flush();

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::AtomicU32;

    static TEST_COUNTER: AtomicU32 = AtomicU32::new(0);

    fn test_socket_path(name: &str) -> String {
        let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("/tmp/turbomux-test-{}-{}-{}.sock", std::process::id(), name, n)
    }

    #[test]
    fn socket_file_is_created() {
        let (tx, _rx) = crossbeam_channel::unbounded();
        let path = test_socket_path("created");
        let listener = HookListener::start_at(path, tx).expect("start listener");
        assert!(
            std::path::Path::new(listener.socket_path()).exists(),
            "socket file should exist at {}",
            listener.socket_path()
        );
    }

    #[test]
    fn client_can_send_json_and_event_arrives() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let listener = HookListener::start_at(test_socket_path("json"), tx).expect("start listener");
        let path = listener.socket_path().to_string();

        let mut stream = UnixStream::connect(&path).expect("connect");
        let payload = r#"{"hook_event_name":"PreToolUse","pane_id":"42","tool_name":"Bash"}"#;
        writeln!(stream, "{}", payload).expect("write");
        drop(stream);

        let event = rx.recv_timeout(std::time::Duration::from_secs(2)).expect("receive event");
        match event {
            AppEvent::ClaudeHook {
                pane_id,
                event_type,
                payload,
            } => {
                assert_eq!(pane_id, 42);
                assert_eq!(event_type, "PreToolUse");
                assert_eq!(
                    payload.get("tool_name").and_then(|v| v.as_str()),
                    Some("Bash")
                );
            }
            other => panic!("expected ClaudeHook, got {:?}", other),
        }
    }

    #[test]
    fn malformed_json_does_not_crash() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let listener = HookListener::start_at(test_socket_path("malformed"), tx).expect("start listener");
        let path = listener.socket_path().to_string();

        let mut stream = UnixStream::connect(&path).expect("connect");
        writeln!(stream, "{{not valid json}}").expect("write");
        writeln!(
            stream,
            r#"{{"hook_event_name":"Stop","pane_id":"1"}}"#
        )
        .expect("write");
        drop(stream);

        let event = rx.recv_timeout(std::time::Duration::from_secs(2)).expect("receive event");
        match event {
            AppEvent::ClaudeHook { event_type, .. } => {
                assert_eq!(event_type, "Stop");
            }
            other => panic!("expected ClaudeHook, got {:?}", other),
        }
    }

    #[test]
    fn multiple_concurrent_connections() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let listener = HookListener::start_at(test_socket_path("concurrent"), tx).expect("start listener");
        let path = listener.socket_path().to_string();

        let handles: Vec<_> = (0..5)
            .map(|i| {
                let p = path.clone();
                thread::spawn(move || {
                    let mut stream = UnixStream::connect(&p).expect("connect");
                    let payload = format!(
                        r#"{{"hook_event_name":"PreToolUse","pane_id":"{}"}}"#,
                        i
                    );
                    writeln!(stream, "{}", payload).expect("write");
                })
            })
            .collect();

        for h in handles {
            h.join().expect("join");
        }

        let mut received = vec![];
        for _ in 0..5 {
            let event = rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .expect("receive event");
            if let AppEvent::ClaudeHook { pane_id, .. } = event {
                received.push(pane_id);
            }
        }
        received.sort();
        assert_eq!(received, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn socket_cleaned_up_on_drop() {
        let (tx, _rx) = crossbeam_channel::unbounded();
        let path_str = test_socket_path("cleanup");
        let listener = HookListener::start_at(path_str, tx).expect("start listener");
        let path = listener.socket_path().to_string();
        assert!(std::path::Path::new(&path).exists());
        drop(listener);
        thread::sleep(std::time::Duration::from_millis(200));
        assert!(
            !std::path::Path::new(&path).exists(),
            "socket file should be removed after drop"
        );
    }
}
