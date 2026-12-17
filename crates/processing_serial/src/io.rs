use std::io::{self, Read, Write};
use std::thread::{self, JoinHandle};

use bevy::prelude::Component;
use crossbeam_channel::{Receiver, Sender, TryRecvError, TrySendError, bounded};
use processing_core::error::{ProcessingError, Result};
use serialport::SerialPort;

use super::{SerialBuffer, SerialStatus};

const MAX_WRITE: usize = 64 * 1024;
const READ_QUEUE: usize = 256;
const WRITE_QUEUE: usize = 16;

#[derive(Component)]
#[require(SerialBuffer, SerialStatus)]
pub(crate) struct SerialIo {
    incoming: Receiver<Vec<u8>>,
    outgoing: Option<Sender<Vec<u8>>>,
    worker: Option<JoinHandle<io::Result<()>>>,
}

impl SerialIo {
    pub fn start(port: Box<dyn SerialPort>) -> io::Result<Self> {
        let (send, incoming) = bounded(READ_QUEUE);
        let (outgoing, receive) = bounded(WRITE_QUEUE);
        let worker = thread::Builder::new()
            .name("processing-serial".into())
            .spawn(move || run(port, send, receive))?;
        Ok(Self {
            incoming,
            outgoing: Some(outgoing),
            worker: Some(worker),
        })
    }

    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        if bytes.len() > MAX_WRITE {
            return Err(ProcessingError::SerialWriteTooLarge(MAX_WRITE));
        }
        let sender = self
            .outgoing
            .as_ref()
            .ok_or(ProcessingError::SerialDisconnected)?;
        sender.try_send(bytes.to_vec()).map_err(|err| match err {
            TrySendError::Full(_) => ProcessingError::SerialWriteQueueFull,
            TrySendError::Disconnected(_) => ProcessingError::SerialDisconnected,
        })
    }

    // Bound work per flush even under continuous input.
    pub fn pending(&self) -> impl Iterator<Item = Vec<u8>> + '_ {
        self.incoming.try_iter().take(READ_QUEUE)
    }

    pub fn finished(&self) -> bool {
        self.worker.as_ref().is_some_and(JoinHandle::is_finished) && self.incoming.is_empty()
    }

    pub fn stop(&mut self) {
        self.outgoing.take();
    }

    pub fn close(&mut self) -> io::Result<()> {
        self.stop();
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| io::Error::other("serial worker panicked"))??;
        }
        Ok(())
    }
}

impl Drop for SerialIo {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

fn run(
    mut port: Box<dyn SerialPort>,
    incoming: Sender<Vec<u8>>,
    outgoing: Receiver<Vec<u8>>,
) -> io::Result<()> {
    let mut bytes = [0; 4096];
    loop {
        match outgoing.try_recv() {
            Ok(data) => port.write_all(&data)?,
            Err(TryRecvError::Disconnected) => return Ok(()),
            Err(TryRecvError::Empty) => {}
        }
        match port.read(&mut bytes) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "serial port closed",
                ));
            }
            Ok(n) => incoming
                .try_send(bytes[..n].to_vec())
                .map_err(|_| io::Error::other("serial receive queue overflow"))?,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                        | io::ErrorKind::WouldBlock
                ) => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(all(test, unix))]
impl SerialIo {
    pub fn has_pending(&self) -> bool {
        !self.incoming.is_empty()
    }
}
