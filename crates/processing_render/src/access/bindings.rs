use bevy::{platform::collections::HashMap, prelude::*};

/// The shader a custom material draws with.
#[derive(Component)]
pub struct MaterialShader(pub Entity);

/// An entity bound to a shader parameter, and whether the shader writes it.
#[derive(Clone, Copy)]
pub struct Bound {
    pub entity: Entity,
    pub writes: bool,
}

/// The entities bound to a shader's parameters, by parameter name.
#[derive(Component, Default)]
pub struct ShaderBindings(HashMap<String, Bound>);

impl ShaderBindings {
    pub fn bind(&mut self, name: impl Into<String>, bound: Option<Bound>) {
        let name = name.into();
        match bound {
            Some(bound) => {
                self.0.insert(name, bound);
            }
            None => {
                self.0.remove(&name);
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = Bound> + '_ {
        self.0.values().copied()
    }
}
