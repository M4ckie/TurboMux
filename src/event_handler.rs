use std::thread;
use std::time::Duration;
use anyhow::Result;
use crossbeam_channel::{unbounded, Receiver, Sender};
use crossterm::event::{self, Event};
use crate::event::AppEvent;

pub struct EventHandler {
    rx: Receiver<AppEvent>,
    tx: Sender<AppEvent>,
}

impl EventHandler {
    pub fn new(tick_rate_ms: u64) -> Self {
        let (tx, rx) = unbounded();
        let sender = tx.clone();

        thread::spawn(move || {
            loop {
                if event::poll(Duration::from_millis(tick_rate_ms)).unwrap_or(false) {
                    match event::read() {
                        Ok(Event::Key(key)) => { let _ = sender.send(AppEvent::Key(key)); }
                        Ok(Event::Mouse(mouse)) => { let _ = sender.send(AppEvent::Mouse(mouse)); }
                        Ok(Event::Resize(w, h)) => { let _ = sender.send(AppEvent::Resize(w, h)); }
                        _ => {}
                    }
                } else {
                    let _ = sender.send(AppEvent::Tick);
                }
            }
        });

        Self { rx, tx }
    }

    pub fn next(&self) -> Result<AppEvent> {
        Ok(self.rx.recv()?)
    }

    pub fn sender(&self) -> Sender<AppEvent> {
        self.tx.clone()
    }
}
