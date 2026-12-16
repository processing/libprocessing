//! cargo run --example serial -- [device] [baud]
use processing::prelude::*;
use std::time::{Duration, Instant};

fn main() -> error::Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(name) = args.next() else {
        for device in serial_list()? {
            println!("{device}");
        }
        return Ok(());
    };
    let baud = args.next().map_or(Ok(9600), |s| {
        s.parse()
            .map_err(|_| error::ProcessingError::InvalidArgument(format!("invalid baud rate: {s}")))
    })?;
    init(Config::default())?;
    let result = listen(&name, baud);
    let shutdown = exit(u8::from(result.is_err()));
    result.and(shutdown)
}

fn listen(name: &str, baud: u32) -> error::Result<()> {
    let port = serial_create(name, baud)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) && serial_active(port)? {
        while let Some(line) = serial_read_bytes_until(port, b'\n')? {
            print!("{}", String::from_utf8_lossy(&line));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if let SerialStatus::Disconnected(reason) = serial_status(port)? {
        eprintln!("{reason}");
    }
    serial_destroy(port)
}
