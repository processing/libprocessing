use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};

use artnet_protocol::{ArtCommand, Output, PortAddress};
use bevy::prelude::*;
use processing_core::app_mut;
use processing_core::error::{ProcessingError, Result};
use sacn::packet::{
    self, AcnRootLayerProtocol, DataPacketDmpLayer, DataPacketFramingLayer, E131RootLayer,
    E131RootLayerData,
};
use uuid::Uuid;

#[cfg(test)]
mod tests;

const CHANNELS: usize = 512;

#[derive(Component)]
pub struct DmxChannels(pub [u8; CHANNELS]);

impl Default for DmxChannels {
    fn default() -> Self {
        Self([0; CHANNELS])
    }
}

impl DmxChannels {
    pub fn write(&mut self, channel: u16, values: &[u8]) -> Result<()> {
        let start = offset(channel, values.len())?;
        self.0[start..start + values.len()].copy_from_slice(values);
        Ok(())
    }
}

fn offset(channel: u16, len: usize) -> Result<usize> {
    let channel_index = usize::from(channel);
    if !(1..=CHANNELS).contains(&channel_index) || len > CHANNELS + 1 - channel_index {
        return Err(ProcessingError::DmxChannelRange(channel, len));
    }
    Ok(channel_index - 1)
}

enum Protocol {
    ArtNet(PortAddress),
    Sacn {
        universe: u16,
        priority: u8,
        cid: Uuid,
    },
}

#[derive(Component)]
#[require(DmxChannels)]
pub struct DmxOutput {
    socket: UdpSocket,
    destination: SocketAddr,
    protocol: Protocol,
    sequence: u8,
    started: bool,
}

fn open_error(e: impl std::fmt::Display) -> ProcessingError {
    ProcessingError::DmxOpenFailed(e.to_string())
}

fn send_error(e: impl std::fmt::Display) -> ProcessingError {
    ProcessingError::DmxSendFailed(e.to_string())
}

fn resolve(host: &str, port: u16) -> Result<SocketAddr> {
    (host, port)
        .to_socket_addrs()
        .map_err(open_error)?
        .find(SocketAddr::is_ipv4)
        .ok_or_else(|| open_error(format!("no IPv4 address for {host}")))
}

impl DmxOutput {
    fn new(destination: SocketAddr, protocol: Protocol) -> Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(open_error)?;
        socket.set_nonblocking(true).map_err(open_error)?;
        Ok(Self {
            socket,
            destination,
            protocol,
            sequence: 1,
            started: false,
        })
    }

    pub fn artnet(host: &str, universe: u16) -> Result<Self> {
        let address = PortAddress::try_from(universe).map_err(open_error)?;
        Self::new(resolve(host, 6454)?, Protocol::ArtNet(address))
    }

    pub fn sacn(universe: u16, host: Option<&str>, priority: u8) -> Result<Self> {
        if priority > packet::E131_MAX_PRIORITY {
            return Err(open_error("sACN priority must be 0–200"));
        }
        packet::is_data_universe_in_range(universe).map_err(open_error)?;
        let multicast = packet::universe_to_ipv4_multicast_addr(universe).map_err(open_error)?;
        let addr = match host {
            Some(host) => resolve(host, packet::ACN_SDT_MULTICAST_PORT)?,
            None => multicast.as_socket().expect("IPv4 multicast address"),
        };
        Self::new(
            addr,
            Protocol::Sacn {
                universe,
                priority,
                cid: Uuid::new_v4(),
            },
        )
    }

    pub fn send(&mut self, channels: &DmxChannels) -> Result<()> {
        self.transmit(&channels.0, false)?;
        self.started = true;
        Ok(())
    }

    fn transmit(&mut self, channels: &[u8], terminated: bool) -> Result<()> {
        let bytes = match self.protocol {
            Protocol::ArtNet(port_address) => ArtCommand::Output(Output {
                port_address,
                sequence: self.sequence,
                data: channels.to_vec().into(),
                ..default()
            })
            .write_to_buffer()
            .map_err(send_error)?,
            Protocol::Sacn {
                universe,
                priority,
                cid,
            } => {
                // The first sACN property is the DMX start code.
                let mut values = [0; CHANNELS + 1];
                values[1..=channels.len()].copy_from_slice(channels);
                let frame = DataPacketFramingLayer {
                    source_name: "Processing".into(),
                    priority,
                    synchronization_address: 0,
                    sequence_number: self.sequence,
                    preview_data: false,
                    stream_terminated: terminated,
                    force_synchronization: false,
                    universe,
                    data: DataPacketDmpLayer {
                        property_values: (&values[..=channels.len()]).into(),
                    },
                };
                AcnRootLayerProtocol {
                    pdu: E131RootLayer {
                        cid,
                        data: E131RootLayerData::DataPacket(frame),
                    },
                }
                .pack_alloc()
                .map_err(send_error)?
            }
        };
        self.socket
            .send_to(&bytes, self.destination)
            .map_err(send_error)?;
        self.sequence = self.sequence.wrapping_add(1);
        if matches!(self.protocol, Protocol::ArtNet(_)) && self.sequence == 0 {
            self.sequence = 1;
        }
        Ok(())
    }
}

impl Drop for DmxOutput {
    fn drop(&mut self) {
        if self.started && matches!(self.protocol, Protocol::Sacn { .. }) {
            for _ in 0..3 {
                let _ = self.transmit(&[], true);
            }
        }
    }
}

fn spawn(output: DmxOutput) -> Result<Entity> {
    app_mut(|app| Ok(app.world_mut().spawn(output).id()))
}

pub fn dmx_artnet(host: &str, universe: u16) -> Result<Entity> {
    spawn(DmxOutput::artnet(host, universe)?)
}

pub fn dmx_sacn(universe: u16, host: Option<&str>, priority: u8) -> Result<Entity> {
    spawn(DmxOutput::sacn(universe, host, priority)?)
}

pub fn dmx_get(entity: Entity, channel: u16) -> Result<u8> {
    let index = offset(channel, 1)?;
    app_mut(|app| {
        let channels = app
            .world()
            .get::<DmxChannels>(entity)
            .ok_or(ProcessingError::DmxNotFound)?;
        Ok(channels.0[index])
    })
}

pub fn dmx_write(entity: Entity, channel: u16, values: &[u8]) -> Result<()> {
    app_mut(|app| {
        app.world_mut()
            .get_mut::<DmxChannels>(entity)
            .ok_or(ProcessingError::DmxNotFound)?
            .write(channel, values)
    })
}

pub fn dmx_clear(entity: Entity) -> Result<()> {
    dmx_write(entity, 1, &[0; CHANNELS])
}

fn send(In(entity): In<Entity>, mut outputs: Query<(&mut DmxOutput, &DmxChannels)>) -> Result<()> {
    let (mut output, channels) = outputs
        .get_mut(entity)
        .map_err(|_| ProcessingError::DmxNotFound)?;
    output.send(channels)
}

pub fn dmx_send(entity: Entity) -> Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(send, entity)
            .expect("DMX send system failed")
    })
}

pub fn dmx_destroy(entity: Entity) -> Result<()> {
    app_mut(|app| {
        let world = app.world_mut();
        if world.get::<DmxOutput>(entity).is_none() {
            return Err(ProcessingError::DmxNotFound);
        }
        world.despawn(entity);
        Ok(())
    })
}
