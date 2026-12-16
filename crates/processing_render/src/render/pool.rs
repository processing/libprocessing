//! Draw entities kept from flush to flush, and the meshes and materials they share.

use std::hash::Hash;

use bevy::{
    asset::UntypedAssetId,
    camera::visibility::RenderLayers,
    mesh::MeshTag,
    pbr::wireframe::{Mesh3dWireframe, Wireframe, WireframeMaterial, WireframeTopology},
    platform::collections::HashMap,
    prelude::*,
};

use super::material::{Depth, MaterialKey, UntypedMaterial};
use crate::material::custom::CustomMaterial3d;
use crate::particles::material::ParticlesMaterial;
use crate::render::material::ProcessingExtendedMaterial;

/// The graphics that owns a pooled draw entity.
#[derive(Component)]
#[relationship(relationship_target = PooledDraws)]
pub struct PooledDrawOf(pub Entity);

#[derive(Component, Default)]
#[relationship_target(relationship = PooledDrawOf, linked_spawn)]
pub struct PooledDraws(Vec<Entity>);

/// One mesh draw.
pub struct PooledDraw {
    pub mesh: Handle<Mesh>,
    /// `None` draws no surface, only the wireframe
    pub material: Option<UntypedHandle>,
    /// the instance's fill, for a material that reads it from the mesh tag
    pub tag: Option<u32>,
    pub wireframe: Option<Handle<WireframeMaterial>>,
    pub transform: Transform,
}

struct Slot {
    entity: Entity,
    mesh: AssetId<Mesh>,
    material: Option<UntypedAssetId>,
    tag: Option<u32>,
    wireframe: Option<AssetId<WireframeMaterial>>,
    visible: bool,
}

/// Idle slots kept beyond twice what the last flush used.
const POOL_SLACK: usize = 64;

/// The mesh draw entities of one graphics; slot `i` is the `i`th mesh draw of a flush.
#[derive(Component, Default)]
pub struct DrawPool {
    slots: Vec<Slot>,
    live: usize,
    prev_live: usize,
    layers: Option<RenderLayers>,
}

impl DrawPool {
    /// Starts a flush: every slot is up for reuse.
    pub fn begin(&mut self, commands: &mut Commands, layers: &RenderLayers) {
        self.prev_live = self.live;
        self.live = 0;
        if self.layers.as_ref() != Some(layers) {
            for slot in &self.slots {
                commands.entity(slot.entity).insert(layers.clone());
            }
            self.layers = Some(layers.clone());
        }
    }

    /// Draws into the next slot, rewriting the transform and whatever else changed.
    pub fn draw(&mut self, commands: &mut Commands, graphics: Entity, draw: PooledDraw) {
        let index = self.live;
        self.live += 1;
        let mesh = draw.mesh.id();
        let material = draw.material.as_ref().map(|material| material.id());
        let wireframe = draw.wireframe.as_ref().map(|wireframe| wireframe.id());

        let Some(slot) = self.slots.get_mut(index) else {
            let mut entity = commands.spawn((
                Mesh3d(draw.mesh),
                PooledDrawOf(graphics),
                draw.transform,
                Visibility::Inherited,
                self.layers.clone().unwrap_or_default(),
            ));
            if let Some(material) = draw.material {
                entity.insert(UntypedMaterial(material));
            }
            if let Some(tag) = draw.tag {
                entity.insert(MeshTag::new(tag));
            }
            if let Some(wireframe) = draw.wireframe {
                entity.insert((Wireframe, Mesh3dWireframe(wireframe)));
            }
            self.slots.push(Slot {
                entity: entity.id(),
                mesh,
                material,
                tag: draw.tag,
                wireframe,
                visible: true,
            });
            return;
        };

        let mut entity = commands.entity(slot.entity);
        entity.insert(draw.transform);
        if slot.mesh != mesh {
            slot.mesh = mesh;
            entity.insert(Mesh3d(draw.mesh));
        }
        if slot.material != material {
            slot.material = material;
            match draw.material {
                Some(material) => entity.insert(UntypedMaterial(material)),
                // the sync systems only see a changed `UntypedMaterial`, not a removed one
                None => entity.remove::<(
                    UntypedMaterial,
                    MeshMaterial3d<ProcessingExtendedMaterial>,
                    MeshMaterial3d<ParticlesMaterial>,
                    CustomMaterial3d,
                )>(),
            };
        }
        if slot.tag != draw.tag {
            slot.tag = draw.tag;
            match draw.tag {
                Some(tag) => entity.insert(MeshTag::new(tag)),
                None => entity.remove::<MeshTag>(),
            };
        }
        if slot.wireframe != wireframe {
            slot.wireframe = wireframe;
            match draw.wireframe {
                Some(wireframe) => entity.insert((Wireframe, Mesh3dWireframe(wireframe))),
                None => entity.remove::<(Wireframe, Mesh3dWireframe)>(),
            };
        }
        if !slot.visible {
            slot.visible = true;
            entity.insert(Visibility::Inherited);
        }
    }

    /// Ends a flush: hides the slots it did not reach and frees those past the slack.
    pub fn end(&mut self, commands: &mut Commands) {
        let keep = self.live * 2 + POOL_SLACK;
        if self.slots.len() > keep {
            for slot in self.slots.drain(keep..) {
                commands.entity(slot.entity).despawn();
            }
        }
        let hide_to = self.prev_live.min(self.slots.len());
        if self.live < hide_to {
            for slot in &mut self.slots[self.live..hide_to] {
                if slot.visible {
                    slot.visible = false;
                    commands.entity(slot.entity).insert(Visibility::Hidden);
                }
            }
        }
    }
}

/// The batched immediate-mode meshes of one segment, rewritten in place from flush to flush.
#[derive(Component, Default)]
pub struct BatchPool {
    slots: Vec<BatchSlot>,
    live: usize,
    prev_live: usize,
}

struct BatchSlot {
    entity: Entity,
    mesh: Handle<Mesh>,
    material: UntypedAssetId,
    tag: Option<u32>,
    visible: bool,
}

impl BatchPool {
    pub fn begin(&mut self) {
        self.prev_live = self.live;
        self.live = 0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        owner: Entity,
        layers: &RenderLayers,
        mesh: Mesh,
        material: UntypedHandle,
        tag: Option<u32>,
        transform: Transform,
    ) {
        let index = self.live;
        self.live += 1;
        let Some(slot) = self.slots.get_mut(index) else {
            let handle = meshes.add(mesh);
            let mut entity = commands.spawn((
                Mesh3d(handle.clone()),
                UntypedMaterial(material.clone()),
                PooledDrawOf(owner),
                transform,
                Visibility::Inherited,
                layers.clone(),
            ));
            if let Some(tag) = tag {
                entity.insert(MeshTag::new(tag));
            }
            self.slots.push(BatchSlot {
                entity: entity.id(),
                mesh: handle,
                material: material.id(),
                tag,
                visible: true,
            });
            return;
        };

        if meshes.insert(slot.mesh.id(), mesh).is_err() {
            return;
        }
        let mut entity = commands.entity(slot.entity);
        entity.insert(transform);
        if slot.material != material.id() {
            slot.material = material.id();
            entity.insert(UntypedMaterial(material));
        }
        if slot.tag != tag {
            slot.tag = tag;
            match tag {
                Some(tag) => entity.insert(MeshTag::new(tag)),
                None => entity.remove::<MeshTag>(),
            };
        }
        if !slot.visible {
            slot.visible = true;
            entity.insert(Visibility::Inherited);
        }
    }

    /// Ends a flush: hides the slots it did not reach and frees those past the slack.
    pub fn end(&mut self, commands: &mut Commands) {
        let keep = self.live * 2 + POOL_SLACK;
        if self.slots.len() > keep {
            for slot in self.slots.drain(keep..) {
                commands.entity(slot.entity).despawn();
            }
        }
        let hide_to = self.prev_live.min(self.slots.len());
        if self.live < hide_to {
            for slot in &mut self.slots[self.live..hide_to] {
                if slot.visible {
                    slot.visible = false;
                    commands.entity(slot.entity).insert(Visibility::Hidden);
                }
            }
        }
    }
}

/// How many frames a cached asset survives without being asked for.
const KEEP_FRAMES: u64 = 8;

/// One value per distinct key, dropped after `KEEP_FRAMES` frames unused.
pub struct Cache<K, V> {
    tick: u64,
    frame: Option<u32>,
    map: HashMap<K, (V, u64)>,
}

impl<K, V> Default for Cache<K, V> {
    fn default() -> Self {
        Self {
            tick: 0,
            frame: None,
            map: HashMap::default(),
        }
    }
}

impl<K: Eq + Hash, V: Clone> Cache<K, V> {
    pub fn get_or_insert_with(&mut self, key: K, make: impl FnOnce() -> V) -> V {
        let tick = self.tick;
        let entry = self.map.entry(key).or_insert_with(|| (make(), tick));
        entry.1 = tick;
        entry.0.clone()
    }

    pub(crate) fn end_flush(&mut self, frame: u32) {
        if self.frame == Some(frame) {
            return;
        }
        self.frame = Some(frame);
        self.tick += 1;
        let tick = self.tick;
        self.map.retain(|_, (_, used)| *used + KEEP_FRAMES >= tick);
    }
}

/// Cache key of a mesh draw's material.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct MaterialDesc {
    pub key: MaterialKey,
    /// the fill, when it has to live in the material
    pub base_color: Option<[u32; 4]>,
    /// the fill comes from each instance's mesh tag
    pub instance_fill: bool,
    pub depth_bias: u32,
    pub depth: Depth,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct WireframeKey {
    pub color: [u32; 4],
    pub width: u32,
    pub topology: WireframeTopology,
    pub depth: Depth,
}

/// A unit primitive mesh, keyed by what scaling cannot change.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShapeKey {
    Box,
    Sphere { sectors: u32, stacks: u32 },
    Cylinder { detail: u32 },
    Cone { detail: u32 },
    Plane,
    Tetrahedron,
    Torus { tube: u32, major: u32, minor: u32 },
    Capsule { length: u32, detail: u32 },
    ConicalFrustum { top: u32, detail: u32 },
}

/// The materials of batched immediate shapes, across graphics and frames.
#[derive(Resource, Default)]
pub struct BatchMaterials(pub Cache<MaterialDesc, UntypedHandle>);

/// The assets mesh draws share, across graphics and frames.
#[derive(Default)]
pub struct DrawCaches {
    pub materials: Cache<MaterialDesc, UntypedHandle>,
    pub wireframes: Cache<WireframeKey, Handle<WireframeMaterial>>,
    pub shapes: Cache<ShapeKey, Handle<Mesh>>,
}

impl DrawCaches {
    pub fn end_flush(&mut self, frame: u32) {
        self.materials.end_flush(frame);
        self.wireframes.end_flush(frame);
        self.shapes.end_flush(frame);
    }
}
