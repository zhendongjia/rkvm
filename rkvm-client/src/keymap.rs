//! Translate physical keys before they reach the platform writer. The output
//! writer remains the sole owner of repeat timers and disconnect cleanup.
use crate::client::Error;
use crate::output::{Device, Output};
use crate::updates::Repeater;
use rkvm_input::event::Event;
use rkvm_input::key::{Key, KeyEvent, KeyName};
use rkvm_input::rel::RelAxis;
use rkvm_input::sync::SyncEvent;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::sync::watch;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct File {
    #[serde(default = "default_ms")]
    tap_ms: u64,
    rules: Vec<Row>,
}

fn default_ms() -> u64 {
    220
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    from: String,
    to: String,
    #[serde(default)]
    trigger: Trigger,
    #[serde(default = "enabled")]
    enabled: bool,
}

fn enabled() -> bool {
    true
}

#[derive(Deserialize, Default, Copy, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
enum Trigger {
    #[default]
    Map,
    Tap,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Keys(Vec<Key>),
    NextInput,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Rule {
    trigger: Trigger,
    action: Action,
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Table {
    timeout: Duration,
    rules: HashMap<Key, Rule>,
}

fn key(name: &str) -> Result<Key, String> {
    KeyName::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name))
        .map(Into::into)
        .map_err(|_| format!("unknown key {name:?}"))
}

fn modifier(key: Key) -> bool {
    use rkvm_input::key::Keyboard::*;
    matches!(
        key,
        Key::Key(
            LeftCtrl
                | RightCtrl
                | LeftShift
                | RightShift
                | LeftAlt
                | RightAlt
                | LeftMeta
                | RightMeta
        )
    )
}

fn parse_row(row: &Row) -> Result<(Key, Rule), String> {
    let from = key(&row.from)?;
    let trigger = row.trigger;
    if trigger == Trigger::Tap && !modifier(from) {
        return Err("tap requires a left/right shift, ctrl, alt or meta key".into());
    }
    let action = match row.to.as_str() {
        "next-input" if cfg!(target_os = "macos") => Action::NextInput,
        "next-input" => return Err("next-input requires macOS".into()),
        "none" if trigger == Trigger::Map => Action::Keys(Vec::new()),
        _ => {
            let chord = row.to.split('+').map(key).collect::<Result<Vec<_>, _>>()?;
            for (i, &k) in chord.iter().enumerate() {
                if chord[..i].contains(&k) || (i + 1 < chord.len() && !modifier(k)) {
                    return Err("use distinct modifiers followed by a single key".into());
                }
                #[cfg(not(target_os = "linux"))]
                if !rkvm_input::writer::supports_key(k) {
                    return Err(format!(
                        "unsupported destination on this platform: {}",
                        row.to
                    ));
                }
            }
            Action::Keys(chord)
        }
    };
    Ok((from, Rule { trigger, action }))
}

pub fn parse(bytes: &[u8]) -> Result<Table, String> {
    let file: File = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if !(80..=800).contains(&file.tap_ms) {
        return Err("tap-ms must be between 80 and 800".into());
    }
    let mut table = Table {
        timeout: Duration::from_millis(file.tap_ms),
        ..Table::default()
    };
    for (n, row) in file.rules.iter().enumerate() {
        if !row.enabled {
            continue;
        }
        let (from, rule) = parse_row(row).map_err(|e| format!("rule {}: {e}", n + 1))?;
        if table.rules.insert(from, rule).is_some() {
            return Err(format!("rule {}: duplicate active key {}", n + 1, row.from));
        }
    }
    Ok(table)
}

pub async fn read(path: &Path) -> Result<Table, String> {
    let bytes = tokio::fs::read(path).await.map_err(|e| e.to_string())?;
    parse(&bytes)
}

// A sidecar never contains the connection configuration. Only replace a table
// after all rows validate. Linux device capabilities are fixed on creation.
pub async fn load(path: &Path) -> watch::Receiver<Table> {
    let (tx, rx) = watch::channel(Table::default());
    let path = path.with_file_name("keymap.json");
    let mut previous = None;
    refresh(&path, &tx, &mut previous).await;
    #[cfg(not(target_os = "linux"))]
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = tx.closed() => break,
                _ = tokio::time::sleep(Duration::from_secs(1)) =>
                    refresh(&path,&tx,&mut previous).await,
            }
        }
    });
    rx
}

async fn refresh(
    path: &Path,
    tx: &watch::Sender<Table>,
    previous: &mut Option<Result<Vec<u8>, io::ErrorKind>>,
) {
    let contents = tokio::fs::read(path).await.map_err(|e| e.kind());
    if previous.as_ref() == Some(&contents) {
        return;
    }
    let result = match &contents {
        Ok(bytes) => parse(bytes),
        Err(io::ErrorKind::NotFound) => Ok(Table::default()),
        Err(kind) => Err(kind.to_string()),
    };
    *previous = Some(contents);
    match result {
        Ok(table) => {
            if *tx.borrow() != table {
                tracing::info!(rules = table.rules.len(), "Loaded keymap");
                tx.send_replace(table);
            }
        }
        Err(err) => tracing::warn!("Ignoring invalid keymap.json, retaining previous rules: {err}"),
    }
}

type Physical = (usize, Key);

#[derive(Default)]
struct State {
    pressed: HashSet<Physical>,
    // Two different sources on one device may map to the same destination.
    // The desktop sink already arbitrates ownership across separate devices.
    owners: HashMap<Physical, usize>,
    tap: Option<(Physical, Instant)>,
}

pub struct Mapped<T> {
    inner: T,
    table: Table,
    updates: watch::Receiver<Table>,
    state: State,
}

impl<T: Output> Mapped<T> {
    pub fn new(inner: T, mut updates: watch::Receiver<Table>) -> Self {
        let table = updates.borrow_and_update().clone();
        Self {
            inner,
            table,
            updates,
            state: State::default(),
        }
    }

    fn reload(&mut self) {
        if self.updates.has_changed().unwrap_or(false) {
            self.state.tap = None;
            if self.state.pressed.is_empty() {
                self.table = self.updates.borrow_and_update().clone();
            }
        }
    }

    async fn handle(&mut self, id: usize, event: &Event, now: Instant) -> Result<(), Error> {
        let Event::Key(KeyEvent { key, down }) = *event else {
            if let Event::Rel(r) = event {
                if r.value != 0
                    && matches!(
                        r.axis,
                        RelAxis::Wheel
                            | RelAxis::HWheel
                            | RelAxis::WheelHiRes
                            | RelAxis::HWheelHiRes
                    )
                {
                    self.state.tap = None;
                }
            }
            return self.inner.write(id, event).await;
        };
        self.reload();
        let physical = (id, key);
        let state = &mut self.state;
        let rule = self.table.rules.get(&key);
        if down {
            if !state.pressed.insert(physical) {
                return Ok(());
            }
            state.tap =
                if state.pressed.len() == 1 && rule.is_some_and(|r| r.trigger == Trigger::Tap) {
                    Some((physical, now))
                } else {
                    None
                };
        } else if !state.pressed.remove(&physical) {
            state.tap = None;
            return Ok(());
        }
        let tap = !down
            && state.tap.take().is_some_and(|(source, start)| {
                source == physical && now.duration_since(start) <= self.table.timeout
            });
        // Send modifier presses immediately. A tap action is an extra stroke
        // only after the original modifier is up, never on cleanup or timeout.
        if let Some(Rule {
            trigger: Trigger::Map,
            action,
        }) = rule
        {
            match action {
                Action::NextInput if down => next_input(),
                Action::NextInput => (),
                Action::Keys(keys) => state.chord(&mut self.inner, id, keys, down).await?,
            }
        } else {
            state.chord(&mut self.inner, id, &[key], down).await?;
            if tap {
                match &rule.expect("tap has an active rule").action {
                    Action::NextInput => next_input(),
                    Action::Keys(keys) => {
                        self.inner.write(id, &Event::Sync(SyncEvent::All)).await?;
                        state.chord(&mut self.inner, id, keys, true).await?;
                        self.inner.write(id, &Event::Sync(SyncEvent::All)).await?;
                        state.chord(&mut self.inner, id, keys, false).await?;
                        self.inner.write(id, &Event::Sync(SyncEvent::All)).await?;
                    }
                }
            }
        }
        Ok(())
    }
}

impl State {
    async fn chord<T: Output>(
        &mut self,
        inner: &mut T,
        id: usize,
        keys: &[Key],
        down: bool,
    ) -> Result<(), Error> {
        for n in 0..keys.len() {
            let key = keys[if down { n } else { keys.len() - 1 - n }];
            let target = (id, key);
            if down {
                let count = self.owners.entry(target).or_default();
                *count += 1;
                if *count > 1 {
                    continue;
                }
            } else if let Some(count) = self.owners.get_mut(&target) {
                *count -= 1;
                if *count > 0 {
                    continue;
                }
                self.owners.remove(&target);
            } else {
                continue;
            }
            inner.write(id, &Event::Key(KeyEvent { key, down })).await?;
        }
        Ok(())
    }
}

fn next_input() {
    #[cfg(target_os = "macos")]
    if !rkvm_input::writer::next_input_source() {
        tracing::warn!("Could not change the macOS input source");
    }
}

impl<T: Output> Repeater for Mapped<T> {
    fn deadline(&self) -> Option<Instant> {
        self.inner.deadline()
    }
    fn repeat(&mut self, now: Instant) -> io::Result<()> {
        self.inner.repeat(now)
    }
}

impl<T: Output> Output for Mapped<T> {
    async fn create_device(&mut self, id: usize, device: Device) -> Result<(), Error> {
        #[cfg(target_os = "linux")]
        let device = {
            let mut device = device;
            let mut extra = HashSet::<Key>::new();
            for (source, rule) in &self.table.rules {
                if device.keys.contains(source) {
                    if let Action::Keys(keys) = &rule.action {
                        extra.extend(keys.iter().copied())
                    }
                }
            }
            device.keys.extend(extra);
            device
        };
        self.inner.create_device(id, device).await
    }

    async fn destroy_device(&mut self, id: usize) -> Result<(), Error> {
        self.state.tap = None;
        self.state.pressed.retain(|(dev, _)| *dev != id);
        self.state.owners.retain(|(dev, _), _| *dev != id);
        self.inner.destroy_device(id).await
    }

    async fn write(&mut self, id: usize, event: &Event) -> Result<(), Error> {
        self.handle(id, event, Instant::now()).await
    }
}

#[cfg(test)]
mod tests;
