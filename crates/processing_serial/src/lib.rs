//! One entity per open serial port.
#![cfg(not(target_arch = "wasm32"))]

mod buffer;
mod io;

use std::time::Duration;

use bevy::ecs::query::QueryData;
use bevy::input::InputSystems;
use bevy::prelude::*;
use processing_core::app_mut;
use processing_core::error::{ProcessingError, Result};
pub use serialport::{DataBits, Parity, StopBits};

pub use buffer::SerialBuffer;
use buffer::{MAX_BUFFER, Trigger};
use io::SerialIo;

pub struct SerialPlugin;

impl Plugin for SerialPlugin {
    fn build(&self, app: &mut App) {
        // Only input_flush runs InputSystems.
        app.add_message::<SerialReady>()
            .add_message::<SerialDisconnected>()
            .add_systems(PreUpdate, receive.in_set(InputSystems));
    }
}

#[derive(Component, Clone, Debug)]
#[component(immutable)]
pub struct SerialConfig {
    pub name: String,
    pub baud_rate: u32,
    pub data_bits: DataBits,
    pub parity: Parity,
    pub stop_bits: StopBits,
}

impl SerialConfig {
    /// 8N1, no flow control.
    pub fn new(name: &str, baud_rate: u32) -> Self {
        Self {
            name: name.into(),
            baud_rate,
            data_bits: DataBits::Eight,
            parity: Parity::None,
            stop_bits: StopBits::One,
        }
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub enum SerialStatus {
    #[default]
    Connected,
    Disconnected(String),
}

#[derive(Message)]
pub struct SerialReady(pub Entity);

#[derive(Message)]
pub struct SerialDisconnected(pub Entity);

#[derive(QueryData)]
#[query_data(mutable)]
struct Port {
    io: &'static mut SerialIo,
    buffer: &'static mut SerialBuffer,
    status: &'static mut SerialStatus,
}

impl PortItem<'_, '_> {
    fn poll(&mut self) {
        if *self.status != SerialStatus::Connected {
            return;
        }
        for chunk in self.io.pending() {
            if self.buffer.available() + chunk.len() > MAX_BUFFER {
                *self.status = SerialStatus::Disconnected("serial input buffer overflow".into());
                break;
            }
            self.buffer.append(&chunk);
        }
        if *self.status != SerialStatus::Connected {
            // Join on destruction, outside the input flush.
            self.io.stop();
        } else if self.io.finished() {
            let reason = self
                .io
                .close()
                .err()
                .map_or_else(|| "port closed".into(), |e| e.to_string());
            *self.status = SerialStatus::Disconnected(reason);
        }
    }
}

fn receive(
    mut ports: Query<(Entity, Port)>,
    mut ready: MessageWriter<SerialReady>,
    mut disconnected: MessageWriter<SerialDisconnected>,
) {
    for (entity, mut port) in &mut ports {
        port.poll();
        if port.buffer.message_pending {
            port.buffer.message_pending = false;
            ready.write(SerialReady(entity));
        }
        if port.status.is_changed() && matches!(*port.status, SerialStatus::Disconnected(_)) {
            disconnected.write(SerialDisconnected(entity));
        }
    }
}

/// Can be called before init().
pub fn serial_list() -> Result<Vec<String>> {
    let ports =
        serialport::available_ports().map_err(|e| ProcessingError::SerialList(e.to_string()))?;
    let mut names: Vec<_> = ports.into_iter().map(|p| p.port_name).collect();
    names.sort();
    Ok(names)
}

pub fn serial_create(name: &str, baud_rate: u32) -> Result<Entity> {
    serial_create_with_config(SerialConfig::new(name, baud_rate))
}

/// Parity is N, E or O.
pub fn serial_create_with_format(
    name: &str,
    baud_rate: u32,
    parity: &str,
    data_bits: u8,
    stop_bits: u8,
) -> Result<Entity> {
    let mut config = SerialConfig::new(name, baud_rate);
    config.parity = match parity {
        "N" => Parity::None,
        "E" => Parity::Even,
        "O" => Parity::Odd,
        _ => {
            return Err(ProcessingError::InvalidArgument(
                "expected serial parity N, E or O".into(),
            ));
        }
    };
    config.data_bits = DataBits::try_from(data_bits)
        .map_err(|_| ProcessingError::InvalidArgument("expected 5 to 8 data bits".into()))?;
    config.stop_bits = StopBits::try_from(stop_bits)
        .map_err(|_| ProcessingError::InvalidArgument("expected 1 or 2 stop bits".into()))?;
    serial_create_with_config(config)
}

pub fn serial_create_with_config(config: SerialConfig) -> Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(open, config)
            .expect("serial open system failed")
    })
}

fn open(In(config): In<SerialConfig>, mut commands: Commands) -> Result<Entity> {
    let port = serialport::new(&config.name, config.baud_rate)
        .data_bits(config.data_bits)
        .parity(config.parity)
        .stop_bits(config.stop_bits)
        .timeout(Duration::from_millis(5))
        .open()
        .map_err(|e| ProcessingError::SerialOpen(config.name.clone(), e.to_string()))?;
    let io = SerialIo::start(port).map_err(ProcessingError::SerialWorker)?;
    Ok(commands.spawn((config, io)).id())
}

pub fn serial_destroy(port: Entity) -> Result<()> {
    app_mut(|app| {
        let world = app.world_mut();
        let result = world
            .get_mut::<SerialIo>(port)
            .ok_or(ProcessingError::SerialNotFound)?
            .close();
        world.despawn(port);
        result.map_err(ProcessingError::SerialWorker)
    })
}

// Sketches can poll between input flushes.
fn with_port<T>(entity: Entity, f: impl FnOnce(PortItem<'_, '_>) -> T) -> Result<T> {
    app_mut(|app| {
        let mut entity = app
            .world_mut()
            .get_entity_mut(entity)
            .map_err(|_| ProcessingError::SerialNotFound)?;
        let mut port = entity
            .get_components_mut::<Port>()
            .map_err(|_| ProcessingError::SerialNotFound)?;
        port.poll();
        Ok(f(port))
    })
}

pub fn serial_status(port: Entity) -> Result<SerialStatus> {
    with_port(port, |p| p.status.clone())
}

pub fn serial_active(port: Entity) -> Result<bool> {
    with_port(port, |p| *p.status == SerialStatus::Connected)
}

pub fn serial_available(port: Entity) -> Result<usize> {
    with_port(port, |p| p.buffer.available())
}

// Avoid marking an empty buffer as changed.
fn consume<T: Default>(port: Entity, f: impl FnOnce(&mut SerialBuffer) -> T) -> Result<T> {
    with_port(port, |mut p| {
        if p.buffer.available() == 0 {
            return T::default();
        }
        f(&mut p.buffer)
    })
}

pub fn serial_read(port: Entity) -> Result<Option<u8>> {
    consume(port, SerialBuffer::read)
}

pub fn serial_read_bytes(port: Entity) -> Result<Vec<u8>> {
    serial_read_bytes_max(port, usize::MAX)
}

pub fn serial_read_bytes_max(port: Entity, max: usize) -> Result<Vec<u8>> {
    consume(port, |buffer| buffer.read_bytes(max))
}

/// Includes the delimiter. An incomplete record stays buffered.
pub fn serial_read_bytes_until(port: Entity, delimiter: u8) -> Result<Option<Vec<u8>>> {
    serial_read_bytes_until_max(port, delimiter, usize::MAX)
}

/// Return the newest byte and discard all older bytes.
pub fn serial_last(port: Entity) -> Result<Option<u8>> {
    consume(port, SerialBuffer::last)
}

pub fn serial_clear(port: Entity) -> Result<()> {
    consume(port, SerialBuffer::clear)
}

/// Queues up to 64 KiB. Transmission is asynchronous.
pub fn serial_write(port: Entity, bytes: &[u8]) -> Result<()> {
    app_mut(|app| {
        app.world()
            .get::<SerialIo>(port)
            .ok_or(ProcessingError::SerialNotFound)?
            .write(bytes)
    })
}

/// Trigger on at least `size` unread bytes.
pub fn serial_buffer(port: Entity, size: usize) -> Result<()> {
    if !(1..=MAX_BUFFER).contains(&size) {
        return Err(ProcessingError::InvalidArgument(format!(
            "serial buffer threshold must be between 1 and {MAX_BUFFER}"
        )));
    }
    with_port(port, |mut p| p.buffer.set_trigger(Trigger::Count(size)))
}

pub fn serial_buffer_until(port: Entity, delimiter: u8) -> Result<()> {
    with_port(port, |mut p| {
        p.buffer.set_trigger(Trigger::Until(delimiter))
    })
}

/// Consume readiness without reading bytes.
pub fn serial_take_ready(port: Entity) -> Result<bool> {
    with_port(port, |mut p| {
        let ready = p.buffer.sketch_ready;
        if ready {
            p.buffer.sketch_ready = false;
        }
        ready
    })
}

/// A short destination leaves the record intact.
pub fn serial_read_bytes_until_max(
    port: Entity,
    delimiter: u8,
    max: usize,
) -> Result<Option<Vec<u8>>> {
    with_port(port, |mut p| {
        let Some(len) = p.buffer.record_len(delimiter) else {
            return Ok(None);
        };
        if len > max {
            return Err(ProcessingError::InvalidArgument(format!(
                "serial destination needs {len} bytes"
            )));
        }
        Ok(Some(p.buffer.read_bytes(len)))
    })?
}

#[cfg(test)]
mod tests;
