use super::{check, ent, id};
use napi::Result;
use napi::bindgen_prelude::{BigInt, Uint8Array};
use napi_derive::napi;
use processing::prelude::*;

#[napi(js_name = "serialList")]
pub fn js_serial_list() -> Result<Vec<String>> {
    check(serial_list())
}

#[napi(js_name = "serialCreate")]
pub fn js_serial_create(name: String, baud_rate: u32) -> Result<BigInt> {
    check(serial_create(&name, baud_rate)).map(id)
}

#[napi(js_name = "serialCreateWithFormat")]
pub fn js_serial_create_with_format(
    name: String,
    baud_rate: u32,
    parity: String,
    data_bits: u8,
    stop_bits: u8,
) -> Result<BigInt> {
    check(serial_create_with_format(
        &name, baud_rate, &parity, data_bits, stop_bits,
    ))
    .map(id)
}

#[napi(js_name = "serialError")]
pub fn js_serial_error(port: BigInt) -> Result<Option<String>> {
    Ok(match check(serial_status(ent(port)))? {
        SerialStatus::Connected => None,
        SerialStatus::Disconnected(reason) => Some(reason),
    })
}

#[napi(js_name = "serialAvailable")]
pub fn js_serial_available(port: BigInt) -> Result<u32> {
    check(serial_available(ent(port))).map(|n| n as u32)
}

#[napi(js_name = "serialReadBytes")]
pub fn js_serial_read_bytes(port: BigInt, maximum: Option<u32>) -> Result<Uint8Array> {
    check(serial_read_bytes_max(
        ent(port),
        maximum.unwrap_or(u32::MAX) as usize,
    ))
    .map(Into::into)
}

#[napi(js_name = "serialReadBytesUntil")]
pub fn js_serial_read_bytes_until(port: BigInt, delimiter: u8) -> Result<Option<Uint8Array>> {
    check(serial_read_bytes_until(ent(port), delimiter)).map(|bytes| bytes.map(Into::into))
}

#[napi(js_name = "serialWrite")]
pub fn js_serial_write(port: BigInt, bytes: Uint8Array) -> Result<()> {
    check(serial_write(ent(port), &bytes))
}

#[napi(js_name = "serialBuffer")]
pub fn js_serial_buffer(port: BigInt, size: u32) -> Result<()> {
    check(serial_buffer(ent(port), size as usize))
}

#[napi(js_name = "serialBufferUntil")]
pub fn js_serial_buffer_until(port: BigInt, delimiter: u8) -> Result<()> {
    check(serial_buffer_until(ent(port), delimiter))
}

#[napi(js_name = "serialTakeReady")]
pub fn js_serial_take_ready(port: BigInt) -> Result<bool> {
    check(serial_take_ready(ent(port)))
}

#[napi(js_name = "serialActive")]
pub fn js_serial_active(port: BigInt) -> Result<bool> {
    check(serial_active(ent(port)))
}

#[napi(js_name = "serialLast")]
pub fn js_serial_last(port: BigInt) -> Result<Option<u8>> {
    check(serial_last(ent(port)))
}

#[napi(js_name = "serialRead")]
pub fn js_serial_read(port: BigInt) -> Result<Option<u8>> {
    check(serial_read(ent(port)))
}

#[napi(js_name = "serialClear")]
pub fn js_serial_clear(port: BigInt) -> Result<()> {
    check(serial_clear(ent(port)))
}

#[napi(js_name = "serialDestroy")]
pub fn js_serial_destroy(port: BigInt) -> Result<()> {
    check(serial_destroy(ent(port)))
}
