use bevy::input::ButtonState;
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
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};

    #[test]
    fn hover_reports_an_enter_or_exit_for_one_flush() {
        let mut world = World::new();
        world.init_resource::<Messages<CursorEntered>>();
        world.init_resource::<Messages<CursorLeft>>();
        let window = world.spawn(CursorHover::default()).id();
        let track = |world: &mut World| {
            world.run_system_cached(track_cursor_hover).unwrap();
            *world.get::<CursorHover>(window).unwrap()
        };

        world.write_message(CursorEntered { window });
        let hover = track(&mut world);
        assert!(hover.inside && hover.entered && !hover.exited);

        let hover = track(&mut world);
        assert!(hover.inside && !hover.entered && !hover.exited);

        world.write_message(CursorEntered { window });
        assert!(!track(&mut world).entered);

        world.write_message(CursorLeft { window });
        let hover = track(&mut world);
        assert!(!hover.inside && hover.exited && !hover.entered);
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((bevy::input::InputPlugin, crate::InputPlugin));
        app.add_message::<CursorMoved>();
        app
    }

    fn key(app: &mut App, code: KeyCode, pressed: bool) {
        let window = Entity::PLACEHOLDER;
        let state = match pressed {
            true => ButtonState::Pressed,
            false => ButtonState::Released,
        };
        app.world_mut().write_message(KeyboardInput {
            key_code: code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window,
        });
        app.world_mut().write_message(match pressed {
            true => KeyEvent::Pressed(code),
            false => KeyEvent::Released(code),
        });
    }

    fn pressed(app: &App) -> Vec<KeyCode> {
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        keys.get_pressed().copied().collect()
    }

    #[test]
    fn a_typed_character_holds_no_key_down() {
        let mut app = app();
        key(&mut app, KeyCode::KeyA, true);
        app.world_mut().write_message(KeyEvent::Character('a'));
        app.update();
        assert_eq!(pressed(&app), [KeyCode::KeyA]);
        let last = app.world().resource::<LastKey>();
        assert_eq!(last.code, Some(KeyCode::KeyA));
        assert_eq!(last.character, Some('a'));
        assert!(last.just_pressed);

        key(&mut app, KeyCode::KeyA, false);
        app.update();
        assert!(pressed(&app).is_empty());
        assert!(app.world().resource::<LastKey>().just_released);
    }

    #[test]
    fn a_key_with_no_text_clears_the_last_character() {
        let mut app = app();
        key(&mut app, KeyCode::KeyA, true);
        app.world_mut().write_message(KeyEvent::Character('a'));
        key(&mut app, KeyCode::ArrowLeft, true);
        app.update();
        let last = app.world().resource::<LastKey>();
        assert_eq!(last.code, Some(KeyCode::ArrowLeft));
        assert_eq!(last.character, None);
    }

    #[test]
    fn text_with_no_key_press_is_still_the_last_character() {
        let mut app = app();
        app.world_mut().write_message(KeyEvent::Character('é'));
        app.update();
        let last = app.world().resource::<LastKey>();
        assert_eq!(last.character, Some('é'));
        assert!(!last.just_pressed);
        assert!(pressed(&app).is_empty());
    }
}
