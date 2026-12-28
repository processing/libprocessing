use std::collections::VecDeque;

use bevy::prelude::Component;

pub(super) const MAX_BUFFER: usize = 1024 * 1024;

#[derive(Component, Default)]
pub struct SerialBuffer {
    bytes: VecDeque<u8>,
    trigger: Trigger,
    pub(super) sketch_ready: bool,
    pub(super) message_pending: bool,
}

pub(super) enum Trigger {
    Count(usize),
    Until(u8),
}

impl Default for Trigger {
    fn default() -> Self {
        Self::Count(1)
    }
}

impl SerialBuffer {
    pub(super) fn append(&mut self, chunk: &[u8]) {
        let matches = match self.trigger {
            Trigger::Count(n) => self.bytes.len() + chunk.len() >= n,
            Trigger::Until(byte) => chunk.contains(&byte),
        };
        self.sketch_ready |= matches;
        self.message_pending |= matches;
        self.bytes.extend(chunk.iter().copied());
    }

    pub(super) fn set_trigger(&mut self, trigger: Trigger) {
        self.trigger = trigger;
        self.rearm();
    }

    // A read can leave another complete record buffered.
    fn rearm(&mut self) {
        self.sketch_ready = match self.trigger {
            Trigger::Count(n) => self.bytes.len() >= n,
            Trigger::Until(byte) => self.bytes.contains(&byte),
        };
        self.message_pending = self.sketch_ready;
    }

    pub fn available(&self) -> usize {
        self.bytes.len()
    }

    pub fn read(&mut self) -> Option<u8> {
        let byte = self.bytes.pop_front()?;
        self.rearm();
        Some(byte)
    }

    pub fn read_bytes(&mut self, max: usize) -> Vec<u8> {
        let n = max.min(self.bytes.len());
        let bytes = self.bytes.drain(..n).collect();
        if n > 0 {
            self.rearm();
        }
        bytes
    }

    pub(super) fn record_len(&self, delimiter: u8) -> Option<usize> {
        self.bytes
            .iter()
            .position(|&b| b == delimiter)
            .map(|i| i + 1)
    }

    pub fn read_bytes_until(&mut self, delimiter: u8) -> Option<Vec<u8>> {
        let len = self.record_len(delimiter)?;
        Some(self.read_bytes(len))
    }

    pub fn last(&mut self) -> Option<u8> {
        let byte = self.bytes.pop_back();
        self.clear();
        byte
    }

    pub fn clear(&mut self) {
        self.bytes.clear();
        self.rearm();
    }
}
