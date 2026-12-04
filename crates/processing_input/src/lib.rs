pub mod keys;
pub mod state;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyCode, KeyboardInput, NativeKey};
use bevy::input::mouse::{
    AccumulatedMouseMotion, AccumulatedMouseScroll, MouseButton, MouseButtonInput, MouseMotion,
    MouseScrollUnit, MouseWheel,
};
use bevy::input::touch::TouchPhase;
use bevy::prelude::*;
use bevy::time::TimeSystems;
use bevy::window::{CursorMoved, WindowResized};

use processing_core::app_mut;
use processing_core::error;

pub use keys::{key_code_from_u32, key_code_to_u32};
pub use state::{CursorHover, CursorPosition, LastKey, LastMouseButton};

pub struct InputPlugin;

#[derive(Resource, Default)]
struct InputFlushing(bool);

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LastKey>()
            .init_resource::<LastMouseButton>()
            .init_resource::<InputFlushing>()
            .configure_sets(
                First,
                TimeSystems.run_if(|flushing: Res<InputFlushing>| !flushing.0),
            )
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
                ),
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
        app.world_mut().write_message(KeyboardInput {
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
        Ok(())
    })
}

pub fn input_set_char(surface: Entity, key_code: KeyCode, character: char) -> error::Result<()> {
    app_mut(|app| {
        let text = String::from(character);
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Character(text.clone().into()),
            state: ButtonState::Pressed,
            text: Some(text.into()),
            repeat: false,
            window: surface,
        });
        Ok(())
    })
}

pub fn input_set_cursor_enter(surface: Entity) -> error::Result<()> {
    app_mut(|app| {
        track_hover(app.world_mut(), surface);
        app.world_mut()
            .write_message(bevy::window::CursorEntered { window: surface });
        Ok(())
    })
}

pub fn input_set_cursor_leave(surface: Entity) -> error::Result<()> {
    app_mut(|app| {
        track_hover(app.world_mut(), surface);
        app.world_mut()
            .write_message(bevy::window::CursorLeft { window: surface });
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
        let world = app.world_mut();
        world.resource_mut::<InputFlushing>().0 = true;
        world.run_schedule(First);
        world.run_schedule(PreUpdate);
        world.run_schedule(RunFixedMainLoop);
        world.resource_mut::<InputFlushing>().0 = false;
        Ok(())
    })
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
