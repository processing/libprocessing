use super::*;
use rosc::{OscBundle, OscTime};
use std::time::{Duration, Instant};

fn setup() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::input::InputPlugin,
        bevy::window::WindowPlugin {
            primary_window: None,
            exit_condition: bevy::window::ExitCondition::DontExit,
            ..default()
        },
        processing_input::InputPlugin,
        OscPlugin,
    ));
    app.finish();
    app.cleanup();
    app.update();
    processing_core::set_app(app);
}

fn read_until(entity: Entity, count: usize) -> Vec<ReceivedOscMessage> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut got = Vec::new();
    while got.len() < count && Instant::now() < deadline {
        got.extend(osc_read(entity).unwrap());
        std::thread::yield_now();
    }
    assert_eq!(got.len(), count);
    got
}

fn deliver(entity: Entity, packet: &[u8]) {
    let to = (Ipv4Addr::LOCALHOST, osc_local_port(entity).unwrap());
    UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .send_to(packet, to)
        .unwrap();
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

    let encode =
        |depth| encoder::encode(&OscPacket::Message(msg("/a", vec![nested_array(depth)]))).unwrap();
    assert!(!nests_too_deep(&encode(MAX_NESTING)));
    assert!(nests_too_deep(&encode(MAX_NESTING + 1)));

    assert!(!nests_too_deep(b""));
    assert!(!nests_too_deep(b"#bundle\0\0\0"));
    assert!(!nests_too_deep(&[b'/'; 64]));
}

fn bundle_depth(packet: &OscPacket) -> usize {
    match packet {
        OscPacket::Message(_) => 0,
        OscPacket::Bundle(bundle) => 1 + bundle.content.iter().map(bundle_depth).max().unwrap_or(0),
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
fn empty_bundles_count_toward_depth() {
    let mut packet = OscPacket::Bundle(OscBundle {
        timetag: (0, 1).into(),
        content: vec![],
    });
    for _ in 1..=MAX_NESTING {
        packet = OscPacket::Bundle(OscBundle {
            timetag: (0, 1).into(),
            content: vec![packet],
        });
    }
    assert!(nests_too_deep(&encoder::encode(&packet).unwrap()));
}

#[test]
fn endpoints_reply_from_their_bound_port() {
    setup();
    let a = osc_bind(0).unwrap();
    let b = osc_bind(0).unwrap();
    let (pa, pb) = (osc_local_port(a).unwrap(), osc_local_port(b).unwrap());
    assert_ne!(pa, pb);
    assert!(osc_read(a).unwrap().is_empty());
    assert!(osc_bind(pa).is_err());
    let args = vec![
        OscType::Int(1),
        OscType::Float(0.5),
        OscType::String("hi".into()),
        OscType::Blob(vec![7; 8000]),
    ];
    osc_send(a, "localhost", pb, "/ping", args.clone()).unwrap();
    let ping = read_until(b, 1).pop().unwrap();
    assert_eq!(ping.from.port(), pa);
    assert_eq!(ping.message, msg("/ping", args));
    assert!(osc_read(a).unwrap().is_empty());
    osc_send(b, "127.0.0.1", ping.from.port(), "/pong", vec![]).unwrap();
    assert_eq!(read_until(a, 1)[0].from.port(), pb);
    osc_destroy(a).unwrap();
    assert!(matches!(osc_read(a), Err(ProcessingError::OscNotFound)));
    assert!(osc_destroy(a).is_err());
    assert_eq!(osc_local_port(b).unwrap(), pb);
    assert!(osc_bind(pa).is_ok());
    processing_core::take_app();
}

#[test]
fn invalid_addresses_are_rejected() {
    setup();
    let a = osc_bind(0).unwrap();
    for addr in ["", "mouse", "/mouse/", "/a b"] {
        assert!(matches!(
            osc_send(a, "localhost", 9, addr, vec![]),
            Err(ProcessingError::OscInvalidAddress(_))
        ));
    }
    processing_core::take_app();
}

#[test]
fn a_large_bundle_spans_reads_in_order() {
    setup();
    let osc = osc_bind(0).unwrap();
    let packet = OscPacket::Bundle(OscBundle {
        timetag: OscTime::from((0, 1)),
        content: (0..MAX_MESSAGES + 3)
            .map(|n| OscPacket::Message(msg("/n", vec![OscType::Int(n as i32)])))
            .collect(),
    });
    // This bundle exceeds the macOS UDP send limit.
    let len = encoder::encode(&packet).unwrap().len();
    app_mut(|app| {
        let mut inbox = app.world_mut().get_mut::<OscInbox>(osc).unwrap();
        inbox.push(packet, (Ipv4Addr::LOCALHOST, 9000).into(), len);
        Ok(())
    })
    .unwrap();
    let first = read_until(osc, MAX_MESSAGES);
    assert_eq!(first[0].message.args, [OscType::Int(0)]);
    assert_eq!(
        osc_read_max(osc, 1).unwrap()[0].message.args,
        [OscType::Int(MAX_MESSAGES as i32)]
    );
    assert_eq!(osc_read(osc).unwrap().len(), 2);
    processing_core::take_app();
}

#[test]
fn malformed_and_deep_packets_do_not_hide_later_messages() {
    setup();
    let osc = osc_bind(0).unwrap();
    deliver(osc, b"not OSC");
    deliver(osc, &nested_bundle(400));
    let packet = OscPacket::Bundle(OscBundle {
        timetag: (0, 1).into(),
        content: vec![
            OscPacket::Message(msg("/a", vec![])),
            OscPacket::Bundle(OscBundle {
                timetag: (0, 1).into(),
                content: vec![OscPacket::Message(msg("/b", vec![]))],
            }),
        ],
    });
    deliver(osc, &encoder::encode(&packet).unwrap());
    let got = read_until(osc, 2);
    assert_eq!(got[0].message.addr, "/a");
    assert_eq!(got[1].message.addr, "/b");
    processing_core::take_app();
}

#[test]
fn only_input_flush_advances_the_inbox() {
    setup();
    let endpoint = osc_bind(0).unwrap();
    let port = osc_local_port(endpoint).unwrap();
    osc_send(endpoint, "127.0.0.1", port, "/test", vec![]).unwrap();
    let count =
        || app_mut(|app| Ok(app.world().get::<OscInbox>(endpoint).unwrap().available())).unwrap();
    let pump = || {
        app_mut(|app| {
            app.update();
            app.update();
            Ok(())
        })
        .unwrap()
    };
    pump();
    assert_eq!(count(), 0);
    let deadline = Instant::now() + Duration::from_secs(2);
    while count() == 0 {
        assert!(Instant::now() < deadline);
        processing_input::input_flush().unwrap();
    }
    app_mut(|app| {
        let messages = app.world().resource::<Messages<OscReady>>();
        assert_eq!(
            messages
                .get_cursor()
                .read(messages)
                .map(|m| m.0)
                .collect::<Vec<_>>(),
            [endpoint]
        );
        Ok(())
    })
    .unwrap();
    pump();
    assert_eq!(count(), 1);
    assert_eq!(osc_read(endpoint).unwrap()[0].message.addr, "/test");
    assert_eq!(count(), 0);
    processing_core::take_app();
}
