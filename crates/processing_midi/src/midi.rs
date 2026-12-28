use crossbeam_channel::Receiver;

use bevy::{platform::time::Instant, prelude::*};

use crate::{MidiError, components::*, events::*};

use std::{
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use midir::{
    MidiInput as MidirInput, MidiInputConnection as MidirInputConnection,
    MidiInputPort as MidirInputPort, MidiOutput as MidirOutput,
    MidiOutputConnection as MidirOutputConnection, MidiOutputPort as MidirOutputPort,
};

#[cfg(target_arch = "wasm32")]
pub(crate) type SendWrapper<T> = send_wrapper::SendWrapper<T>;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) type SendWrapper<T> = T;

#[inline(always)]
pub(crate) fn make_send<T>(x: T) -> SendWrapper<T> {
    #[cfg(target_arch = "wasm32")]
    return SendWrapper::new(x);
    #[cfg(not(target_arch = "wasm32"))]
    return x;
}

#[derive(Component)]
pub struct MidiInputPort(pub(crate) MidiSync<MidirInputPort>);

#[derive(Component)]
pub struct MidiOutputPort(pub(crate) MidiSync<MidirOutputPort>);

#[derive(Component)]
pub struct InputConnection {
    _connection: MidiSync<SendWrapper<MidirInputConnection<()>>>,
    rx: Receiver<MidiData>,
}

#[derive(Component)]
pub struct OutputConnection {
    connection: MidiSync<MidirOutputConnection>,
}

#[derive(Resource)]
pub struct PortEnumerationTimer {
    last_check: Option<Instant>,
}

pub struct MidiPluginBackend;

impl Plugin for MidiPluginBackend {
    fn build(&self, app: &mut App) {
        app.register_type::<MidiPort>()
            .register_type::<MidiPortDirection>()
            .register_type::<MidiInput>()
            .register_type::<MidiOutput>()
            .register_type::<MidiError>();

        init(app);
    }
}

/// Wrapper providing `Sync` for midir types that are `Send` but not `Sync`.
/// Some backends (e.g. ALSA) contain raw pointers that inhibit auto-`Sync`.
/// `Mutex<T: Send>` is `Sync`, and the lock is never contended since these
/// components are only accessed from bevy's main schedule.
pub(crate) struct MidiSync<T>(Mutex<T>);

impl<T> MidiSync<T> {
    fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }

    fn lock(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap()
    }
}

impl InputConnection {
    fn open(port: &MidiInputPort, name: &str) -> Result<Self, MidiError> {
        let input = MidirInput::new(name)?;

        let (tx, rx) = crossbeam_channel::unbounded();

        let connection = input.connect(
            &*port.0.lock(),
            name,
            move |stamp, message, _| {
                if let &[a, b, c, ..] = message {
                    let _ = tx.send(MidiData {
                        stamp,
                        message: MidiMessage::from([a, b, c]),
                    });
                }
            },
            (),
        )?;

        Ok(Self {
            rx,
            _connection: MidiSync::new(make_send(connection)),
        })
    }
}

impl OutputConnection {
    fn open(port: &MidiOutputPort, name: &str) -> Result<Self, MidiError> {
        let output = MidirOutput::new(name)?;
        let connection = output.connect(&*port.0.lock(), name)?;

        Ok(Self {
            connection: MidiSync::new(connection),
        })
    }
}

pub(crate) fn init(app: &mut App) {
    app.insert_resource(PortEnumerationTimer { last_check: None });

    app.add_systems(
        PreUpdate,
        (
            enumerate_midi_ports,
            open_midi_inputs,
            open_midi_outputs,
            receive_midi_messages,
            send_midi_messages,
        )
            .chain(),
    );

    app.add_observer(on_midi_input_removed);
    app.add_observer(on_midi_output_removed);
}

fn reconcile_ports<P: Component>(
    commands: &mut Commands,
    existing: &Query<(Entity, &Name, &MidiPort)>,
    ports: impl Iterator<Item = (String, P)>,
    direction: MidiPortDirection,
) {
    let mut unmatched = existing
        .iter()
        .filter(|(_, _, port)| port.direction == direction)
        .collect::<Vec<_>>();

    for (name, port) in ports {
        if let Some(index) = unmatched.iter().position(|(_, n, _)| n.as_str() == name) {
            unmatched.swap_remove(index);
            continue;
        }

        commands
            .spawn((
                Name::new(name),
                MidiPort {
                    direction: direction.clone(),
                },
                port,
            ))
            .trigger(|entity| MidiPortAdded { entity });
    }

    for (entity, _, _) in unmatched {
        commands
            .entity(entity)
            .trigger(|entity| MidiPortRemoved { entity })
            .despawn();
    }
}

pub fn enumerate_midi_ports(
    mut commands: Commands,
    existing: Query<(Entity, &Name, &MidiPort)>,
    mut timer: ResMut<PortEnumerationTimer>,
) {
    let now = Instant::now();

    match timer.last_check {
        Some(last) if now.duration_since(last) < Duration::from_secs(2) => return,
        _ => (),
    }

    timer.last_check = Some(now);

    match MidirInput::new("processing_midi") {
        Err(err) => warn!("failed to enumerate MIDI inputs: {err}"),
        Ok(input) => {
            let ports = input.ports().into_iter().filter_map(|port| {
                let name = input.port_name(&port).ok()?;
                Some((name, MidiInputPort(MidiSync::new(port))))
            });

            reconcile_ports(&mut commands, &existing, ports, MidiPortDirection::Input);
        }
    }

    match MidirOutput::new("processing_midi") {
        Err(err) => warn!("failed to enumerate MIDI outputs: {err}"),
        Ok(output) => {
            let ports = output.ports().into_iter().filter_map(|port| {
                let name = output.port_name(&port).ok()?;
                Some((name, MidiOutputPort(MidiSync::new(port))))
            });

            reconcile_ports(&mut commands, &existing, ports, MidiPortDirection::Output);
        }
    }
}

fn connection_failed(commands: &mut Commands, entity: Entity, reason: MidiError) {
    commands
        .entity(entity)
        .insert(reason.clone())
        .trigger(|entity| MidiDisconnected { entity, reason });
}

pub fn open_midi_inputs(
    mut commands: Commands,
    inputs: Query<(Entity, &MidiInput, Option<&Name>), Added<MidiInput>>,
    ports: Query<&MidiInputPort>,
) {
    for (entity, input, name) in &inputs {
        let port = match input.port {
            Some(port) => ports.get(port).ok(),
            None => ports.iter().next(),
        };

        let conn_name = match name {
            Some(name) => name.as_str(),
            None => &entity.to_string(),
        };

        let result = port
            .ok_or_else(|| MidiError::NoInputPort)
            .and_then(|port| InputConnection::open(port, conn_name));

        match result {
            Err(reason) => connection_failed(&mut commands, entity, reason),
            Ok(connection) => {
                commands
                    .entity(entity)
                    .insert((connection, MidiInputStream::new()))
                    .trigger(|entity| MidiConnected { entity });
            }
        }
    }
}

pub fn open_midi_outputs(
    mut commands: Commands,
    outputs: Query<(Entity, &MidiOutput, Option<&Name>), Added<MidiOutput>>,
    ports: Query<&MidiOutputPort>,
) {
    for (entity, output, name) in &outputs {
        let conn_name = match name {
            Some(name) => name.as_str(),
            None => &entity.to_string(),
        };

        let result = output
            .port
            .ok_or_else(|| MidiError::NoOutputPort)
            .and_then(|port| ports.get(port).map_err(|_| MidiError::NoOutputPort))
            .and_then(|port| OutputConnection::open(port, conn_name));

        match result {
            Err(reason) => connection_failed(&mut commands, entity, reason),
            Ok(connection) => {
                commands
                    .entity(entity)
                    .insert((connection, MidiOutputStream::new()))
                    .trigger(|entity| MidiConnected { entity });
            }
        }
    }
}

pub fn receive_midi_messages(mut inputs: Query<(&InputConnection, &mut MidiInputStream)>) {
    for (connection, mut stream) in &mut inputs {
        stream.messages.extend(connection.rx.try_iter());
    }
}

pub fn send_midi_messages(mut outputs: Query<(&OutputConnection, &mut MidiOutputStream)>) {
    for (connection, mut stream) in &mut outputs {
        let mut connection = connection.connection.lock();

        for message in stream.outbox.drain(..) {
            if let Err(err) = connection.send(&message.msg) {
                warn!("failed to send MIDI message: {err}");
            }
        }
    }
}

fn on_midi_input_removed(event: On<Remove<MidiInput>>, mut commands: Commands) {
    commands
        .entity(event.event_target())
        .remove::<(InputConnection, MidiInputStream, MidiError)>();
}

fn on_midi_output_removed(event: On<Remove<MidiOutput>>, mut commands: Commands) {
    commands
        .entity(event.event_target())
        .remove::<(OutputConnection, MidiOutputStream, MidiError)>();
}
