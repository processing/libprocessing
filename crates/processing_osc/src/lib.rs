use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};

use bevy::input::InputSystems;
use bevy::prelude::*;
use rosc::{OscPacket, address::verify_address_pattern, decoder, encoder};

use processing_core::app_mut;
use processing_core::error::{ProcessingError, Result};

pub use rosc::{OscArray, OscMessage, OscType};

pub struct OscPlugin;

impl Plugin for OscPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<OscReady>()
            .add_systems(PreUpdate, receive.in_set(InputSystems));
    }
}

/// A message received on the listening port, with the sender's address.
#[derive(Clone, Debug, PartialEq)]
pub struct ReceivedOscMessage {
    pub message: OscMessage,
    pub from: SocketAddr,
}

const MAX_DATAGRAM: usize = 65536;
const MAX_DATAGRAMS: usize = 1024;
const MAX_MESSAGES: usize = 1024;
const MAX_QUEUED_BYTES: usize = 1024 * 1024;
pub const MAX_NESTING: usize = 32;

#[derive(Component)]
#[component(immutable)]
#[require(OscInbox)]
pub struct OscSocket {
    socket: UdpSocket,
    port: u16,
}

impl OscSocket {
    pub fn local_port(&self) -> u16 {
        self.port
    }
}

#[derive(Message)]
pub struct OscReady(pub Entity);

#[derive(Component, Default)]
pub struct OscInbox {
    messages: VecDeque<(ReceivedOscMessage, usize)>,
    queued_bytes: usize,
    error: Option<String>,
}

impl OscInbox {
    pub fn available(&self) -> usize {
        self.messages.len()
    }

    pub fn pop(&mut self) -> Option<ReceivedOscMessage> {
        let (message, charge) = self.messages.pop_front()?;
        self.queued_bytes -= charge;
        Some(message)
    }

    fn full(&self) -> bool {
        self.available() >= MAX_MESSAGES || self.queued_bytes + MAX_DATAGRAM > MAX_QUEUED_BYTES
    }

    fn push(&mut self, packet: OscPacket, from: SocketAddr, size: usize) {
        let before = self.available();
        self.unfold(packet, from);
        // Charge a bundle until its last message is consumed.
        if self.available() > before {
            self.messages.back_mut().unwrap().1 = size;
            self.queued_bytes += size;
        }
    }

    fn unfold(&mut self, packet: OscPacket, from: SocketAddr) {
        match packet {
            OscPacket::Message(message) => self
                .messages
                .push_back((ReceivedOscMessage { message, from }, 0)),
            OscPacket::Bundle(bundle) => {
                for packet in bundle.content {
                    self.unfold(packet, from);
                }
            }
        }
    }
}

struct PacketBuffer(Vec<u8>);

impl Default for PacketBuffer {
    fn default() -> Self {
        Self(vec![0; MAX_DATAGRAM])
    }
}

fn poll(socket: &OscSocket, mut inbox: Mut<OscInbox>, buf: &mut PacketBuffer) {
    let mut bytes = 0;
    for _ in 0..MAX_DATAGRAMS {
        if inbox.full() || inbox.error.is_some() || bytes >= MAX_DATAGRAM {
            break;
        }
        let (len, from) = match socket.socket.recv_from(&mut buf.0) {
            Ok(r) => r,
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            // Windows can report ICMP port-unreachable from a previous send.
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::ConnectionReset | ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => {
                inbox.error = Some(e.to_string());
                break;
            }
        };
        bytes += len;
        let data = &buf.0[..len];
        if nests_too_deep(data) {
            warn!("Ignoring deeply nested OSC packet from {from}");
            continue;
        }
        match decoder::decode_udp(data) {
            Ok((_, packet)) => inbox.push(packet, from, len),
            Err(e) => warn!("Ignoring malformed OSC packet from {from}: {e:?}"),
        }
    }
}

type Endpoint<'a> = (&'a OscSocket, &'a mut OscInbox);

fn receive(
    mut ports: Query<(Entity, Endpoint)>,
    mut ready: MessageWriter<OscReady>,
    mut buf: Local<PacketBuffer>,
) {
    for (entity, (socket, mut inbox)) in &mut ports {
        poll(socket, inbox.reborrow(), &mut buf);
        if inbox.available() > 0 || inbox.error.is_some() {
            ready.write(OscReady(entity));
        }
    }
}

fn bind(In(port): In<u16>, mut commands: Commands) -> Result<Entity> {
    let failed = |e: std::io::Error| ProcessingError::OscListenFailed(port, e.to_string());
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).map_err(failed)?;
    socket.set_nonblocking(true).map_err(failed)?;
    let port = socket.local_addr().map_err(failed)?.port();
    Ok(commands.spawn(OscSocket { socket, port }).id())
}

fn read(
    In((entity, limit)): In<(Entity, usize)>,
    mut ports: Query<Endpoint>,
    mut buf: Local<PacketBuffer>,
) -> Result<Vec<ReceivedOscMessage>> {
    let (socket, mut inbox) = ports
        .get_mut(entity)
        .map_err(|_| ProcessingError::OscNotFound)?;
    poll(socket, inbox.reborrow(), &mut buf);
    if inbox.available() == 0 {
        if let Some(reason) = &inbox.error {
            let error = ProcessingError::OscReceiveFailed(reason.clone());
            inbox.error = None;
            return Err(error);
        }
        return Ok(Vec::new());
    }
    let count = inbox.available().min(limit).min(MAX_MESSAGES);
    Ok((0..count).filter_map(|_| inbox.pop()).collect())
}

/// Bind an IPv4 socket. Port zero requests an ephemeral port.
pub fn osc_bind(port: u16) -> Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(bind, port)
            .expect("OSC bind system failed")
    })
}

/// Returns the local UDP port, including the one assigned by `osc_bind(0)`.
pub fn osc_local_port(entity: Entity) -> Result<u16> {
    app_mut(|app| {
        app.world()
            .get::<OscSocket>(entity)
            .map(OscSocket::local_port)
            .ok_or(ProcessingError::OscNotFound)
    })
}

pub fn osc_destroy(entity: Entity) -> Result<()> {
    app_mut(|app| {
        let world = app.world_mut();
        if world.get::<OscSocket>(entity).is_none() {
            return Err(ProcessingError::OscNotFound);
        }
        world.despawn(entity);
        Ok(())
    })
}

/// Read up to 1024 messages in arrival order, including bundle contents.
pub fn osc_read(entity: Entity) -> Result<Vec<ReceivedOscMessage>> {
    osc_read_max(entity, MAX_MESSAGES)
}

pub fn osc_read_max(entity: Entity, limit: usize) -> Result<Vec<ReceivedOscMessage>> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(read, (entity, limit))
            .expect("OSC read system failed")
    })
}

/// Replies arrive on the same socket.
pub fn osc_send(
    entity: Entity,
    host: &str,
    port: u16,
    address: &str,
    args: Vec<OscType>,
) -> Result<SocketAddr> {
    verify_address_pattern(address)
        .map_err(|_| ProcessingError::OscInvalidAddress(address.to_owned()))?;
    let packet = OscPacket::Message(OscMessage {
        addr: address.into(),
        args,
    });
    let bytes =
        encoder::encode(&packet).map_err(|e| ProcessingError::OscSendFailed(format!("{e:?}")))?;
    let to = resolve_ipv4(host, port).map_err(ProcessingError::OscSendFailed)?;
    app_mut(|app| {
        let socket = app
            .world()
            .get::<OscSocket>(entity)
            .ok_or(ProcessingError::OscNotFound)?;
        socket
            .socket
            .send_to(&bytes, to)
            .map_err(|e| ProcessingError::OscSendFailed(e.to_string()))?;
        Ok(to)
    })
}

// rosc aligns strings relative to the datagram, even within bundles.
fn string_at(datagram: &[u8], start: usize, end: usize) -> Option<(&[u8], usize)> {
    let len = datagram.get(start..end)?.iter().position(|&b| b == 0)?;
    let after = (start + len + 4) & !3;
    (after <= end).then(|| (&datagram[start..start + len], after))
}

// Check depth before rosc recursively decodes bundles.
fn nests_too_deep(datagram: &[u8]) -> bool {
    let mut pending = Vec::new();
    let mut current = Some((0, datagram.len(), 0));
    while let Some((start, end, depth)) = current.take().or_else(|| pending.pop()) {
        let Some((name, after)) = string_at(datagram, start, end) else {
            continue;
        };
        if name == b"#bundle" {
            if depth >= MAX_NESTING {
                return true;
            }
            let mut at = after + 8;
            while let Some(size) = datagram
                .get(at..end)
                .and_then(|rest| rest.first_chunk::<4>())
            {
                let element = at + 4;
                let next = element.saturating_add(u32::from_be_bytes(*size) as usize);
                if next > end {
                    break;
                }
                pending.push((element, next, depth + 1));
                at = next;
            }
        } else if let Some((tags, _)) = string_at(datagram, after, end) {
            let mut open = 0usize;
            for tag in tags {
                match tag {
                    b'[' => {
                        open += 1;
                        if open > MAX_NESTING {
                            return true;
                        }
                    }
                    b']' => open = open.saturating_sub(1),
                    _ => {}
                }
            }
        }
    }
    false
}

/// Look up `host` and pick its IPv4 address
fn resolve_ipv4(host: &str, port: u16) -> std::result::Result<SocketAddr, String> {
    (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("could not find host {host:?}: {e}"))?
        .find(SocketAddr::is_ipv4)
        .ok_or_else(|| format!("host {host:?} has no IPv4 address; IPv6 isn't supported yet"))
}

/// A message as short readable text
pub fn osc_message_text(message: &OscMessage) -> String {
    let mut out = message.addr.clone();
    for arg in &message.args {
        out.push(' ');
        arg_text(arg, &mut out);
    }
    out
}

fn arg_text(value: &OscType, out: &mut String) {
    use std::fmt::Write;
    let _ = match value {
        OscType::Int(i) => write!(out, "{i}"),
        OscType::Long(i) => write!(out, "{i}"),
        OscType::Float(f) => write!(out, "{f}"),
        OscType::Double(d) => write!(out, "{d}"),
        OscType::String(s) => write!(out, "{s:?}"),
        OscType::Char(c) => write!(out, "{c:?}"),
        OscType::Blob(b) => write!(out, "<{} bytes>", b.len()),
        OscType::Bool(b) => write!(out, "{b}"),
        OscType::Nil => write!(out, "nil"),
        OscType::Inf => write!(out, "inf"),
        OscType::Time(t) => write!(out, "time({}, {})", t.seconds, t.fractional),
        OscType::Color(c) => write!(out, "rgba({}, {}, {}, {})", c.red, c.green, c.blue, c.alpha),
        OscType::Midi(m) => write!(
            out,
            "midi({}, {}, {}, {})",
            m.port, m.status, m.data1, m.data2
        ),
        OscType::Array(a) => {
            out.push('[');
            for (i, v) in a.content.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                arg_text(v, out);
            }
            out.push(']');
            Ok(())
        }
    };
}

#[cfg(test)]
mod tests;
