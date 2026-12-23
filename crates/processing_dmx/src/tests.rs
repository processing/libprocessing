use super::*;
use std::time::Duration;

fn receiver() -> UdpSocket {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    socket
}

fn read(socket: &UdpSocket) -> Vec<u8> {
    let mut buf = [0; 1024];
    let n = socket.recv(&mut buf).unwrap();
    buf[..n].to_vec()
}

#[test]
fn writes_are_one_based_and_atomic() {
    processing_core::set_app(App::new());
    let a = dmx_artnet("127.0.0.1", 0).unwrap();
    let b = dmx_sacn(1, Some("127.0.0.1"), 100).unwrap();
    dmx_write(a, 1, &[42; 512]).unwrap();
    dmx_write(a, 511, &[11, 12]).unwrap();
    assert!(dmx_write(a, 512, &[1, 2]).is_err());
    assert!(dmx_write(a, 0, &[1]).is_err());
    assert!(dmx_get(a, 513).is_err());
    assert_eq!(dmx_get(a, 1).unwrap(), 42);
    assert_eq!(dmx_get(a, 511).unwrap(), 11);
    assert_eq!(dmx_get(a, 512).unwrap(), 12);
    assert_eq!(dmx_get(b, 1).unwrap(), 0);
    dmx_clear(a).unwrap();
    assert_eq!(dmx_get(a, 512).unwrap(), 0);
    dmx_destroy(a).unwrap();
    assert!(dmx_write(a, 1, &[42]).is_err());
    assert!(dmx_send(a).is_err());
    assert!(dmx_destroy(a).is_err());
    dmx_destroy(b).unwrap();
    processing_core::take_app();
}

#[test]
fn rejects_invalid_addresses_and_priorities() {
    assert!(DmxOutput::artnet("127.0.0.1", 32768).is_err());
    assert!(DmxOutput::sacn(0, None, 100).is_err());
    assert!(DmxOutput::sacn(64000, None, 100).is_err());
    assert!(DmxOutput::sacn(packet::E131_DISCOVERY_UNIVERSE, None, 100).is_err());
    assert!(DmxOutput::sacn(1, None, 201).is_err());
}

#[test]
fn only_send_submits_a_complete_artdmx_frame() {
    let socket = receiver();
    processing_core::set_app(App::new());
    let output = DmxOutput::new(
        socket.local_addr().unwrap(),
        Protocol::ArtNet(0x1234u16.try_into().unwrap()),
    )
    .unwrap();
    let id = spawn(output).unwrap();
    dmx_write(id, 1, &[10, 20]).unwrap();
    app_mut(|app| {
        app.update();
        app.update();
        Ok(())
    })
    .unwrap();
    dmx_write(id, 512, &[30]).unwrap();
    dmx_send(id).unwrap();
    dmx_clear(id).unwrap();
    dmx_send(id).unwrap();
    let first = read(&socket);
    assert_eq!(first.len(), 530);
    assert_eq!(&first[..12], b"Art-Net\0\0P\0\x0e");
    assert_eq!(&first[14..20], &[0x34, 0x12, 2, 0, 10, 20]);
    assert_eq!(first[529], 30);
    let next = read(&socket);
    assert_eq!(next[12], first[12] + 1);
    assert_eq!(&next[18..], &[0; 512]);
    processing_core::take_app();
}

#[test]
fn sacn_preserves_source_and_terminates_on_close() {
    let socket = receiver();
    let mut output = DmxOutput::sacn(63999, Some("127.0.0.1"), 200).unwrap();
    output.destination = socket.local_addr().unwrap();
    let mut channels = DmxChannels::default();
    channels.write(1, &[255]).unwrap();
    channels.write(512, &[19]).unwrap();
    output.send(&channels).unwrap();
    drop(output);
    let mut cid = None;
    for seq in 1..=4 {
        let bytes = read(&socket);
        let packet = AcnRootLayerProtocol::parse(&bytes).unwrap();
        assert_eq!(*cid.get_or_insert(packet.pdu.cid), packet.pdu.cid);
        let E131RootLayerData::DataPacket(frame) = packet.pdu.data else {
            panic!("expected DMX")
        };
        assert_eq!(frame.universe, 63999);
        assert_eq!(frame.priority, 200);
        assert_eq!(frame.sequence_number, seq);
        assert_eq!(frame.stream_terminated, seq > 1);
        let values = frame.data.property_values;
        assert_eq!(values[0], 0);
        if seq == 1 {
            assert_eq!(values.len(), 513);
            assert_eq!(values[1], 255);
            assert_eq!(values[512], 19);
        }
    }
}
