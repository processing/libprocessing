use super::{cstr_to_str, error};
use bevy::prelude::Entity;
use processing::prelude::{error::ProcessingError, *};
use std::ffi::c_char;

fn invalid_pointer() -> ProcessingError {
    ProcessingError::InvalidArgument("null serial pointer".into())
}

unsafe fn copy_out(bytes: &[u8], dest: *mut u8, capacity: usize) -> Result<usize, ProcessingError> {
    if !bytes.is_empty() && bytes.len() <= capacity {
        if dest.is_null() {
            return Err(invalid_pointer());
        }
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), dest, bytes.len()) };
    }
    Ok(bytes.len())
}

/// Returns the byte count of NUL-terminated names. Short buffers are untouched.
///
/// # Safety
/// dest must be writable for capacity bytes, or null if capacity is zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_serial_list(dest: *mut u8, capacity: usize) -> usize {
    error::clear_error();
    error::check(|| {
        let mut bytes = Vec::new();
        for name in serial_list()? {
            bytes.extend(name.as_bytes());
            bytes.push(0);
        }
        unsafe { copy_out(&bytes, dest, capacity) }
    })
    .unwrap_or(0)
}

/// # Safety
/// name must point to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_serial_create(name: *const c_char, baud_rate: u32) -> u64 {
    error::clear_error();
    error::check(|| {
        if name.is_null() {
            return Err(invalid_pointer());
        }
        serial_create(unsafe { cstr_to_str(name)? }, baud_rate)
    })
    .map(Entity::to_bits)
    .unwrap_or(0)
}

/// # Safety
/// name and parity must point to NUL-terminated UTF-8 strings. Parity is N, E or O.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_serial_create_with_format(
    name: *const c_char,
    baud_rate: u32,
    parity: *const c_char,
    data_bits: u8,
    stop_bits: u8,
) -> u64 {
    error::clear_error();
    error::check(|| {
        if name.is_null() || parity.is_null() {
            return Err(invalid_pointer());
        }
        serial_create_with_format(
            unsafe { cstr_to_str(name)? },
            baud_rate,
            unsafe { cstr_to_str(parity)? },
            data_bits,
            stop_bits,
        )
    })
    .map(Entity::to_bits)
    .unwrap_or(0)
}

/// Size of the NUL-terminated disconnect reason, or zero if active.
///
/// # Safety
/// dest must be writable for capacity bytes, or null if capacity is zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_serial_error(
    port: u64,
    dest: *mut u8,
    capacity: usize,
) -> usize {
    error::clear_error();
    error::check(|| match serial_status(Entity::from_bits(port))? {
        SerialStatus::Connected => Ok(0),
        SerialStatus::Disconnected(reason) => {
            let mut bytes = reason.into_bytes();
            bytes.push(0);
            unsafe { copy_out(&bytes, dest, capacity) }
        }
    })
    .unwrap_or(0)
}

/// # Safety
/// dest must be writable for capacity bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_serial_read_bytes(
    port: u64,
    dest: *mut u8,
    capacity: usize,
) -> usize {
    error::clear_error();
    error::check(|| {
        if dest.is_null() && capacity > 0 {
            return Err(invalid_pointer());
        }
        let bytes = serial_read_bytes_max(Entity::from_bits(port), capacity)?;
        unsafe { copy_out(&bytes, dest, capacity) }
    })
    .unwrap_or(0)
}

/// Incomplete input returns zero. A short buffer fails without consuming input.
///
/// # Safety
/// dest must be writable for capacity bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_serial_read_bytes_until(
    port: u64,
    delimiter: u8,
    dest: *mut u8,
    capacity: usize,
) -> usize {
    error::clear_error();
    error::check(|| {
        if dest.is_null() && capacity > 0 {
            return Err(invalid_pointer());
        }
        let bytes = serial_read_bytes_until_max(Entity::from_bits(port), delimiter, capacity)?
            .unwrap_or_default();
        unsafe { copy_out(&bytes, dest, capacity) }
    })
    .unwrap_or(0)
}

/// # Safety
/// data must point to len readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_serial_write(port: u64, data: *const u8, len: usize) {
    error::clear_error();
    error::check(|| {
        if data.is_null() || len > isize::MAX as usize {
            return Err(invalid_pointer());
        }
        serial_write(Entity::from_bits(port), unsafe {
            std::slice::from_raw_parts(data, len)
        })
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_serial_buffer(port: u64, size: usize) {
    error::clear_error();
    error::check(|| serial_buffer(Entity::from_bits(port), size));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_serial_buffer_until(port: u64, delimiter: u8) {
    error::clear_error();
    error::check(|| serial_buffer_until(Entity::from_bits(port), delimiter));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_serial_available(port: u64) -> usize {
    error::clear_error();
    error::check(|| serial_available(Entity::from_bits(port))).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_serial_take_ready(port: u64) -> bool {
    error::clear_error();
    error::check(|| serial_take_ready(Entity::from_bits(port))).unwrap_or(false)
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_serial_active(port: u64) -> bool {
    error::clear_error();
    error::check(|| serial_active(Entity::from_bits(port))).unwrap_or(false)
}

/// Returns -1 when no byte is available.
#[unsafe(no_mangle)]
pub extern "C" fn processing_serial_last(port: u64) -> i32 {
    error::clear_error();
    error::check(|| serial_last(Entity::from_bits(port)))
        .flatten()
        .map(i32::from)
        .unwrap_or(-1)
}

/// Returns -1 when no byte is available.
#[unsafe(no_mangle)]
pub extern "C" fn processing_serial_read(port: u64) -> i32 {
    error::clear_error();
    error::check(|| serial_read(Entity::from_bits(port)))
        .flatten()
        .map(i32::from)
        .unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_serial_clear(port: u64) {
    error::clear_error();
    error::check(|| serial_clear(Entity::from_bits(port)));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_serial_destroy(port: u64) {
    error::clear_error();
    error::check(|| serial_destroy(Entity::from_bits(port)));
}
