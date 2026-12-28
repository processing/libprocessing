pub mod keys;
pub mod state;

use bevy::input::keyboard::{Key, KeyCode, KeyboardInput, NativeKey};
use bevy::input::mouse::{
    AccumulatedMouseMotion, AccumulatedMouseScroll, MouseButton, MouseButtonInput, MouseMotion,
    MouseScrollUnit, MouseWheel,
};
use bevy::input::touch::TouchPhase;
use bevy::input::{ButtonState, InputSystems};
use bevy::prelude::*;
use bevy::time::TimeSystems;
use bevy::window::{CursorMoved, WindowResized};

use processing_core::app_mut;
use processing_core::error;

pub use keys::{key_code_from_u32, key_code_to_u32, keys_from_u32};
pub use state::{CursorHover, CursorPosition, HoverEvent, KeyEvent, LastKey, LastMouseButton};

pub struct InputPlugin;

#[derive(Resource, Default)]
struct InputFlushing(bool);

fn flushing(flushing: Res<InputFlushing>) -> bool {
    flushing.0
}

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<KeyEvent>()
            .add_message::<HoverEvent>()
            .init_resource::<LastKey>()
            .init_resource::<LastMouseButton>()
            .init_resource::<InputFlushing>()
            .configure_sets(First, TimeSystems.run_if(not(flushing)))
            .configure_sets(PreUpdate, InputSystems.run_if(flushing))
            .add_systems(
                PreUpdate,
                (
                    state::snapshot_cursor,
                    (
                        state::track_cursor_position,
                        state::track_cursor_hover,
                        state::track_last_key,
                        state::track_last_mouse_button,
                    )
                        .after(state::snapshot_cursor),
                )
                    .run_if(flushing),
            );
    }
}

pub fn input_set_mouse_move(surface: Entity, x: f32, y: f32) -> error::Result<()> {
    app_mut(|app| {
        let world = app.world_mut();
        let new_pos = Vec2::new(x, y);

        let delta = if let Some(cursor) = world.get::<CursorPosition>(surface) {
            let d = new_pos - cursor.current();
            Some(d)
        } else {
            world.entity_mut(surface).insert(CursorPosition::default());
            None
        };

        world.write_message(CursorMoved {
            window: surface,
            position: new_pos,
            delta,
        });

        if let Some(d) = delta {
            world.write_message(MouseMotion { delta: d });
        }

        Ok(())
    })
}

pub fn input_set_mouse_button(
    surface: Entity,
    button: MouseButton,
    pressed: bool,
) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut().write_message(MouseButtonInput {
            button,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            window: surface,
        });
        Ok(())
    })
}

pub fn input_set_scroll(surface: Entity, x: f32, y: f32) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Pixel,
            x,
            y,
            window: surface,
            // todo: support touchscreen
            phase: TouchPhase::Moved,
        });
        Ok(())
    })
}

pub fn input_set_key(surface: Entity, key_code: KeyCode, pressed: bool) -> error::Result<()> {
    app_mut(|app| {
        write_key(app.world_mut(), surface, key_code, pressed);
        Ok(())
    })
}

fn write_key(world: &mut World, surface: Entity, key_code: KeyCode, pressed: bool) {
    world.write_message(KeyboardInput {
        key_code,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state: if pressed {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        },
        text: None,
        repeat: false,
        window: surface,
    });
    world.write_message(if pressed {
        KeyEvent::Pressed(key_code)
    } else {
        KeyEvent::Released(key_code)
    });
}

/// Reports the text typed, after the key press that produced it if there was one.
pub fn input_set_char(character: char) -> error::Result<()> {
    app_mut(|app| {
        write_char(app.world_mut(), character);
        Ok(())
    })
}

fn write_char(world: &mut World, character: char) {
    world.write_message(KeyEvent::Character(character));
}

pub fn input_set_cursor_enter(surface: Entity) -> error::Result<()> {
    app_mut(|app| {
        track_hover(app.world_mut(), surface);
        app.world_mut()
            .write_message(bevy::window::CursorEntered { window: surface });
        app.world_mut().write_message(HoverEvent {
            surface,
            inside: true,
        });
        Ok(())
    })
}

pub fn input_set_cursor_leave(surface: Entity) -> error::Result<()> {
    app_mut(|app| {
        track_hover(app.world_mut(), surface);
        app.world_mut()
            .write_message(bevy::window::CursorLeft { window: surface });
        app.world_mut().write_message(HoverEvent {
            surface,
            inside: false,
        });
        Ok(())
    })
}

/// Gives a surface the hover state its enter and leave events update.
fn track_hover(world: &mut World, surface: Entity) {
    if world.get::<CursorHover>(surface).is_none()
        && let Ok(mut entity) = world.get_entity_mut(surface)
    {
        entity.insert(CursorHover::default());
    }
}

fn hover(surface: Entity) -> error::Result<CursorHover> {
    app_mut(|app| {
        Ok(app
            .world()
            .get::<CursorHover>(surface)
            .copied()
            .unwrap_or_default())
    })
}

/// Whether the cursor is over the surface.
pub fn input_mouse_inside(surface: Entity) -> error::Result<bool> {
    Ok(hover(surface)?.inside)
}

/// Whether the cursor came onto the surface since the last flush.
pub fn input_mouse_entered(surface: Entity) -> error::Result<bool> {
    Ok(hover(surface)?.entered)
}

/// Whether the cursor left the surface since the last flush.
pub fn input_mouse_exited(surface: Entity) -> error::Result<bool> {
    Ok(hover(surface)?.exited)
}

pub fn input_set_focus(surface: Entity, focused: bool) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut().write_message(bevy::window::WindowFocused {
            window: surface,
            focused,
        });
        Ok(())
    })
}

pub fn input_cursor_grab_mode(surface: Entity) -> error::Result<bevy::window::CursorGrabMode> {
    app_mut(|app| {
        let cursor = app
            .world()
            .get::<bevy::window::CursorOptions>(surface)
            .map(|c| c.grab_mode)
            .unwrap_or(bevy::window::CursorGrabMode::None);
        Ok(cursor)
    })
}

pub fn input_cursor_visible(surface: Entity) -> error::Result<bool> {
    app_mut(|app| {
        let visible = app
            .world()
            .get::<bevy::window::CursorOptions>(surface)
            .map(|c| c.visible)
            .unwrap_or(true);
        Ok(visible)
    })
}

pub fn input_set_cursor_visible(surface: Entity, visible: bool) -> error::Result<()> {
    app_mut(|app| {
        if let Some(mut cursor) = app
            .world_mut()
            .get_mut::<bevy::window::CursorOptions>(surface)
        {
            cursor.visible = visible;
        }
        Ok(())
    })
}

pub fn input_set_cursor_icon(
    surface: Entity,
    icon: bevy::window::SystemCursorIcon,
) -> error::Result<()> {
    app_mut(|app| {
        if let Ok(mut entity) = app.world_mut().get_entity_mut(surface) {
            entity.insert(bevy::window::CursorIcon::System(icon));
        }
        Ok(())
    })
}

/// Flushes the input state by running the relevant schedules. This is required to ensure that
/// Bevy's bookkeeping of input state is up to date after manually sending input events.
/// It should be called after sending any input events and before querying input state
/// to ensure that the state reflects the events that were sent.
pub fn input_flush() -> error::Result<()> {
    app_mut(|app| {
        flush(app.world_mut());
        Ok(())
    })
}

fn flush(world: &mut World) {
    world.resource_mut::<InputFlushing>().0 = true;
    world.run_schedule(First);
    world.run_schedule(PreUpdate);
    world.run_schedule(RunFixedMainLoop);
    world.resource_mut::<InputFlushing>().0 = false;
}

pub fn input_mouse_x(surface: Entity) -> error::Result<f32> {
    app_mut(|app| {
        let pos = app
            .world()
            .get::<CursorPosition>(surface)
            .map(|c| c.current())
            .unwrap_or(Vec2::ZERO);
        Ok(pos.x)
    })
}

pub fn input_mouse_y(surface: Entity) -> error::Result<f32> {
    app_mut(|app| {
        let pos = app
            .world()
            .get::<CursorPosition>(surface)
            .map(|c| c.current())
            .unwrap_or(Vec2::ZERO);
        Ok(pos.y)
    })
}

pub fn input_pmouse_x(surface: Entity) -> error::Result<f32> {
    app_mut(|app| {
        let pos = app
            .world()
            .get::<CursorPosition>(surface)
            .map(|c| c.previous())
            .unwrap_or(Vec2::ZERO);
        Ok(pos.x)
    })
}

pub fn input_pmouse_y(surface: Entity) -> error::Result<f32> {
    app_mut(|app| {
        let pos = app
            .world()
            .get::<CursorPosition>(surface)
            .map(|c| c.previous())
            .unwrap_or(Vec2::ZERO);
        Ok(pos.y)
    })
}

pub fn input_mouse_is_pressed() -> error::Result<bool> {
    app_mut(|app| {
        Ok(app
            .world()
            .resource::<ButtonInput<MouseButton>>()
            .get_pressed()
            .next()
            .is_some())
    })
}

pub fn input_mouse_button() -> error::Result<Option<MouseButton>> {
    app_mut(|app| Ok(app.world().resource::<LastMouseButton>().button))
}

pub fn input_moved_x() -> error::Result<f32> {
    app_mut(|app| Ok(app.world().resource::<AccumulatedMouseMotion>().delta.x))
}

pub fn input_moved_y() -> error::Result<f32> {
    app_mut(|app| Ok(app.world().resource::<AccumulatedMouseMotion>().delta.y))
}

pub fn input_mouse_wheel() -> error::Result<f32> {
    app_mut(|app| Ok(app.world().resource::<AccumulatedMouseScroll>().delta.y))
}

pub fn input_key_is_pressed() -> error::Result<bool> {
    app_mut(|app| {
        Ok(app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .get_pressed()
            .next()
            .is_some())
    })
}

pub fn input_key_just_pressed(key_code: KeyCode) -> error::Result<bool> {
    app_mut(|app| {
        Ok(app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(key_code))
    })
}

/// Whether the key with this code is down; an either-side modifier code is down when either key is.
pub fn input_code_is_down(code: u32) -> error::Result<bool> {
    let (key, other) = keys::keys_from_u32(code)?;
    app_mut(|app| {
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        Ok(keys.pressed(key) || other.is_some_and(|other| keys.pressed(other)))
    })
}

/// Whether the key with this code went down this frame.
pub fn input_code_just_pressed(code: u32) -> error::Result<bool> {
    let (key, other) = keys::keys_from_u32(code)?;
    app_mut(|app| {
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        Ok(keys.just_pressed(key) || other.is_some_and(|other| keys.just_pressed(other)))
    })
}

pub fn input_key_is_down(key_code: KeyCode) -> error::Result<bool> {
    app_mut(|app| {
        Ok(app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(key_code))
    })
}

pub fn input_key() -> error::Result<Option<char>> {
    app_mut(|app| Ok(app.world().resource::<LastKey>().character))
}

pub fn input_key_code() -> error::Result<Option<KeyCode>> {
    app_mut(|app| Ok(app.world().resource::<LastKey>().code))
}

pub fn input_mouse_any_just_pressed() -> error::Result<bool> {
    app_mut(|app| {
        Ok(app
            .world()
            .resource::<ButtonInput<MouseButton>>()
            .get_just_pressed()
            .next()
            .is_some())
    })
}

pub fn input_mouse_any_just_released() -> error::Result<bool> {
    app_mut(|app| {
        Ok(app
            .world()
            .resource::<ButtonInput<MouseButton>>()
            .get_just_released()
            .next()
            .is_some())
    })
}

pub fn input_key_any_just_pressed() -> error::Result<bool> {
    app_mut(|app| Ok(app.world().resource::<LastKey>().just_pressed))
}

/// Whether text arrived this frame, with or without a key press.
pub fn input_key_just_typed() -> error::Result<bool> {
    app_mut(|app| Ok(app.world().resource::<LastKey>().typed.is_some()))
}

/// The last text typed since the previous flush, even if a key with no text was pressed after it.
pub fn input_key_typed() -> error::Result<Option<char>> {
    app_mut(|app| Ok(app.world().resource::<LastKey>().typed))
}

pub fn input_key_any_just_released() -> error::Result<bool> {
    app_mut(|app| Ok(app.world().resource::<LastKey>().just_released))
}

pub fn input_mouse_moved() -> error::Result<bool> {
    app_mut(|app| {
        let d = app.world().resource::<AccumulatedMouseMotion>().delta;
        Ok(d.x != 0.0 || d.y != 0.0)
    })
}

pub fn input_mouse_scrolled() -> error::Result<bool> {
    app_mut(|app| {
        let d = app.world().resource::<AccumulatedMouseScroll>().delta;
        Ok(d.x != 0.0 || d.y != 0.0)
    })
}

pub fn input_window_resize(surface: Entity, width: f32, height: f32) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut().write_message(WindowResized {
            window: surface,
            width,
            height,
        });
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            bevy::window::WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            },
            InputPlugin,
        ));
        app.finish();
        app.cleanup();
        app.update();
        app
    }

    fn press(world: &mut World, surface: Entity, key_code: KeyCode) {
        world.write_message(KeyboardInput {
            key_code,
            logical_key: Key::Character("a".into()),
            state: ButtonState::Pressed,
            text: Some("a".into()),
            repeat: false,
            window: surface,
        });
        world.write_message(KeyEvent::Pressed(key_code));
    }

    fn move_mouse(world: &mut World, surface: Entity, position: Vec2) {
        let previous = world.get::<CursorPosition>(surface).unwrap().current();
        world.write_message(CursorMoved {
            window: surface,
            position,
            delta: Some(position - previous),
        });
        world.write_message(MouseMotion {
            delta: position - previous,
        });
    }

    #[test]
    fn updates_between_flushes_keep_frame_input() {
        let mut app = app();
        let surface = app.world_mut().spawn(CursorPosition::default()).id();

        let world = app.world_mut();
        move_mouse(world, surface, Vec2::new(10.0, 10.0));
        flush(world);
        move_mouse(world, surface, Vec2::new(30.0, 40.0));
        press(world, surface, KeyCode::KeyA);
        world.write_message(MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Pressed,
            window: surface,
        });
        flush(app.world_mut());

        app.update();
        app.update();

        let world = app.world();
        assert!(
            world
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::KeyA)
        );
        assert!(
            world
                .resource::<ButtonInput<MouseButton>>()
                .just_pressed(MouseButton::Left)
        );
        assert!(world.resource::<LastKey>().just_pressed);
        assert_eq!(
            world.resource::<AccumulatedMouseMotion>().delta,
            Vec2::new(20.0, 30.0)
        );
        let cursor = world.get::<CursorPosition>(surface).unwrap();
        assert_eq!(cursor.previous(), Vec2::new(10.0, 10.0));
        assert_eq!(cursor.current(), Vec2::new(30.0, 40.0));
    }

    #[test]
    fn next_flush_ends_frame_input() {
        let mut app = app();
        let surface = app.world_mut().spawn(CursorPosition::default()).id();

        let world = app.world_mut();
        move_mouse(world, surface, Vec2::new(30.0, 40.0));
        press(world, surface, KeyCode::KeyA);
        flush(world);
        app.update();
        flush(app.world_mut());

        let world = app.world();
        let keys = world.resource::<ButtonInput<KeyCode>>();
        assert!(!keys.just_pressed(KeyCode::KeyA));
        assert!(keys.pressed(KeyCode::KeyA));
        assert!(!world.resource::<LastKey>().just_pressed);
        assert_eq!(world.resource::<AccumulatedMouseMotion>().delta, Vec2::ZERO);
        let cursor = world.get::<CursorPosition>(surface).unwrap();
        assert_eq!(cursor.previous(), Vec2::new(30.0, 40.0));
    }
}
