use super::*;

#[test]
fn incomplete_records_survive_reads_and_delimiters_are_included() {
    let mut buffer = SerialBuffer::default();
    buffer.append(b"part");
    assert_eq!(buffer.read_bytes_until(b'\n'), None);
    buffer.append(b"ial\nnext\n");
    assert_eq!(buffer.read_bytes_until(b'\n').unwrap(), b"partial\n");
    assert_eq!(buffer.read_bytes_until(b'\n').unwrap(), b"next\n");
    assert_eq!(buffer.read(), None);
}

#[test]
fn byte_reads_preserve_order_and_last_discards_older_data() {
    let mut buffer = SerialBuffer::default();
    buffer.append(&[0, 1, 2, 3, 255]);
    assert_eq!(buffer.read(), Some(0));
    assert_eq!(buffer.read_bytes(2), [1, 2]);
    assert_eq!(buffer.last(), Some(255));
    assert_eq!(buffer.last(), None);
    buffer.append(&[1, 2]);
    buffer.clear();
    assert_eq!(buffer.available(), 0);
}

#[cfg(unix)]
mod native {
    use super::*;
    use serialport::{SerialPort, TTYPort};
    use std::io::{Read, Write};
    use std::time::Instant;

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
            SerialPlugin,
        ));
        app.finish();
        app.cleanup();
        app.update();
        processing_core::set_app(app);
    }

    fn pair() -> (TTYPort, Entity) {
        // ptsname can return shared storage.
        static PAIR: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = PAIR.lock().unwrap();
        let (mut master, slave) = TTYPort::pair().unwrap();
        master.set_timeout(Duration::from_secs(2)).unwrap();
        let path = slave.name().unwrap();
        drop(slave);
        // Skip IOSSIOSPEED on Apple PTYs.
        let baud = if cfg!(target_vendor = "apple") {
            0
        } else {
            9600
        };
        (master, serial_create(&path, baud).unwrap())
    }

    fn wait_for(mut condition: impl FnMut() -> bool) {
        let start = Instant::now();
        while !condition() {
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "serial I/O timed out"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn independent_ports_can_be_polled_without_updates() {
        setup();
        let (mut a, first) = pair();
        let (mut b, second) = pair();
        a.write_all(b"hello").unwrap();
        b.write_all(&[0, 255]).unwrap();
        wait_for(|| {
            serial_available(first).unwrap() == 5 && serial_available(second).unwrap() == 2
        });
        assert_eq!(serial_read_bytes_until(first, b'\n').unwrap(), None);
        a.write_all(b"\n").unwrap();
        wait_for(|| serial_available(first).unwrap() == 6);
        assert_eq!(
            serial_read_bytes_until(first, b'\n').unwrap().unwrap(),
            b"hello\n"
        );
        assert_eq!(serial_read_bytes(second).unwrap(), [0, 255]);
        serial_destroy(first).unwrap();
        assert!(matches!(
            serial_available(first),
            Err(ProcessingError::SerialNotFound)
        ));
        assert!(matches!(
            serial_write(second, &vec![0; 65537]),
            Err(ProcessingError::SerialWriteTooLarge(_))
        ));
        serial_write(second, b"ping").unwrap();
        let mut received = [0; 4];
        b.read_exact(&mut received).unwrap();
        assert_eq!(&received, b"ping");
        serial_destroy(second).unwrap();
        processing_core::take_app();
    }

    #[test]
    fn readiness_is_per_port_and_survives_render_updates() {
        setup();
        let (mut a, first) = pair();
        let (mut b, second) = pair();
        serial_buffer_until(first, b'\n').unwrap();
        assert!(serial_buffer(second, 0).is_err());
        serial_buffer(second, 3).unwrap();
        a.write_all(b"a").unwrap();
        b.write_all(b"12").unwrap();
        wait_for(|| {
            serial_available(first).unwrap() == 1 && serial_available(second).unwrap() == 2
        });
        assert!(!serial_take_ready(first).unwrap());
        assert!(!serial_take_ready(second).unwrap());
        a.write_all(b"\nb\n").unwrap();
        wait_for(|| serial_available(first).unwrap() == 4);
        processing_input::input_flush().unwrap();
        app_mut(|app| {
            let messages = app.world().resource::<Messages<SerialReady>>();
            assert_eq!(
                messages
                    .get_cursor()
                    .read(messages)
                    .map(|m| m.0)
                    .collect::<Vec<_>>(),
                [first]
            );
            app.update();
            app.update();
            Ok(())
        })
        .unwrap();
        assert!(serial_take_ready(first).unwrap());
        assert!(!serial_take_ready(first).unwrap());
        assert!(serial_read_bytes_until_max(first, b'\n', 1).is_err());
        assert_eq!(
            serial_read_bytes_until(first, b'\n').unwrap().unwrap(),
            b"a\n"
        );
        assert!(serial_take_ready(first).unwrap());
        serial_clear(first).unwrap();
        assert!(!serial_take_ready(first).unwrap());
        assert!(!serial_take_ready(second).unwrap());
        b.write_all(b"3").unwrap();
        wait_for(|| serial_take_ready(second).unwrap());
        assert_eq!(serial_read_bytes(second).unwrap(), b"123");
        processing_core::take_app();
    }

    #[test]
    fn idle_polls_leave_bevy_change_detection_alone() {
        setup();
        let (_master, port) = pair();
        app_mut(|app| {
            app.world_mut().clear_trackers();
            Ok(())
        })
        .unwrap();
        assert!(!serial_take_ready(port).unwrap());
        assert_eq!(serial_available(port).unwrap(), 0);
        assert_eq!(serial_read(port).unwrap(), None);
        assert_eq!(serial_read_bytes_until(port, b'\n').unwrap(), None);
        assert!(serial_active(port).unwrap());
        app_mut(|app| {
            let world = app.world_mut();
            let mut changed = world
                .query_filtered::<Entity, Or<(Changed<SerialBuffer>, Changed<SerialStatus>)>>();
            assert!(changed.iter(world).next().is_none());
            Ok(())
        })
        .unwrap();
        processing_core::take_app();
    }

    #[test]
    fn render_updates_do_not_advance_serial_input() {
        setup();
        let (mut master, port) = pair();
        master.write_all(b"x").unwrap();
        // Polling the public API would drain the queue.
        wait_for(|| {
            app_mut(|app| Ok(app.world().get::<SerialIo>(port).unwrap().has_pending())).unwrap()
        });
        let snapshot = || {
            app_mut(|app| Ok(app.world().get::<SerialBuffer>(port).unwrap().available())).unwrap()
        };
        let pump = || {
            app_mut(|app| {
                app.update();
                app.update();
                Ok(())
            })
            .unwrap()
        };
        pump();
        assert_eq!(snapshot(), 0);
        processing_input::input_flush().unwrap();
        assert_eq!(snapshot(), 1);
        pump();
        processing_input::input_flush().unwrap();
        assert_eq!(serial_read_bytes(port).unwrap(), b"x");
        drop(master);
        wait_for(|| !serial_active(port).unwrap());
        assert!(serial_write(port, b"closed").is_err());
        serial_destroy(port).unwrap();
        processing_core::take_app();
    }
}
