use std::ffi::c_char;

use bevy::prelude::Entity;
use processing::prelude::{error::ProcessingError, *};

use crate::{cstr_to_str, error};

fn output(bits: u64) -> Result<Entity, ProcessingError> {
    Entity::try_from_bits(bits).ok_or(ProcessingError::DmxNotFound)
}

/// # Safety
/// host must point to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_dmx_artnet(host: *const c_char, universe: u16) -> u64 {
    error::clear_error();
    error::check(|| {
        if host.is_null() {
            return Err(ProcessingError::InvalidArgument(
                "missing Art-Net host".into(),
            ));
        }
        dmx_artnet(unsafe { cstr_to_str(host)? }, universe)
    })
    .map(Entity::to_bits)
    .unwrap_or(0)
}

/// # Safety
/// host must be null for multicast or point to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_dmx_sacn(
    universe: u16,
    host: *const c_char,
    priority: u8,
) -> u64 {
    error::clear_error();
    error::check(|| {
        let host = if host.is_null() {
            None
        } else {
            Some(unsafe { cstr_to_str(host)? })
        };
        dmx_sacn(universe, host, priority)
    })
    .map(Entity::to_bits)
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_dmx_get(id: u64, channel: u16) -> u8 {
    error::clear_error();
    error::check(|| dmx_get(output(id)?, channel)).unwrap_or_default()
}

/// # Safety
/// values must point to len readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_dmx_write(
    id: u64,
    channel: u16,
    values: *const u8,
    len: usize,
) {
    error::clear_error();
    error::check(|| {
        if values.is_null() || len > 512 {
            return Err(ProcessingError::InvalidArgument(
                "invalid DMX values".into(),
            ));
        }
        dmx_write(output(id)?, channel, unsafe {
            std::slice::from_raw_parts(values, len)
        })
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_dmx_clear(id: u64) {
    error::clear_error();
    error::check(|| dmx_clear(output(id)?));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_dmx_send(id: u64) {
    error::clear_error();
    error::check(|| dmx_send(output(id)?));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_dmx_destroy(id: u64) {
    error::clear_error();
    error::check(|| dmx_destroy(output(id)?));
}
