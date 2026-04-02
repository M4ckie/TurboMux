pub mod buffer;
pub mod pane;
pub mod keys;

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::thread;
use anyhow::Result;
use crossbeam_channel::Sender;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};

use crate::event::AppEvent;
use pane::PtyPane;

pub type PaneId = u32;

pub struct PtyManager {
    panes: HashMap<PaneId, PtyPane>,
    masters: HashMap<PaneId, Box<dyn MasterPty + Send>>,
    children: HashMap<PaneId, Box<dyn Child + Send + Sync>>,
    next_id: u32,
    event_tx: Sender<AppEvent>,
}

impl PtyManager {
    pub fn new(event_tx: Sender<AppEvent>) -> Self {
        Self {
            panes: HashMap::new(),
            masters: HashMap::new(),
            children: HashMap::new(),
            next_id: 0,
            event_tx,
        }
    }

    pub fn spawn(
        &mut self,
        cmd: &str,
        args: &[&str],
        cols: u16,
        rows: u16,
        cwd: Option<&Path>,
        env: Option<&[(&str, &str)]>,
    ) -> Result<PaneId> {
        let pty_system = native_pty_system();
        let size = PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = pty_system.openpty(size)?;

        let mut cmd_builder = CommandBuilder::new(cmd);
        for arg in args {
            cmd_builder.arg(arg);
        }
        if let Some(dir) = cwd {
            cmd_builder.cwd(dir);
        }
        if let Some(pairs) = env {
            for (key, value) in pairs {
                cmd_builder.env(key, value);
            }
        }

        let child = pair.slave.spawn_command(cmd_builder)?;
        // Drop slave after spawning -- it's not needed anymore
        drop(pair.slave);

        let writer = pair.master.take_writer()?;
        let reader = pair.master.try_clone_reader()?;

        let id = self.next_id;
        self.next_id += 1;

        let pane = PtyPane::new(id, writer, cols, rows);
        self.panes.insert(id, pane);
        self.masters.insert(id, pair.master);
        self.children.insert(id, child);

        // Spawn reader thread
        let tx = self.event_tx.clone();
        let pane_id = id;
        thread::Builder::new()
            .name(format!("pty-reader-{}", pane_id))
            .spawn(move || {
                let mut reader = reader;
                let mut buf = [0u8; 4096];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => {
                            let _ = tx.send(AppEvent::PtyExit { pane_id });
                            break;
                        }
                        Ok(n) => {
                            let _ = tx.send(AppEvent::PtyOutput {
                                pane_id,
                                data: buf[..n].to_vec(),
                            });
                        }
                    }
                }
            })?;

        Ok(id)
    }

    pub fn peek_next_id(&self) -> PaneId {
        self.next_id
    }

    pub fn get_pane(&self, id: PaneId) -> Option<&PtyPane> {
        self.panes.get(&id)
    }

    #[allow(dead_code)]
    pub fn get_pane_mut(&mut self, id: PaneId) -> Option<&mut PtyPane> {
        self.panes.get_mut(&id)
    }

    pub fn write_to_pane(&mut self, id: PaneId, data: &[u8]) -> Result<()> {
        if let Some(pane) = self.panes.get_mut(&id) {
            pane.write_input(data)?;
        }
        Ok(())
    }

    pub fn resize_pane(&mut self, id: PaneId, cols: u16, rows: u16) -> Result<()> {
        if let Some(pane) = self.panes.get_mut(&id) {
            pane.resize(cols, rows);
        }
        if let Some(master) = self.masters.get(&id) {
            master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })?;
        }
        Ok(())
    }

    pub fn close_pane(&mut self, id: PaneId) {
        if let Some(mut child) = self.children.remove(&id) {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.panes.remove(&id);
        self.masters.remove(&id);
    }

    pub fn process_output(&mut self, id: PaneId, data: &[u8]) {
        if let Some(pane) = self.panes.get_mut(&id) {
            pane.process_output(data);
        }
    }

    pub fn event_tx(&self) -> &Sender<AppEvent> {
        &self.event_tx
    }
}
