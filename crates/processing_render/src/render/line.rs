//! Strokes in 3D: line segments drawn as camera-facing capsules by one material.

use bevy::asset::RenderAssetUsages;
use bevy::asset::embedded_asset;
use bevy::material::descriptor::RenderPipelineDescriptor;
use bevy::material::specialize::SpecializedMeshPipelineError;
use bevy::mesh::{Indices, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, BlendState, ShaderType, VertexFormat};
use bevy::shader::{ShaderDefVal, ShaderRef};

/// The far end of the segment a vertex belongs to.
pub const ATTRIBUTE_OTHER_END: MeshVertexAttribute =
    MeshVertexAttribute::new("Line_OtherEnd", 742_915_301, VertexFormat::Float32x3);

/// Side, end, weight at this end, weight at the other end.
pub const ATTRIBUTE_LINE_PARAMS: MeshVertexAttribute =
    MeshVertexAttribute::new("Line_Params", 742_915_302, VertexFormat::Float32x4);

/// The color at the far end, for an end the near plane cuts.
pub const ATTRIBUTE_OTHER_COLOR: MeshVertexAttribute =
    MeshVertexAttribute::new("Line_OtherColor", 742_915_303, VertexFormat::Float32x4);

const SHADER: &str = "embedded://processing_render/render/line.wgsl";

pub struct LineMaterialPlugin;

impl Plugin for LineMaterialPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "line.wgsl");
        app.add_plugins(MaterialPlugin::<LineMaterial>::default());

        let mut materials = app.world_mut().resource_mut::<Assets<LineMaterial>>();
        let handles = LineMaterials {
            opaque: materials.add(LineMaterial::new(false, None)),
            blended: materials.add(LineMaterial::new(true, None)),
        };
        app.insert_resource(handles);
    }
}

/// The materials strokes share when no blend mode is set.
#[derive(Resource)]
pub struct LineMaterials {
    pub opaque: Handle<LineMaterial>,
    /// for strokes with a translucent color
    pub blended: Handle<LineMaterial>,
}

#[derive(Clone, Copy, Debug, ShaderType)]
pub struct LineUniform {
    /// 0 keeps the weight in pixels; 1 scales it with distance
    pub perspective: u32,
    /// the fraction of its distance a stroke is pulled toward the camera
    pub depth_bias: f32,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[bind_group_data(LineMaterialKey)]
pub struct LineMaterial {
    #[uniform(0)]
    pub uniform: LineUniform,
    pub blended: bool,
    /// a `blend_mode()` other than the default
    pub blend_state: Option<BlendState>,
}

#[derive(Eq, PartialEq, Hash, Copy, Clone)]
pub struct LineMaterialKey {
    blended: bool,
    blend_state: Option<BlendState>,
}

impl From<&LineMaterial> for LineMaterialKey {
    fn from(material: &LineMaterial) -> Self {
        Self {
            blended: material.is_blended(),
            blend_state: material.blend_state,
        }
    }
}

impl LineMaterial {
    pub fn new(blended: bool, blend_state: Option<BlendState>) -> Self {
        Self {
            uniform: LineUniform {
                perspective: 0,
                depth_bias: 1e-3,
            },
            blended,
            blend_state,
        }
    }

    fn is_blended(&self) -> bool {
        self.blended || self.blend_state.is_some()
    }
}

impl Material for LineMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.is_blended() {
            AlphaMode::Blend
        } else {
            // edges are antialiased by sample mask, not alpha
            AlphaMode::Opaque
        }
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let vertex_layout = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            ATTRIBUTE_OTHER_END.at_shader_location(1),
            ATTRIBUTE_LINE_PARAMS.at_shader_location(2),
            Mesh::ATTRIBUTE_COLOR.at_shader_location(3),
            ATTRIBUTE_OTHER_COLOR.at_shader_location(4),
        ])?;
        descriptor.vertex.buffers = vertex_layout;
        // the quads face the camera whichever way the segment runs
        descriptor.primitive.cull_mode = None;

        // one source for both stages
        let def = if key.bind_group_data.blended {
            ShaderDefVal::from("LINE_BLENDED")
        } else {
            ShaderDefVal::UInt("MSAA_SAMPLES".into(), key.mesh_key.msaa_samples())
        };
        descriptor.vertex.shader_defs.push(def.clone());
        if let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push(def);
            if let Some(blend_state) = key.bind_group_data.blend_state {
                for target in fragment.targets.iter_mut().flatten() {
                    target.blend = Some(blend_state);
                }
            }
        }
        Ok(())
    }
}

/// One end of a stroke segment.
#[derive(Debug, Clone, Copy)]
pub struct LineEnd {
    pub position: Vec3,
    pub color: Color,
    pub weight: f32,
}

/// The vertex data of a mesh of segments.
#[derive(Default)]
struct Segments {
    positions: Vec<[f32; 3]>,
    other_ends: Vec<[f32; 3]>,
    params: Vec<[f32; 4]>,
    colors: Vec<[f32; 4]>,
    other_colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Segments {
    fn push(&mut self, start: LineEnd, finish: LineEnd, weight_scale: f32) {
        let base = self.positions.len() as u32;
        for (end, this, other) in [(0.0, start, finish), (1.0, finish, start)] {
            let color = this.color.to_linear().to_f32_array();
            let other_color = other.color.to_linear().to_f32_array();
            for side in [-1.0, 1.0] {
                self.positions.push(this.position.to_array());
                self.other_ends.push(other.position.to_array());
                self.params.push([
                    side,
                    end,
                    this.weight * weight_scale,
                    other.weight * weight_scale,
                ]);
                self.colors.push(color);
                self.other_colors.push(other_color);
            }
        }
        self.indices
            .extend([0, 1, 2, 2, 1, 3].map(|i: u32| base + i));
    }

    fn build(self) -> Option<Mesh> {
        if self.indices.is_empty() {
            return None;
        }
        Some(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(ATTRIBUTE_OTHER_END, self.other_ends)
            .with_inserted_attribute(ATTRIBUTE_LINE_PARAMS, self.params)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_attribute(ATTRIBUTE_OTHER_COLOR, self.other_colors)
            .with_inserted_indices(Indices::U32(self.indices)),
        )
    }
}

/// Strokes being accumulated; translucent ones go to a mesh of their own.
pub struct LineMesh {
    opaque: Segments,
    blended: Segments,
    /// physical pixels per unit of stroke weight
    weight_scale: f32,
}

impl LineMesh {
    pub fn new(weight_scale: f32) -> Self {
        Self {
            opaque: Segments::default(),
            blended: Segments::default(),
            weight_scale,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.opaque.indices.is_empty() && self.blended.indices.is_empty()
    }

    /// A segment from `start` to `finish`; color and weight blend along it.
    pub fn segment(&mut self, start: LineEnd, finish: LineEnd) {
        let ends = [&start, &finish];
        // invisible or non-finite
        if ends
            .iter()
            .all(|end| end.weight <= 0.0 || end.color.alpha() <= 0.0)
            || ends
                .iter()
                .any(|end| !end.position.is_finite() || !end.weight.is_finite())
        {
            return;
        }
        let translucent = ends.iter().any(|end| end.color.alpha() < 1.0);
        let segments = if translucent {
            &mut self.blended
        } else {
            &mut self.opaque
        };
        segments.push(start, finish, self.weight_scale);
    }

    /// A dot as wide as its weight.
    pub fn point(&mut self, at: LineEnd) {
        self.segment(at, at);
    }

    /// The opaque and the translucent segments, each as a mesh if there are any.
    pub fn build(self) -> (Option<Mesh>, Option<Mesh>) {
        (self.opaque.build(), self.blended.build())
    }
}
