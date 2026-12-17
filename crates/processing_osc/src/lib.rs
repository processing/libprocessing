use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};

use bevy::prelude::*;
use rosc::{OscPacket, address::verify_address_pattern, decoder, encoder};

use processing_core::app_mut;
use processing_core::error::{ProcessingError, Result};

pub use rosc::{OscArray, OscMessage, OscType};

pub struct OscPlugin;

impl Plugin for OscPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OscState>();
    }
}

/// A message received on the listening port, with the sender's address.
#[derive(Clone, Debug, PartialEq)]
pub struct ReceivedOscMessage {
    pub message: OscMessage,
    pub from: SocketAddr,
}

const MAX_DATAGRAM: usize = 65536;
/// Datagrams taken per read; the rest wait for the next one.
const MAX_DATAGRAMS_PER_READ: usize = 1024;
/// Bundles inside bundles, or arrays inside arrays.
const MAX_NESTING: usize = 32;

#[derive(Resource)]
struct OscState {
    receiver: Option<UdpSocket>,
    /// Created on first send when not listening
    sender: Option<UdpSocket>,
    buf: Vec<u8>,
}

impl Default for OscState {
    fn default() -> Self {
        Self {
            receiver: None,
            sender: None,
            buf: vec![0; MAX_DATAGRAM],
        }
    }
}

/// The OSC string starting at `start`, and where the data after its padding starts. Padding is
/// measured from the start of the datagram, as the decoder measures it.
fn string_at(datagram: &[u8], start: usize, end: usize) -> Option<(&[u8], usize)> {
    let len = datagram.get(start..end)?.iter().position(|&b| b == 0)?;
    let after = (start + len + 4) & !3;
    (after <= end).then(|| (&datagram[start..start + len], after))
}

/// Whether a datagram nests bundles or arrays deeper than `MAX_NESTING`. Checked on the raw
/// bytes, before decoding builds the nested values.
fn nests_too_deep(datagram: &[u8]) -> bool {
    let mut pending = vec![(0, datagram.len(), 0)];
    while let Some((start, end, depth)) = pending.pop() {
        if depth > MAX_NESTING {
            return true;
        }
        let Some((name, after)) = string_at(datagram, start, end) else {
            continue;
        };
        if name == b"#bundle" {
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

/// Add the messages in `packet` to `out`, flattening nested bundles.
fn unfold(packet: OscPacket, from: SocketAddr, out: &mut Vec<ReceivedOscMessage>) {
    match packet {
        OscPacket::Message(message) => out.push(ReceivedOscMessage { message, from }),
        OscPacket::Bundle(bundle) => {
            for packet in bundle.content {
                unfold(packet, from, out);
            }
        }
    }
}

impl OscState {
    /// Bind the receive socket on all interfaces, replacing any previous one once the new
    /// one is bound. Port 0 picks a free port. Returns the port actually bound.
    fn listen(&mut self, port: u16) -> Result<u16> {
        let failed = |e: std::io::Error| ProcessingError::OscListenFailed(port, e.to_string());
        if port != 0
            && let Some(receiver) = &self.receiver
            && receiver.local_addr().map_err(failed)?.port() == port
        {
            return Ok(port);
        }
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).map_err(failed)?;
        // Reads happen once per frame and must never stall the sketch.
        socket.set_nonblocking(true).map_err(failed)?;
        let bound = socket.local_addr().map_err(failed)?.port();
        self.receiver = Some(socket);
        Ok(bound)
    }

    fn stop(&mut self) {
        self.receiver = None;
    }

    fn read(&mut self) -> Result<Vec<ReceivedOscMessage>> {
        self.read_up_to(MAX_DATAGRAMS_PER_READ)
    }

    /// Take up to `limit` pending datagrams, unfolding bundles into their messages. The rest
    /// stay queued.
    fn read_up_to(&mut self, limit: usize) -> Result<Vec<ReceivedOscMessage>> {
        let socket = self
            .receiver
            .as_ref()
            .ok_or(ProcessingError::OscNotListening)?;
        let mut received = Vec::new();
        for _ in 0..limit {
            let (len, from) = match socket.recv_from(&mut self.buf) {
                Ok(r) => r,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                // Windows reports an ICMP port-unreachable from an earlier send this way.
                Err(e) if e.kind() == ErrorKind::ConnectionReset => continue,
                Err(e) => return Err(ProcessingError::OscReceiveFailed(e.to_string())),
            };
            if nests_too_deep(&self.buf[..len]) {
                warn!("Ignoring OSC packet from {from}: nested more than {MAX_NESTING} deep");
                continue;
            }
            match decoder::decode_udp(&self.buf[..len]) {
                Ok((_, packet)) => unfold(packet, from, &mut received),
                // One bad packet shouldn't hide the ones queued behind it.
                Err(e) => warn!("Ignoring malformed OSC packet from {from}: {e:?}"),
            }
        }
        Ok(received)
    }

    /// Sends from the listening port when there is one, so peers that reply to the
    /// source address reach us. Returns the receiver address.
    fn send(&mut self, host: &str, port: u16, message: OscMessage) -> Result<SocketAddr> {
        let failed = |e: String| ProcessingError::OscSendFailed(e);
        verify_address_pattern(&message.addr)
            .map_err(|_| ProcessingError::OscInvalidAddress(message.addr.clone()))?;
        let bytes =
            encoder::encode(&OscPacket::Message(message)).map_err(|e| failed(format!("{e:?}")))?;
        let to = resolve_ipv4(host, port).map_err(failed)?;
        let socket = match &self.receiver {
            Some(receiver) => receiver,
            None => {
                if self.sender.is_none() {
                    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
                        .map_err(|e| failed(e.to_string()))?;
                    self.sender = Some(socket);
                }
                self.sender.as_ref().expect("sender was just created")
            }
        };
        socket
            .send_to(&bytes, to)
            .map_err(|e| failed(e.to_string()))?;
        Ok(to)
    }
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

fn with_state<T>(f: impl FnOnce(&mut OscState) -> Result<T>) -> Result<T> {
    app_mut(|app| f(&mut app.world_mut().resource_mut::<OscState>()))
}

/// Start listening for OSC messages on `port` (all network interfaces).
/// Calling it again switches to the new port. Returns the bound port, which
/// is useful when passing 0 to let the system choose.
#[cfg(not(target_arch = "wasm32"))]
pub fn osc_listen(port: u16) -> Result<u16> {
    with_state(|state| state.listen(port))
}

/// Stop listening and close the receive socket.
#[cfg(not(target_arch = "wasm32"))]
pub fn osc_stop() -> Result<()> {
    with_state(|state| {
        state.stop();
        Ok(())
    })
}

/// The messages received since the last call, oldest first, from at most 1024 datagrams; any
/// more wait for the next call. Messages inside bundles are returned individually.
#[cfg(not(target_arch = "wasm32"))]
pub fn osc_read() -> Result<Vec<ReceivedOscMessage>> {
    with_state(|state| state.read())
}

/// Send one message, e.g. `osc_send("127.0.0.1", 9000, "/xy", vec![OscType::Float(0.5)])`.
/// Returns the receiver address, with `host` looked up (e.g. `127.0.0.1:9000`).
#[cfg(not(target_arch = "wasm32"))]
pub fn osc_send(host: &str, port: u16, address: &str, args: Vec<OscType>) -> Result<SocketAddr> {
    let message = OscMessage {
        addr: address.to_string(),
        args,
    };
    with_state(|state| state.send(host, port, message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosc::{OscBundle, OscTime};
    use std::time::{Duration, Instant};

    /// Loopback delivery is fast but not instant, so poll briefly.
    fn read_until(state: &mut OscState, count: usize) -> Vec<ReceivedOscMessage> {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut got = Vec::new();
        while got.len() < count && Instant::now() < deadline {
            got.extend(state.read().unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
        got
    }

    fn msg(addr: &str, args: Vec<OscType>) -> OscMessage {
        OscMessage {
            addr: addr.into(),
            args,
        }
    }

    #[test]
    fn formats_messages_as_text() {
        let args = vec![
            OscType::Int(1),
            OscType::Float(0.52),
            OscType::String("hi".into()),
            OscType::Bool(true),
            OscType::Nil,
            OscType::Blob(vec![1, 2]),
            OscType::Array(OscArray {
                content: vec![OscType::Int(1), OscType::Double(2.5)],
            }),
        ];
        assert_eq!(
            osc_message_text(&msg("/mix", args)),
            r#"/mix 1 0.52 "hi" true nil <2 bytes> [1 2.5]"#
        );
        assert_eq!(osc_message_text(&msg("/empty", vec![])), "/empty");
    }

    #[test]
    fn localhost_resolves_to_ipv4() {
        let addr = resolve_ipv4("localhost", 9000).unwrap();
        assert_eq!(addr, "127.0.0.1:9000".parse().unwrap());
        assert!(resolve_ipv4("::1", 9000).is_err());
    }

    #[test]
    fn sends_and_receives_over_loopback() {
        let mut state = OscState::default();
        let port = state.listen(0).unwrap();

        let args = vec![
            OscType::Int(1),
            OscType::Float(0.5),
            OscType::String("hi".into()),
        ];
        state
            .send("127.0.0.1", port, msg("/test", args.clone()))
            .unwrap();

        let got = read_until(&mut state, 1);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].message.addr, "/test");
        assert_eq!(got[0].message.args, args);
        assert!(got[0].from.ip().is_loopback());
    }

    #[test]
    fn read_with_nothing_pending_returns_immediately() {
        let mut state = OscState::default();
        state.listen(0).unwrap();
        assert!(state.read().unwrap().is_empty());
    }

    #[test]
    fn bundles_are_flattened() {
        let from: SocketAddr = "127.0.0.1:9000".parse().unwrap();
        let bundle = OscPacket::Bundle(OscBundle {
            timetag: OscTime::from((0, 1)),
            content: vec![
                OscPacket::Message(msg("/a", vec![])),
                OscPacket::Bundle(OscBundle {
                    timetag: OscTime::from((0, 1)),
                    content: vec![OscPacket::Message(msg("/b", vec![]))],
                }),
            ],
        });
        let mut out = Vec::new();
        unfold(bundle, from, &mut out);
        let addrs: Vec<_> = out.iter().map(|r| r.message.addr.as_str()).collect();
        assert_eq!(addrs, ["/a", "/b"]);
    }

    fn nested_bundle(depth: usize) -> Vec<u8> {
        let mut packet = encoder::encode(&OscPacket::Message(msg("/deep", vec![]))).unwrap();
        for _ in 0..depth {
            let mut bundle = b"#bundle\0".to_vec();
            bundle.extend([0, 0, 0, 0, 0, 0, 0, 1]);
            bundle.extend((packet.len() as u32).to_be_bytes());
            bundle.extend(packet);
            packet = bundle;
        }
        packet
    }

    fn nested_array(depth: usize) -> OscType {
        let mut value = OscType::Int(1);
        for _ in 0..depth {
            value = OscType::Array(OscArray {
                content: vec![value],
            });
        }
        value
    }

    #[test]
    fn deep_nesting_is_found_in_the_bytes() {
        assert!(!nests_too_deep(&nested_bundle(MAX_NESTING)));
        assert!(nests_too_deep(&nested_bundle(MAX_NESTING + 1)));
        assert!(nests_too_deep(&nested_bundle(3000)));

        let encode = |depth| {
            encoder::encode(&OscPacket::Message(msg("/a", vec![nested_array(depth)]))).unwrap()
        };
        assert!(!nests_too_deep(&encode(MAX_NESTING)));
        assert!(nests_too_deep(&encode(MAX_NESTING + 1)));

        assert!(!nests_too_deep(b""));
        assert!(!nests_too_deep(b"#bundle\0\0\0"));
        assert!(!nests_too_deep(&[b'/'; 64]));
    }

    fn bundle_depth(packet: &OscPacket) -> usize {
        match packet {
            OscPacket::Message(_) => 0,
            OscPacket::Bundle(bundle) => {
                1 + bundle.content.iter().map(bundle_depth).max().unwrap_or(0)
            }
        }
    }

    /// A bundle whose first element has an odd size, so the nested bundle after it starts off
    /// the four-byte grid and its tag is padded from the start of the datagram.
    fn misaligned_bundle(depth: usize) -> Vec<u8> {
        let mut first = encoder::encode(&OscPacket::Message(msg("/a", vec![]))).unwrap();
        first.push(0);
        let inner = nested_bundle(depth);

        let mut nested = b"#bundle\0\0\0\0".to_vec();
        nested.extend([0, 0, 0, 0, 0, 0, 0, 1]);
        nested.extend((inner.len() as u32).to_be_bytes());
        nested.extend(inner);

        let mut packet = b"#bundle\0".to_vec();
        packet.extend([0, 0, 0, 0, 0, 0, 0, 1]);
        packet.extend((first.len() as u32).to_be_bytes());
        packet.extend(first);
        packet.extend((nested.len() as u32).to_be_bytes());
        packet.extend(nested);
        packet
    }

    #[test]
    fn nesting_is_found_where_the_decoder_finds_it() {
        let shallow = misaligned_bundle(2);
        let (_, decoded) = decoder::decode_udp(&shallow).unwrap();
        assert_eq!(bundle_depth(&decoded), 4);
        assert!(!nests_too_deep(&shallow));

        let deep = misaligned_bundle(MAX_NESTING);
        let (_, decoded) = decoder::decode_udp(&deep).unwrap();
        assert!(bundle_depth(&decoded) > MAX_NESTING);
        assert!(nests_too_deep(&deep));
    }

    #[test]
    fn deeply_nested_packets_are_dropped() {
        let mut state = OscState::default();
        let port = state.listen(0).unwrap();
        let to = (Ipv4Addr::LOCALHOST, port);
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        socket.send_to(&nested_bundle(400), to).unwrap();
        let shallow = encoder::encode(&OscPacket::Message(msg("/shallow", vec![]))).unwrap();
        socket.send_to(&shallow, to).unwrap();
        let mut got = read_until(&mut state, 1);
        std::thread::sleep(Duration::from_millis(50));
        got.extend(state.read().unwrap());
        let addrs: Vec<_> = got.iter().map(|r| r.message.addr.as_str()).collect();
        assert_eq!(addrs, ["/shallow"]);
    }

    #[test]
    fn a_read_leaves_what_is_over_its_limit_queued() {
        let mut state = OscState::default();
        let port = state.listen(0).unwrap();
        for n in 0..5 {
            let args = vec![OscType::Int(n)];
            state.send("127.0.0.1", port, msg("/n", args)).unwrap();
        }
        std::thread::sleep(Duration::from_millis(100));

        let first = state.read_up_to(3).unwrap();
        let rest = state.read_up_to(3).unwrap();
        let numbers = |got: &[ReceivedOscMessage]| -> Vec<OscType> {
            got.iter().map(|r| r.message.args[0].clone()).collect()
        };
        assert_eq!(numbers(&first), [0, 1, 2].map(OscType::Int));
        assert_eq!(numbers(&rest), [3, 4].map(OscType::Int));
    }

    #[test]
    fn listening_again_on_the_same_port_keeps_the_socket() {
        let mut state = OscState::default();
        let port = state.listen(0).unwrap();
        state
            .send("127.0.0.1", port, msg("/queued", vec![]))
            .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(state.listen(port).unwrap(), port);
        let got = state.read().unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].message.addr, "/queued");
    }

    #[test]
    fn a_failed_listen_keeps_the_old_socket() {
        let mut state = OscState::default();
        let port = state.listen(0).unwrap();
        let taken = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let taken_port = taken.local_addr().unwrap().port();
        assert!(state.listen(taken_port).is_err());
        state
            .send("127.0.0.1", port, msg("/still", vec![]))
            .unwrap();
        assert_eq!(read_until(&mut state, 1).len(), 1);
    }

    #[test]
    fn sends_from_the_listening_port() {
        let mut a = OscState::default();
        let mut b = OscState::default();
        let a_port = a.listen(0).unwrap();
        let b_port = b.listen(0).unwrap();
        a.send("127.0.0.1", b_port, msg("/ping", vec![])).unwrap();
        let got = read_until(&mut b, 1);
        assert_eq!(got[0].from.port(), a_port);
    }

    #[test]
    fn receives_datagrams_larger_than_the_mtu() {
        let mut state = OscState::default();
        let port = state.listen(0).unwrap();
        let args = vec![OscType::Blob(vec![7; 8000])];
        state
            .send("127.0.0.1", port, msg("/big", args.clone()))
            .unwrap();
        let got = read_until(&mut state, 1);
        assert_eq!(got[0].message.args, args);
    }

    #[test]
    fn invalid_addresses_are_rejected() {
        let mut state = OscState::default();
        for addr in ["", "mouse", "/mouse/", "/a b"] {
            assert!(matches!(
                state.send("127.0.0.1", 9, msg(addr, vec![])),
                Err(ProcessingError::OscInvalidAddress(_))
            ));
        }
    }

    #[test]
    fn read_without_listening_is_an_error() {
        let mut state = OscState::default();
        assert!(matches!(
            state.read(),
            Err(ProcessingError::OscNotListening)
        ));
    }

    #[test]
    fn stop_closes_the_receiver() {
        let mut state = OscState::default();
        state.listen(0).unwrap();
        state.stop();
        assert!(matches!(
            state.read(),
            Err(ProcessingError::OscNotListening)
        ));
    }
}
