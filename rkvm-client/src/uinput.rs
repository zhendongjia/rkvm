use rkvm_input::event::Event;
use rkvm_input::writer::Writer;
use std::collections::hash_map::Entry;
use std::collections::HashMap;

use crate::client::{self, Error};
use crate::output::{Device, Output};

#[cfg(target_os = "windows")]
use std::time::Duration;
#[cfg(not(target_os = "linux"))]
use std::{io, time::Instant};

// Local output: uinput on Linux, native writers on Windows and macOS.
pub struct Uinput {
    writers: HashMap<usize, Writer>,
    #[cfg(target_os = "windows")]
    errors: InputErrorReporter,
}

impl Uinput {
    pub fn new() -> Self {
        Self {
            writers: HashMap::new(),
            #[cfg(target_os = "windows")]
            errors: InputErrorReporter::default(),
        }
    }
}

impl Output for Uinput {
    async fn create_device(&mut self, id: usize, device: Device) -> Result<(), Error> {
        let Entry::Vacant(entry) = self.writers.entry(id) else {
            return Err(client::protocol_error(
                "Server created the same device twice",
            ));
        };

        let writer = async {
            #[cfg(target_os = "linux")]
            let builder = Writer::builder(device.bus_type)?.property(device.properties)?;
            #[cfg(not(target_os = "linux"))]
            let builder = {
                // Desktop sinks use existing devices, with no evdev metadata.
                let _ = (device.bus_type, device.properties);
                Writer::builder()?
            };
            builder
                .name(&device.name)
                .vendor(device.vendor)
                .product(device.product)
                .version(device.version)
                .rel(device.rel)?
                .abs(device.abs)?
                .key(device.keys)?
                .delay(device.delay)?
                .period(device.period)?
                .build()
                .await
        }
        .await
        .map_err(Error::Input)?;

        entry.insert(writer);

        Ok(())
    }

    async fn destroy_device(&mut self, id: usize) -> Result<(), Error> {
        if self.writers.remove(&id).is_none() {
            return Err(client::protocol_error(
                "Server destroyed a nonexistent device",
            ));
        }

        Ok(())
    }

    async fn write(&mut self, id: usize, event: &Event) -> Result<(), Error> {
        let writer = self.writers.get_mut(&id).ok_or_else(|| {
            client::protocol_error("Server sent an event to a nonexistent device")
        })?;

        let result = writer.write(event).await;
        match result {
            Ok(()) => Ok(()),
            #[cfg(target_os = "windows")]
            Err(err) => {
                self.errors.report(id, "event", &err);
                Ok(())
            }
            #[cfg(not(target_os = "windows"))]
            Err(err) => Err(Error::Input(err)),
        }
    }
}

#[cfg(target_os = "windows")]
#[derive(Default)]
struct InputErrorReporter {
    last_warning: Option<Instant>,
    suppressed: usize,
}

#[cfg(target_os = "windows")]
impl InputErrorReporter {
    fn report(&mut self, id: usize, operation: &'static str, err: &io::Error) {
        let now = Instant::now();
        if self
            .last_warning
            .is_some_and(|last| now.duration_since(last) < Duration::from_secs(1))
        {
            self.suppressed += 1;
            return;
        }

        let suppressed = std::mem::take(&mut self.suppressed);
        self.last_warning = Some(now);
        tracing::warn!(
            id,
            operation,
            suppressed,
            error = %err,
            "Windows rejected remote input; keeping the server connection alive"
        );
    }
}

#[cfg(target_os = "linux")]
impl crate::updates::Repeater for Uinput {}

#[cfg(not(target_os = "linux"))]
impl crate::updates::Repeater for Uinput {
    fn deadline(&self) -> Option<Instant> {
        self.writers.values().filter_map(Writer::next_repeat).min()
    }

    fn repeat(&mut self, now: Instant) -> io::Result<()> {
        #[cfg(target_os = "macos")]
        for writer in self.writers.values_mut() {
            writer.repeat(now)?;
        }
        #[cfg(target_os = "windows")]
        for (id, writer) in &mut self.writers {
            if let Err(err) = writer.repeat(now) {
                self.errors.report(*id, "repeat", &err);
            }
        }
        Ok(())
    }
}
