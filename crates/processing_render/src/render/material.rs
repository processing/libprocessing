use bevy::math::Affine2;
use bevy::pbr::ExtendedMaterial;
use bevy::prelude::*;
use bevy::render::render_resource::{BlendComponent, BlendFactor, BlendOperation, BlendState};
use std::hash::{Hash, Hasher};
use std::ops::Deref;

use crate::material::ProcessingMaterial;
use crate::material::custom::{CustomMaterial, CustomMaterial3d};

/// Sketch material asset; every edit of the asset marks this changed.
#[derive(Component, Deref)]
#[require(crate::access::ShaderBindings)]
pub struct MaterialHandle(pub UntypedHandle);

/// Material assigned to a draw.
#[derive(Component, Deref)]
pub struct UntypedMaterial(pub UntypedHandle);

pub type ProcessingExtendedMaterial = ExtendedMaterial<StandardMaterial, ProcessingMaterial>;

#[derive(Clone, PartialEq, Debug)]
pub enum MaterialKey {
    Color {
        transparent: bool,
        background_image: Option<Handle<Image>>,
        uv_transform: Affine2,
        blend_state: Option<BlendState>,
    },
    Pbr {
        albedo: [u8; 4],
        roughness: u8,
        metallic: u8,
        emissive: [f32; 3],
        base_color_texture: Option<Handle<Image>>,
        uv_transform: Affine2,
        blend_state: Option<BlendState>,
        /// blend even with an opaque albedo (e.g. translucent vertex colors)
        transparent: bool,
        /// light both faces, like P3D
        two_sided: bool,
    },
    Custom {
        entity: Entity,
        blend_state: Option<BlendState>,
    },
}

/// How a draw uses the depth buffer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Depth {
    pub test: bool,
    pub write: bool,
}

impl Default for Depth {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Depth {
    pub const DEFAULT: Depth = Depth {
        test: true,
        write: true,
    };

    /// Whether the draw must come after the ones that write depth, in order.
    pub fn sorted(self) -> bool {
        !self.test || !self.write
    }

    /// Fills in the settings a material has not made; true when the result is sorted.
    pub(crate) fn apply(self, test: &mut Option<bool>, write: &mut Option<bool>) -> bool {
        if !self.test {
            test.get_or_insert(false);
        }
        if !self.write {
            write.get_or_insert(false);
        }
        *test == Some(false) || *write == Some(false)
    }
}

/// Replaces what is behind it: a solid draw in the sorted phase.
pub(crate) const SOLID: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::Zero,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

/// The alpha mode for a blend equation, or for a translucent color without one.
pub(crate) fn blended_alpha_mode(blend_state: Option<BlendState>, translucent: bool) -> AlphaMode {
    match blend_state {
        // bevy's own alpha mode for this equation
        Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING) => AlphaMode::Premultiplied,
        Some(_) => AlphaMode::Blend,
        None if translucent => AlphaMode::Blend,
        None => AlphaMode::Opaque,
    }
}

// float fields: a NaN or -0.0 key only misses the cache
impl Eq for MaterialKey {}

impl Hash for MaterialKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            MaterialKey::Color {
                transparent,
                background_image,
                uv_transform,
                blend_state,
            } => {
                transparent.hash(state);
                background_image.hash(state);
                uv_transform.to_cols_array().map(f32::to_bits).hash(state);
                blend_state.hash(state);
            }
            MaterialKey::Pbr {
                albedo,
                roughness,
                metallic,
                emissive,
                base_color_texture,
                uv_transform,
                blend_state,
                transparent,
                two_sided,
            } => {
                albedo.hash(state);
                roughness.hash(state);
                metallic.hash(state);
                emissive.map(f32::to_bits).hash(state);
                base_color_texture.hash(state);
                uv_transform.to_cols_array().map(f32::to_bits).hash(state);
                blend_state.hash(state);
                transparent.hash(state);
                two_sided.hash(state);
            }
            MaterialKey::Custom {
                entity,
                blend_state,
            } => {
                entity.hash(state);
                blend_state.hash(state);
            }
        }
    }
}

pub fn emissive_radiance(color: Color) -> [f32; 3] {
    color
        .to_linear()
        .to_f32_array_no_alpha()
        .map(|c| if c > 0.0 { c.min(f32::MAX) } else { 0.0 })
}

pub struct PbrFields {
    pub albedo: [u8; 4],
    pub roughness: u8,
    pub metallic: u8,
    pub emissive: [f32; 3],
    pub base_color_texture: Option<Handle<Image>>,
    pub uv_transform: Affine2,
    pub blend_state: Option<BlendState>,
    pub transparent: bool,
    pub two_sided: bool,
}

impl Default for PbrFields {
    fn default() -> Self {
        Self {
            albedo: [255, 255, 255, 255],
            roughness: 128,
            metallic: 0,
            emissive: [0.0; 3],
            base_color_texture: None,
            uv_transform: Affine2::IDENTITY,
            blend_state: None,
            transparent: false,
            two_sided: false,
        }
    }
}

impl From<PbrFields> for MaterialKey {
    fn from(f: PbrFields) -> Self {
        MaterialKey::Pbr {
            albedo: f.albedo,
            roughness: f.roughness,
            metallic: f.metallic,
            emissive: f.emissive,
            base_color_texture: f.base_color_texture,
            uv_transform: f.uv_transform,
            blend_state: f.blend_state,
            transparent: f.transparent,
            two_sided: f.two_sided,
        }
    }
}

impl MaterialKey {
    pub fn as_pbr(&self) -> PbrFields {
        match self {
            MaterialKey::Pbr {
                albedo,
                roughness,
                metallic,
                emissive,
                base_color_texture,
                uv_transform,
                blend_state,
                transparent,
                two_sided,
            } => PbrFields {
                albedo: *albedo,
                transparent: *transparent,
                two_sided: *two_sided,
                roughness: *roughness,
                metallic: *metallic,
                emissive: *emissive,
                base_color_texture: base_color_texture.clone(),
                uv_transform: *uv_transform,
                blend_state: *blend_state,
            },
            // going lit keeps the texture
            MaterialKey::Color {
                transparent,
                background_image,
                uv_transform,
                blend_state,
            } => PbrFields {
                base_color_texture: background_image.clone(),
                uv_transform: *uv_transform,
                blend_state: *blend_state,
                transparent: background_image.is_some() && *transparent,
                ..default()
            },
            MaterialKey::Custom { .. } => PbrFields::default(),
        }
    }

    /// The unlit key, keeping the texture.
    pub fn as_unlit(&self) -> MaterialKey {
        match self {
            MaterialKey::Color { .. } => self.clone(),
            MaterialKey::Pbr {
                base_color_texture,
                uv_transform,
                transparent,
                ..
            } => MaterialKey::Color {
                transparent: base_color_texture.is_some() && *transparent,
                background_image: base_color_texture.clone(),
                uv_transform: *uv_transform,
                blend_state: None,
            },
            MaterialKey::Custom { .. } => MaterialKey::Color {
                transparent: false,
                background_image: None,
                uv_transform: Affine2::IDENTITY,
                blend_state: None,
            },
        }
    }

    /// The same key, but rendered in the blended phase (translucent vertex colors).
    pub fn transparent(self) -> MaterialKey {
        match self {
            MaterialKey::Color {
                background_image,
                uv_transform,
                blend_state,
                ..
            } => MaterialKey::Color {
                transparent: true,
                background_image,
                uv_transform,
                blend_state,
            },
            MaterialKey::Pbr { .. } => {
                let mut pbr = self.as_pbr();
                pbr.transparent = true;
                pbr.into()
            }
            // a custom material's own alpha mode decides how it blends
            custom => custom,
        }
    }

    /// Whether the material samples a texture set with `texture()`.
    pub fn has_texture(&self) -> bool {
        match self {
            MaterialKey::Color {
                background_image, ..
            } => background_image.is_some(),
            MaterialKey::Pbr {
                base_color_texture, ..
            } => base_color_texture.is_some(),
            MaterialKey::Custom { .. } => false,
        }
    }

    /// The same key drawn solid, whatever alpha its colors have.
    pub fn opaque(self) -> MaterialKey {
        match self {
            MaterialKey::Color {
                background_image,
                uv_transform,
                ..
            } => MaterialKey::Color {
                transparent: false,
                background_image,
                uv_transform,
                blend_state: None,
            },
            MaterialKey::Pbr { .. } => {
                let mut pbr = self.as_pbr();
                pbr.transparent = false;
                pbr.albedo[3] = 255;
                pbr.blend_state = None;
                pbr.into()
            }
            MaterialKey::Custom { entity, .. } => MaterialKey::Custom {
                entity,
                blend_state: None,
            },
        }
    }

    /// The key with both faces lit; unlit keys are unchanged.
    pub fn two_sided(self) -> MaterialKey {
        match self {
            MaterialKey::Pbr { .. } => {
                let mut pbr = self.as_pbr();
                pbr.two_sided = true;
                pbr.into()
            }
            other => other,
        }
    }

    /// Whether the material is drawn in the blended phase.
    pub fn is_blended(&self) -> bool {
        match self {
            MaterialKey::Color {
                transparent,
                blend_state,
                ..
            } => *transparent || blend_state.is_some(),
            MaterialKey::Pbr {
                albedo,
                transparent,
                blend_state,
                ..
            } => *transparent || albedo[3] < 255 || blend_state.is_some(),
            MaterialKey::Custom { blend_state, .. } => blend_state.is_some(),
        }
    }

    pub fn blend_state(&self) -> Option<BlendState> {
        match self {
            MaterialKey::Color { blend_state, .. } => *blend_state,
            MaterialKey::Pbr { blend_state, .. } => *blend_state,
            MaterialKey::Custom { blend_state, .. } => *blend_state,
        }
    }

    /// The pipeline state a draw with `depth` asks of the material extension.
    pub(super) fn extension(&self, depth: Depth) -> ProcessingMaterial {
        let solid = depth.sorted() && !self.is_blended();
        ProcessingMaterial {
            blend_state: self.blend_state().or(solid.then_some(SOLID)),
            depth_test: (!depth.test).then_some(false),
            depth_write: (!depth.write).then_some(false),
            ..default()
        }
    }

    pub(super) fn to_standard_material(&self, depth: Depth) -> StandardMaterial {
        match self {
            MaterialKey::Color {
                transparent,
                background_image,
                uv_transform,
                blend_state,
            } => StandardMaterial {
                base_color: Color::WHITE,
                unlit: true,
                cull_mode: None,
                base_color_texture: background_image.clone(),
                uv_transform: *uv_transform,
                alpha_mode: blended_alpha_mode(*blend_state, *transparent || depth.sorted()),
                ..default()
            },
            MaterialKey::Pbr {
                albedo,
                roughness,
                metallic,
                emissive,
                base_color_texture,
                uv_transform,
                blend_state,
                transparent,
                two_sided,
            } => {
                let base_color = Color::srgba(
                    albedo[0] as f32 / 255.0,
                    albedo[1] as f32 / 255.0,
                    albedo[2] as f32 / 255.0,
                    albedo[3] as f32 / 255.0,
                );
                StandardMaterial {
                    base_color,
                    unlit: false,
                    cull_mode: None,
                    double_sided: *two_sided,
                    alpha_mode: blended_alpha_mode(
                        *blend_state,
                        albedo[3] < 255 || *transparent || depth.sorted(),
                    ),
                    perceptual_roughness: *roughness as f32 / 255.0,
                    metallic: *metallic as f32 / 255.0,
                    emissive: LinearRgba::from_f32_array_no_alpha(*emissive),
                    base_color_texture: base_color_texture.clone(),
                    uv_transform: *uv_transform,
                    ..default()
                }
            }
            MaterialKey::Custom { .. } => unreachable!(),
        }
    }

    pub fn to_material(
        &self,
        materials: &mut ResMut<Assets<ProcessingExtendedMaterial>>,
        depth_bias: f32,
        depth: Depth,
    ) -> UntypedHandle {
        let mut base = self.to_standard_material(depth);
        base.depth_bias = depth_bias;
        let extended = ProcessingExtendedMaterial {
            base,
            extension: self.extension(depth),
        };
        materials.add(extended).untyped()
    }
}

/// Syncs an entity's typed material component with its `UntypedMaterial`.
pub fn add_processing_materials(
    mut commands: Commands,
    meshes: Query<(Entity, &UntypedMaterial), Changed<UntypedMaterial>>,
) {
    for (entity, handle) in meshes.iter() {
        let handle = handle.deref().clone();
        let mut entity = commands.entity(entity);
        match handle.try_typed::<ProcessingExtendedMaterial>() {
            Ok(handle) => entity.insert(MeshMaterial3d(handle)),
            Err(_) => entity.remove::<MeshMaterial3d<ProcessingExtendedMaterial>>(),
        };
    }
}

pub fn add_custom_materials(
    mut commands: Commands,
    meshes: Query<(Entity, &UntypedMaterial), Changed<UntypedMaterial>>,
) {
    for (entity, handle) in meshes.iter() {
        let handle = handle.deref().clone();
        let mut entity = commands.entity(entity);
        match handle.try_typed::<CustomMaterial>() {
            Ok(handle) => entity.insert(CustomMaterial3d(handle)),
            Err(_) => entity.remove::<CustomMaterial3d>(),
        };
    }
}
