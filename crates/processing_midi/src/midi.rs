
use bevy::prelude::*;
use send_wrapper::SendWrapper;
use crossbeam_channel::Receiver;

use crate::{
  events::*,
  components::*,
};

use std::{
  time::{
    Instant,
    Duration,
  },
  sync::{
    Mutex,
    MutexGuard,
  },
};

use midir::{
  MidiIO as MidirIO,
  MidiInput as MidirInput,
  MidiOutput as MidirOutput,
  MidiInputPort as MidirInputPort,
  MidiOutputPort as MidirOutputPort,
  MidiInputConnection as MidirInputConnection,
  MidiOutputConnection as MidirOutputConnection,
};


#[derive(Component)]
pub struct MidiInputPort(pub(crate) MidiSync<MidirInputPort>);

#[derive(Component)]
pub struct MidiOutputPort(pub(crate) MidiSync<MidirOutputPort>);

#[derive(Component)]
pub struct InputConnection {
  _connection: MidiSync<SendWrapper<MidirInputConnection<()>>>,
  receiver: Receiver<MidiData>,
}

#[derive(Component)]
pub struct OutputConnection {
  connection: MidiSync<MidirOutputConnection>,
}

#[derive(Resource)]
pub struct PortEnumerationTimer {
  last_check: Instant,
}

pub struct MidiPlugin;

impl Plugin for MidiPlugin {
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
  fn new(val: T)-> Self {
    Self(Mutex::new(val))
  }

  fn lock(&self)-> MutexGuard<'_, T> {
    self.0.lock().unwrap()
  }
}


pub(crate) fn init(app: &mut App) {
  app.insert_resource(PortEnumerationTimer {
    last_check: Instant::now() - Duration::from_secs(10),
  });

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




pub fn enumerate_midi_ports(mut commands: Commands,existing_ports: Query<(Entity,&Name,&MidiPort)>,mut timer: ResMut<PortEnumerationTimer>) {
  let now=Instant::now();
  if now.duration_since(timer.last_check) < Duration::from_secs(2) {
    return;
  }

  timer.last_check=now;


  let inputs_binding=MidirInput::new("processing_midi")
  .inspect_err(|err| warn!("failed to enumerate MIDI input ports: {err}"));
  let inputs=inputs_binding.iter()
  .map(map_ports)
  .flatten();

  let outputs_binding=MidirOutput::new("processing_midi")
  .inspect_err(|err| warn!("failed to enumerate MIDI input ports: {err}"));
  let outputs=outputs_binding.iter()
  .map(map_ports)
  .flatten();

  let mut matched_entities=Vec::<Entity>::new();

  for (name,port) in inputs {
    let already_exists=existing_ports
    .iter()
    .any(|(_,name_,port)| name_.as_str()==name && port.direction==MidiPortDirection::Input);

    if !already_exists {
      let entity=commands.spawn((
        Name::new(name),
        MidiPort {
          direction: MidiPortDirection::Input,
        },
        MidiInputPort(MidiSync::new(port)),
      ))
      .id();

      commands.entity(entity)
      .trigger(|entity| MidiPortAdded { entity });
      continue;
    }

    for (entity,name_,port) in &existing_ports {
      if name_.as_str()==name && port.direction==MidiPortDirection::Input {
        matched_entities.push(entity);
        break;
      }
    }
  }

  for (name,port) in outputs {
    let already_exists=existing_ports.iter()
    .any(|(_,n,p)| n.as_str()==name && p.direction==MidiPortDirection::Output);

    if !already_exists {
      let entity=commands.spawn((
        Name::new(name),
        MidiPort {
          direction: MidiPortDirection::Output,
        },
        MidiOutputPort(MidiSync::new(port)),
      ))
      .id();

      commands.entity(entity)
      .trigger(|entity| MidiPortAdded { entity });

      continue;
    }

    for (entity,name_,port) in &existing_ports {
      if name_.as_str()==name && port.direction==MidiPortDirection::Output {
        matched_entities.push(entity);
        break;
      }
    } 
  }

  for (entity,_,_) in &existing_ports {
    if !matched_entities.contains(&entity) {
      commands.entity(entity)
      .trigger(|entity| MidiPortRemoved { entity });

      commands.entity(entity).despawn();
    }
  }
}

fn map_ports<P: MidirIO>(io_ports: &P)-> impl Iterator<Item=(String,P::Port)> {
  io_ports.ports()
  .into_iter()
  .filter_map(|port| {
    let name=io_ports.port_name(&port).ok()?;

    Some((name,port))
  })
}




fn open_midi_inputs() {

}

fn open_midi_outputs() {

}

fn receive_midi_messages() {

}

fn send_midi_messages() {

}


fn on_midi_input_removed(event: On<Remove<MidiInput>>,mut commands: Commands) {
  let entity=event.event_target();

  commands.entity(entity)
  .remove::<(InputConnection,MidiInputStream,MidiError)>();
}

fn on_midi_output_removed(event: On<Remove<MidiOutput>>,mut commands: Commands) {
  let entity=event.event_target();

  commands.entity(entity)
  .remove::<(OutputConnection,MidiOutputStream,MidiError)>();
}


