use napi::bindgen_prelude::{BigInt, Uint8Array};
use napi::{Error, Result};
use napi_derive::napi;
use processing::prelude::*;

use super::{Entity, ProcessingError, check, id};

fn output(value: BigInt) -> Result<Entity> {
    let (_, bits, fits) = value.get_u64();
    check(
        Entity::try_from_bits(bits)
            .filter(|_| fits)
            .ok_or(ProcessingError::DmxNotFound),
    )
}

fn number(value: f64) -> Result<u16> {
    if value != value as u16 as f64 {
        return Err(Error::from_reason("expected an unsigned 16-bit integer"));
    }
    Ok(value as u16)
}

#[napi(js_name = "dmxArtNet")]
pub fn js_dmx_artnet(host: String, universe: f64) -> Result<BigInt> {
    check(dmx_artnet(&host, number(universe)?)).map(id)
}

#[napi(js_name = "dmxSacn")]
pub fn js_dmx_sacn(universe: f64, host: Option<String>, priority: Option<f64>) -> Result<BigInt> {
    let priority = u8::try_from(number(priority.unwrap_or(100.0))?)
        .map_err(|_| Error::from_reason("invalid priority"))?;
    check(dmx_sacn(number(universe)?, host.as_deref(), priority)).map(id)
}

#[napi(js_name = "dmxGet")]
pub fn js_dmx_get(handle: BigInt, channel: f64) -> Result<u8> {
    check(dmx_get(output(handle)?, number(channel)?))
}

#[napi(js_name = "dmxWrite")]
pub fn js_dmx_write(handle: BigInt, channel: f64, values: Uint8Array) -> Result<()> {
    check(dmx_write(output(handle)?, number(channel)?, &values))
}

#[napi(js_name = "dmxClear")]
pub fn js_dmx_clear(handle: BigInt) -> Result<()> {
    check(dmx_clear(output(handle)?))
}

#[napi(js_name = "dmxSend")]
pub fn js_dmx_send(handle: BigInt) -> Result<()> {
    check(dmx_send(output(handle)?))
}

#[napi(js_name = "dmxDestroy")]
pub fn js_dmx_destroy(handle: BigInt) -> Result<()> {
    check(dmx_destroy(output(handle)?))
}
