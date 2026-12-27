use bevy::input::ButtonState;
use bevy::input::mouse::{MouseButton, MouseButtonInput};
use bevy::prelude::*;
use bevy::window::CursorMoved;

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
    /// the last text that arrived since the previous flush, with or without a key press
    pub typed: Option<char>,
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

/// The cursor crossing a surface's edge, in the order a host reports it.
#[derive(Message, Debug, Clone, Copy)]
pub struct HoverEvent {
    pub surface: Entity,
    pub inside: bool,
}

pub fn track_cursor_hover(
    mut reader: MessageReader<HoverEvent>,
    mut query: Query<&mut CursorHover>,
) {
    for mut hover in &mut query {
        hover.entered = false;
        hover.exited = false;
    }
    for event in reader.read() {
        if let Ok(mut hover) = query.get_mut(event.surface) {
            hover.entered |= event.inside && !hover.inside;
            hover.exited |= !event.inside && hover.inside;
            hover.inside = event.inside;
        }
    }
}

/// What a host reports from the keyboard, in the order it happened.
#[derive(Message, Debug, Clone, Copy)]
pub enum KeyEvent {
    Pressed(KeyCode),
    Released(KeyCode),
    /// the text a press produced; not a key going down
    Character(char),
}

pub fn track_last_key(mut reader: MessageReader<KeyEvent>, mut last: ResMut<LastKey>) {
    last.just_pressed = false;
    last.just_released = false;
    last.typed = None;
    for event in reader.read() {
        match *event {
            KeyEvent::Pressed(code) => {
                last.code = Some(code);
                last.character = None;
                last.just_pressed = true;
            }
            KeyEvent::Released(_) => {
                last.just_released = true;
            }
            KeyEvent::Character(character) => {
                last.character = Some(character);
                last.typed = Some(character);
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
    use crate::tests::app;

    #[test]
    fn hover_reports_an_enter_or_exit_for_one_flush() {
        let mut world = World::new();
        world.init_resource::<Messages<HoverEvent>>();
        let window = world.spawn(CursorHover::default()).id();
        let enter = HoverEvent {
            surface: window,
            inside: true,
        };
        let leave = HoverEvent {
            surface: window,
            inside: false,
        };
        let track = |world: &mut World| {
            world.run_system_cached(track_cursor_hover).unwrap();
            *world.get::<CursorHover>(window).unwrap()
        };

        world.write_message(enter);
        let hover = track(&mut world);
        assert!(hover.inside && hover.entered && !hover.exited);

        let hover = track(&mut world);
        assert!(hover.inside && !hover.entered && !hover.exited);

        world.write_message(enter);
        assert!(!track(&mut world).entered);

        world.write_message(leave);
        let hover = track(&mut world);
        assert!(!hover.inside && hover.exited && !hover.entered);
    }

    #[test]
    fn hover_follows_the_order_of_a_leave_and_an_enter_in_one_flush() {
        let mut world = World::new();
        world.init_resource::<Messages<HoverEvent>>();
        let surface = world.spawn(CursorHover::default()).id();
        let cross = |world: &mut World, inside: &[bool]| {
            for &inside in inside {
                world.write_message(HoverEvent { surface, inside });
            }
            world.run_system_cached(track_cursor_hover).unwrap();
            *world.get::<CursorHover>(surface).unwrap()
        };

        cross(&mut world, &[true]);
        let hover = cross(&mut world, &[false, true]);
        assert!(hover.inside && hover.exited && hover.entered);

        let hover = cross(&mut world, &[false, true, false]);
        assert!(!hover.inside && hover.exited);
    }

    fn key(app: &mut App, code: KeyCode, pressed: bool) {
        crate::write_key(app.world_mut(), Entity::PLACEHOLDER, code, pressed);
    }

    fn character(app: &mut App, character: char) {
        crate::write_char(app.world_mut(), character);
    }

    fn pressed(app: &App) -> Vec<KeyCode> {
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        keys.get_pressed().copied().collect()
    }

    #[test]
    fn a_typed_character_holds_no_key_down() {
        let mut app = app();
        key(&mut app, KeyCode::KeyA, true);
        character(&mut app, 'a');
        crate::flush(app.world_mut());
        assert_eq!(pressed(&app), [KeyCode::KeyA]);
        let last = app.world().resource::<LastKey>();
        assert_eq!(last.code, Some(KeyCode::KeyA));
        assert_eq!(last.character, Some('a'));
        assert!(last.just_pressed);

        key(&mut app, KeyCode::KeyA, false);
        crate::flush(app.world_mut());
        assert!(pressed(&app).is_empty());
        assert!(app.world().resource::<LastKey>().just_released);
    }

    #[test]
    fn a_key_with_no_text_clears_the_last_character() {
        let mut app = app();
        key(&mut app, KeyCode::KeyA, true);
        character(&mut app, 'a');
        key(&mut app, KeyCode::ArrowLeft, true);
        crate::flush(app.world_mut());
        let last = app.world().resource::<LastKey>();
        assert_eq!(last.code, Some(KeyCode::ArrowLeft));
        assert_eq!(last.character, None);
        assert_eq!(last.typed, Some('a'));
    }

    #[test]
    fn text_with_no_key_press_is_still_the_last_character() {
        let mut app = app();
        character(&mut app, 'é');
        crate::flush(app.world_mut());
        let last = app.world().resource::<LastKey>();
        assert_eq!(last.character, Some('é'));
        assert_eq!(last.typed, Some('é'));
        assert!(!last.just_pressed);
        assert!(pressed(&app).is_empty());
    }
}
