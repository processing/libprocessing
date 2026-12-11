//! C ABI for `processing_audio`. Audio needs `PROCESSING_CONFIG_AUDIO_ENABLED`
//! set to `"true"` through `processing_config_set` before `processing_init`.
//!
//! Strings are written snprintf-style: up to `out_len - 1` bytes plus a NUL,
//! and the return value is the full length including the NUL.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_char;

use bevy::prelude::Entity;
use processing::prelude::{
    AudioEvent as Event, AudioNodeKind, AudioStatus, audio_connect, audio_connect_channel,
    audio_disconnect, audio_events, audio_info, audio_input, audio_jack_input, audio_jack_levels,
    audio_jack_output, audio_list_input_devices, audio_list_output_devices, audio_meter_level,
    audio_node_create, audio_node_destroy, audio_node_get, audio_node_ports, audio_node_set,
    audio_node_set_variant, audio_output, audio_restart, audio_sample_load, audio_sample_play,
    audio_sample_stop, audio_sampler_create, audio_set_block_frames, audio_set_input_device,
    audio_set_input_device_index, audio_set_output_device, audio_set_output_device_index,
    audio_set_sample_rate, audio_status, error::ProcessingError, parse_device,
};

use crate::{cstr_to_str, error};

pub const PROCESSING_AUDIO_NODE_VOLUME: u8 = 0;
pub const PROCESSING_AUDIO_NODE_VOLUME_PAN: u8 = 1;
pub const PROCESSING_AUDIO_NODE_MIX: u8 = 2;
pub const PROCESSING_AUDIO_NODE_SVF: u8 = 3;
pub const PROCESSING_AUDIO_NODE_LOWPASS: u8 = 4;
pub const PROCESSING_AUDIO_NODE_HIGHPASS: u8 = 5;
pub const PROCESSING_AUDIO_NODE_BANDPASS: u8 = 6;
pub const PROCESSING_AUDIO_NODE_FREEVERB: u8 = 7;
pub const PROCESSING_AUDIO_NODE_WHITE_NOISE: u8 = 8;
pub const PROCESSING_AUDIO_NODE_PINK_NOISE: u8 = 9;
pub const PROCESSING_AUDIO_NODE_METER: u8 = 10;

/// 0 means the call failed; check the error.
pub const PROCESSING_AUDIO_STATUS_RUNNING: u8 = 1;
pub const PROCESSING_AUDIO_STATUS_OUTPUT_LOST: u8 = 2;

/// `text` is the device name.
pub const PROCESSING_AUDIO_EVENT_OUTPUT_LOST: u8 = 1;
/// `text` is the device name.
pub const PROCESSING_AUDIO_EVENT_OUTPUT_RESTORED: u8 = 2;
/// `text` is the device name.
pub const PROCESSING_AUDIO_EVENT_INPUT_LOST: u8 = 3;
/// `text` is the device name.
pub const PROCESSING_AUDIO_EVENT_INPUT_RESTORED: u8 = 4;
/// `a` is the sample rate, `b` the block frames.
pub const PROCESSING_AUDIO_EVENT_STREAM_RESTARTED: u8 = 5;
/// `text` is the message.
pub const PROCESSING_AUDIO_EVENT_STREAM_FAILED: u8 = 6;
/// `a` is the device channels, `b` the graph channels.
pub const PROCESSING_AUDIO_EVENT_DEVICE_WIDER_THAN_GRAPH: u8 = 7;
/// `a` is 1 for an input xrun, 0 for an output xrun.
pub const PROCESSING_AUDIO_EVENT_XRUN: u8 = 8;

/// The running stream. Device names come from
/// `processing_audio_current_output_device` and `_input_device`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct AudioInfo {
    /// A `PROCESSING_AUDIO_STATUS_*` value.
    pub status: u8,
    pub sample_rate: u32,
    pub block_frames: u32,
    pub device_inputs: u32,
    pub device_outputs: u32,
    pub graph_inputs: u32,
    pub graph_outputs: u32,
    /// Seconds.
    pub input_to_output_latency: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct AudioEvent {
    /// A `PROCESSING_AUDIO_EVENT_*` value.
    pub kind: u8,
    pub a: u32,
    pub b: u32,
    /// Full length of the event's text including the NUL, or 0 when it has none.
    pub text_len: u64,
}

/// One wire from `src_port` on the source to `dst_port` on the destination.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AudioWire {
    pub src_port: u32,
    pub dst_port: u32,
}

thread_local! {
    static PENDING_EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}

fn node_kind(kind: u8) -> Result<AudioNodeKind, ProcessingError> {
    Ok(match kind {
        PROCESSING_AUDIO_NODE_VOLUME => AudioNodeKind::Volume,
        PROCESSING_AUDIO_NODE_VOLUME_PAN => AudioNodeKind::VolumePan,
        PROCESSING_AUDIO_NODE_MIX => AudioNodeKind::Mix,
        PROCESSING_AUDIO_NODE_SVF => AudioNodeKind::Svf,
        PROCESSING_AUDIO_NODE_LOWPASS => AudioNodeKind::Lowpass,
        PROCESSING_AUDIO_NODE_HIGHPASS => AudioNodeKind::Highpass,
        PROCESSING_AUDIO_NODE_BANDPASS => AudioNodeKind::Bandpass,
        PROCESSING_AUDIO_NODE_FREEVERB => AudioNodeKind::Freeverb,
        PROCESSING_AUDIO_NODE_WHITE_NOISE => AudioNodeKind::WhiteNoise,
        PROCESSING_AUDIO_NODE_PINK_NOISE => AudioNodeKind::PinkNoise,
        PROCESSING_AUDIO_NODE_METER => AudioNodeKind::Meter,
        _ => {
            return Err(ProcessingError::InvalidArgument(format!(
                "unknown audio node kind {kind}"
            )));
        }
    })
}

fn status_code(status: AudioStatus) -> u8 {
    match status {
        AudioStatus::Running => PROCESSING_AUDIO_STATUS_RUNNING,
        AudioStatus::OutputLost => PROCESSING_AUDIO_STATUS_OUTPUT_LOST,
    }
}

/// Returns the full length including the NUL.
///
/// # Safety
/// - `out` is valid for `out_len` byte writes (may be null when `out_len == 0`).
unsafe fn write_str(s: &str, out: *mut c_char, out_len: u64) -> u64 {
    if out_len > 0 {
        let n = s.len().min(out_len as usize - 1);
        unsafe {
            std::ptr::copy_nonoverlapping(s.as_ptr().cast(), out, n);
            *out.add(n) = 0;
        }
    }
    s.len() as u64 + 1
}

/// Returns the full count.
///
/// # Safety
/// - `out` is valid for `out_len` f32 writes (may be null when `out_len == 0`).
unsafe fn write_f32s(values: &[f32], out: *mut f32, out_len: u32) -> u32 {
    let n = values.len().min(out_len as usize);
    if n > 0 {
        unsafe { std::ptr::copy_nonoverlapping(values.as_ptr(), out, n) };
    }
    values.len() as u32
}

/// # Safety
/// - `wires` points to `count` readable `AudioWire`s (may be null when `count == 0`).
unsafe fn wire_pairs(wires: *const AudioWire, count: u32) -> Vec<(u32, u32)> {
    if count == 0 {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(wires, count as usize) }
        .iter()
        .map(|w| (w.src_port, w.dst_port))
        .collect()
}

// --- Devices ---

#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_output_device_count() -> u32 {
    error::clear_error();
    error::check(|| audio_list_output_devices().map(|d| d.len() as u32)).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_input_device_count() -> u32 {
    error::clear_error();
    error::check(|| audio_list_input_devices().map(|d| d.len() as u32)).unwrap_or(0)
}

/// Name of output device `index`. Returns 0 when there is no such device.
///
/// # Safety
/// - `out` is valid for `out_len` byte writes (may be null when `out_len == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_output_device_name(
    index: u32,
    out: *mut c_char,
    out_len: u64,
) -> u64 {
    error::clear_error();
    match error::check(audio_list_output_devices)
        .as_ref()
        .and_then(|d| d.get(index as usize))
    {
        Some(name) => unsafe { write_str(name, out, out_len) },
        None => 0,
    }
}

/// Name of input device `index`. Returns 0 when there is no such device.
///
/// # Safety
/// - `out` is valid for `out_len` byte writes (may be null when `out_len == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_input_device_name(
    index: u32,
    out: *mut c_char,
    out_len: u64,
) -> u64 {
    error::clear_error();
    match error::check(audio_list_input_devices)
        .as_ref()
        .and_then(|d| d.get(index as usize))
    {
        Some(name) => unsafe { write_str(name, out, out_len) },
        None => 0,
    }
}

/// `"default"` or part of a device name.
///
/// # Safety
/// - `name` is a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_set_output_device(name: *const c_char) {
    error::clear_error();
    error::check(|| {
        let name = unsafe { cstr_to_str(name) }?;
        let device = parse_device(name).ok_or_else(|| {
            ProcessingError::InvalidArgument("the output device can't be none".into())
        })?;
        audio_set_output_device(device)
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_set_output_device_index(index: u32) {
    error::clear_error();
    error::check(|| audio_set_output_device_index(index as usize));
}

/// `"default"`, `"none"`, or part of a device name. Null means `"none"`.
///
/// # Safety
/// - `name` is null or a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_set_input_device(name: *const c_char) {
    error::clear_error();
    error::check(|| {
        let device = if name.is_null() {
            None
        } else {
            parse_device(unsafe { cstr_to_str(name) }?)
        };
        audio_set_input_device(device)
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_set_input_device_index(index: u32) {
    error::clear_error();
    error::check(|| audio_set_input_device_index(index as usize));
}

/// 0 uses the device's rate. Changing it stops playing samples.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_set_sample_rate(rate: u32) {
    error::clear_error();
    error::check(|| audio_set_sample_rate((rate != 0).then_some(rate)));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_set_block_frames(frames: u32) {
    error::clear_error();
    error::check(|| audio_set_block_frames(frames));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_restart() {
    error::clear_error();
    error::check(audio_restart);
}

// --- Stream state ---

/// A `PROCESSING_AUDIO_STATUS_*` value, or 0 on error.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_status() -> u8 {
    error::clear_error();
    error::check(|| audio_status().map(status_code)).unwrap_or(0)
}

/// Returns false on error and leaves `out` untouched.
///
/// # Safety
/// - `out` is valid for one `AudioInfo` write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_info(out: *mut AudioInfo) -> bool {
    error::clear_error();
    let Some(info) = error::check(audio_info) else {
        return false;
    };
    unsafe {
        *out = AudioInfo {
            status: status_code(info.status),
            sample_rate: info.sample_rate,
            block_frames: info.block_frames,
            device_inputs: info.device_inputs,
            device_outputs: info.device_outputs,
            graph_inputs: info.graph_inputs,
            graph_outputs: info.graph_outputs,
            input_to_output_latency: info.input_to_output_latency,
        }
    };
    true
}

/// Name of the open output device. Returns 0 when none is open.
///
/// # Safety
/// - `out` is valid for `out_len` byte writes (may be null when `out_len == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_current_output_device(
    out: *mut c_char,
    out_len: u64,
) -> u64 {
    error::clear_error();
    match error::check(audio_info).and_then(|i| i.output_device) {
        Some(name) => unsafe { write_str(&name, out, out_len) },
        None => 0,
    }
}

/// Name of the open input device. Returns 0 when none is open.
///
/// # Safety
/// - `out` is valid for `out_len` byte writes (may be null when `out_len == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_current_input_device(
    out: *mut c_char,
    out_len: u64,
) -> u64 {
    error::clear_error();
    match error::check(audio_info).and_then(|i| i.input_device) {
        Some(name) => unsafe { write_str(&name, out, out_len) },
        None => 0,
    }
}

/// Pop the oldest device or stream event. Returns false when there is none.
/// The event's text, if any, is written to `text`.
///
/// # Safety
/// - `out` is valid for one `AudioEvent` write.
/// - `text` is valid for `text_len` byte writes (may be null when `text_len == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_poll_event(
    out: *mut AudioEvent,
    text: *mut c_char,
    text_len: u64,
) -> bool {
    error::clear_error();
    let event = PENDING_EVENTS.with(|pending| {
        let mut pending = pending.borrow_mut();
        if pending.is_empty() {
            pending.extend(error::check(audio_events).unwrap_or_default());
        }
        pending.pop_front()
    });
    let Some(event) = event else {
        return false;
    };
    let (kind, a, b, message) = match &event {
        Event::OutputLost { device } => (PROCESSING_AUDIO_EVENT_OUTPUT_LOST, 0, 0, Some(device)),
        Event::OutputRestored { device } => {
            (PROCESSING_AUDIO_EVENT_OUTPUT_RESTORED, 0, 0, Some(device))
        }
        Event::InputLost { device } => (PROCESSING_AUDIO_EVENT_INPUT_LOST, 0, 0, Some(device)),
        Event::InputRestored { device } => {
            (PROCESSING_AUDIO_EVENT_INPUT_RESTORED, 0, 0, Some(device))
        }
        Event::StreamRestarted {
            sample_rate,
            block_frames,
        } => (
            PROCESSING_AUDIO_EVENT_STREAM_RESTARTED,
            *sample_rate,
            *block_frames,
            None,
        ),
        Event::StreamFailed { message } => {
            (PROCESSING_AUDIO_EVENT_STREAM_FAILED, 0, 0, Some(message))
        }
        Event::DeviceWiderThanGraph {
            device_channels,
            graph_channels,
        } => (
            PROCESSING_AUDIO_EVENT_DEVICE_WIDER_THAN_GRAPH,
            *device_channels,
            *graph_channels,
            None,
        ),
        Event::Xrun { input } => (PROCESSING_AUDIO_EVENT_XRUN, *input as u32, 0, None),
    };
    let text_len = match message {
        Some(m) => unsafe { write_str(m, text, text_len) },
        None => 0,
    };
    unsafe {
        *out = AudioEvent {
            kind,
            a,
            b,
            text_len,
        }
    };
    true
}

// --- Graph ---

/// The graph's input node, one output port per input channel.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_input() -> u64 {
    error::clear_error();
    error::check(|| audio_input().map(|e| e.to_bits())).unwrap_or(0)
}

/// The graph's output node, one input port per output channel.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_output() -> u64 {
    error::clear_error();
    error::check(|| audio_output().map(|e| e.to_bits())).unwrap_or(0)
}

/// `kind` is a `PROCESSING_AUDIO_NODE_*` value. `channels` is ignored by
/// fixed-width nodes.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_node_create(kind: u8, channels: u32) -> u64 {
    error::clear_error();
    error::check(|| audio_node_create(node_kind(kind)?, channels).map(|e| e.to_bits())).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_node_destroy(node_id: u64) {
    error::clear_error();
    error::check(|| audio_node_destroy(Entity::from_bits(node_id)));
}

/// Returns false on error and leaves the outputs untouched.
///
/// # Safety
/// - `out_inputs` and `out_outputs` are valid for one u32 write each.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_node_ports(
    node_id: u64,
    out_inputs: *mut u32,
    out_outputs: *mut u32,
) -> bool {
    error::clear_error();
    let Some(ports) = error::check(|| audio_node_ports(Entity::from_bits(node_id))) else {
        return false;
    };
    unsafe {
        *out_inputs = ports.inputs;
        *out_outputs = ports.outputs;
    }
    true
}

/// Gains are linear.
///
/// # Safety
/// - `param` is a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_node_set(node_id: u64, param: *const c_char, value: f32) {
    error::clear_error();
    error::check(|| {
        let param = unsafe { cstr_to_str(param) }?;
        audio_node_set(Entity::from_bits(node_id), param, value)
    });
}

/// e.g. `"filter_type"`, `"Highpass"`.
///
/// # Safety
/// - `param` and `variant` are valid NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_node_set_variant(
    node_id: u64,
    param: *const c_char,
    variant: *const c_char,
) {
    error::clear_error();
    error::check(|| {
        let param = unsafe { cstr_to_str(param) }?;
        let variant = unsafe { cstr_to_str(variant) }?;
        audio_node_set_variant(Entity::from_bits(node_id), param, variant)
    });
}

/// Returns 0 on error.
///
/// # Safety
/// - `param` is a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_node_get(node_id: u64, param: *const c_char) -> f32 {
    error::clear_error();
    error::check(|| {
        let param = unsafe { cstr_to_str(param) }?;
        audio_node_get(Entity::from_bits(node_id), param)
    })
    .unwrap_or(0.0)
}

/// # Safety
/// - `wires` points to `count` readable `AudioWire`s (may be null when `count == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_connect(
    src_id: u64,
    dst_id: u64,
    wires: *const AudioWire,
    count: u32,
) {
    error::clear_error();
    let pairs = unsafe { wire_pairs(wires, count) };
    error::check(|| audio_connect(Entity::from_bits(src_id), Entity::from_bits(dst_id), &pairs));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_connect_channel(
    src_id: u64,
    src_port: u32,
    dst_id: u64,
    dst_port: u32,
) {
    error::clear_error();
    error::check(|| {
        audio_connect_channel(
            Entity::from_bits(src_id),
            src_port,
            Entity::from_bits(dst_id),
            dst_port,
        )
    });
}

/// # Safety
/// - `wires` points to `count` readable `AudioWire`s (may be null when `count == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_disconnect(
    src_id: u64,
    dst_id: u64,
    wires: *const AudioWire,
    count: u32,
) {
    error::clear_error();
    let pairs = unsafe { wire_pairs(wires, count) };
    error::check(|| audio_disconnect(Entity::from_bits(src_id), Entity::from_bits(dst_id), &pairs));
}

/// Peak level of a meter node as linear amplitude (0..1). Returns 0 on error.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_meter_level(meter_id: u64) -> f32 {
    error::clear_error();
    error::check(|| audio_meter_level(Entity::from_bits(meter_id))).unwrap_or(0.0)
}

// --- Patch bay ---

/// Metered jack on graph input `channel`. Route from its output port 0.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_jack_input(channel: u32) -> u64 {
    error::clear_error();
    error::check(|| audio_jack_input(channel).map(|e| e.to_bits())).unwrap_or(0)
}

/// Metered jack on graph output `channel`. Route into its input port 0.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_jack_output(channel: u32) -> u64 {
    error::clear_error();
    error::check(|| audio_jack_output(channel).map(|e| e.to_bits())).unwrap_or(0)
}

/// Peak level of every input jack. Writes up to `out_len` and returns the
/// jack count, or 0 on error.
///
/// # Safety
/// - `out` is valid for `out_len` f32 writes (may be null when `out_len == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_jack_input_levels(out: *mut f32, out_len: u32) -> u32 {
    error::clear_error();
    error::check(audio_jack_levels)
        .map(|l| unsafe { write_f32s(&l.inputs, out, out_len) })
        .unwrap_or(0)
}

/// Peak level of every output jack. Writes up to `out_len` and returns the
/// jack count, or 0 on error.
///
/// # Safety
/// - `out` is valid for `out_len` f32 writes (may be null when `out_len == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_jack_output_levels(out: *mut f32, out_len: u32) -> u32 {
    error::clear_error();
    error::check(audio_jack_levels)
        .map(|l| unsafe { write_f32s(&l.outputs, out, out_len) })
        .unwrap_or(0)
}

// --- Samples ---

/// Blocks until the file is loaded. Relative paths resolve against the asset root.
///
/// # Safety
/// - `path` is a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_audio_sample_load(path: *const c_char) -> u64 {
    error::clear_error();
    error::check(|| {
        let path = unsafe { cstr_to_str(path) }?;
        audio_sample_load(path).map(|e| e.to_bits())
    })
    .unwrap_or(0)
}

/// A node with `channels` output ports that plays samples on up to `voices`
/// at once.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_sampler_create(channels: u32, voices: u32) -> u64 {
    error::clear_error();
    error::check(|| audio_sampler_create(channels, voices as usize).map(|e| e.to_bits()))
        .unwrap_or(0)
}

/// Returns a playback handle for `processing_audio_sample_stop`. Volume is linear.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_sample_play(
    sampler_id: u64,
    sample_id: u64,
    volume: f32,
) -> u64 {
    error::clear_error();
    error::check(|| {
        audio_sample_play(
            Entity::from_bits(sampler_id),
            Entity::from_bits(sample_id),
            volume,
        )
        .map(|e| e.to_bits())
    })
    .unwrap_or(0)
}

/// Stopping a finished playback is a no-op.
#[unsafe(no_mangle)]
pub extern "C" fn processing_audio_sample_stop(playback_id: u64) {
    error::clear_error();
    error::check(|| audio_sample_stop(Entity::from_bits(playback_id)));
}
