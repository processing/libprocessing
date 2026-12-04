use bevy::input::ButtonState;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{MouseButton, MouseButtonInput};
use bevy::prelude::*;
use bevy::window::{CursorEntered, CursorLeft, CursorMoved};

use bevy::input::keyboard::KeyCode;

#[derive(Component, Default)]
pub struct CursorPosition {
    current: Vec2,
    previous: Vec2,
}

impl CursorPosition {
    pub fn current(&self) -> Vec2 {
        self.current
    }

    pub fn previous(&self) -> Vec2 {
        self.previous
    }
}

/// Whether the cursor is over a surface, and whether that changed since the last flush.
#[derive(Component, Default, Clone, Copy)]
pub struct CursorHover {
    pub inside: bool,
    pub entered: bool,
    pub exited: bool,
}

#[derive(Resource, Default)]
pub struct LastKey {
    pub code: Option<KeyCode>,
    pub character: Option<char>,
    pub just_pressed: bool,
    pub just_released: bool,
}

#[derive(Resource, Default)]
pub struct LastMouseButton {
    pub button: Option<MouseButton>,
}

pub fn snapshot_cursor(mut query: Query<&mut CursorPosition>) {
    for mut cursor in &mut query {
        cursor.previous = cursor.current;
    }
}

pub fn track_cursor_position(
    mut reader: MessageReader<CursorMoved>,
    mut query: Query<&mut CursorPosition>,
) {
    for event in reader.read() {
        if let Ok(mut cursor) = query.get_mut(event.window) {
            cursor.current = event.position;
        }
    }
}

pub fn track_cursor_hover(
    mut entered: MessageReader<CursorEntered>,
    mut left: MessageReader<CursorLeft>,
    mut query: Query<&mut CursorHover>,
) {
    for mut hover in &mut query {
        hover.entered = false;
        hover.exited = false;
    }
    for event in entered.read() {
        if let Ok(mut hover) = query.get_mut(event.window) {
            hover.entered = !hover.inside;
            hover.inside = true;
        }
    }
    for event in left.read() {
        if let Ok(mut hover) = query.get_mut(event.window) {
            hover.exited = hover.inside;
            hover.inside = false;
        }
    }
}

pub fn track_last_key(mut reader: MessageReader<KeyboardInput>, mut last: ResMut<LastKey>) {
    // our cbs fire on key auto repeats but bevy just_pressed only fires on the initial press
    // we track edge state off of the raw input stream
    last.just_pressed = false;
    last.just_released = false;
    for event in reader.read() {
        match event.state {
            ButtonState::Pressed => {
                last.code = Some(event.key_code);
                last.character = event.text.as_ref().and_then(|t| t.chars().next());
                last.just_pressed = true;
            }
            ButtonState::Released => {
                last.just_released = true;
            }
        }
    }
}

pub fn track_last_mouse_button(
    mut reader: MessageReader<MouseButtonInput>,
    mut last: ResMut<LastMouseButton>,
) {
    if let Some(event) = reader
        .read()
        .filter(|e| e.state == ButtonState::Pressed)
        .last()
    {
        last.button = Some(event.button);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_reports_an_enter_or_exit_for_one_flush() {
        let mut world = World::new();
        world.init_resource::<Messages<CursorEntered>>();
        world.init_resource::<Messages<CursorLeft>>();
        let window = world.spawn(CursorHover::default()).id();
        let mut track = |world: &mut World| {
            world.run_system_cached(track_cursor_hover).unwrap();
            *world.get::<CursorHover>(window).unwrap()
        };

        world.write_message(CursorEntered { window });
        let hover = track(&mut world);
        assert!(hover.inside && hover.entered && !hover.exited);

        // nothing new: still inside, no longer just entered
        let hover = track(&mut world);
        assert!(hover.inside && !hover.entered && !hover.exited);

        // a second enter without a leave is not a new entrance
        world.write_message(CursorEntered { window });
        assert!(!track(&mut world).entered);

        world.write_message(CursorLeft { window });
        let hover = track(&mut world);
        assert!(!hover.inside && hover.exited && !hover.entered);
    }
}
