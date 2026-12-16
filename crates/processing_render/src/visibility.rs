use bevy::{
    camera::{
        primitives::{Aabb, Frustum, Sphere},
        visibility::{
            NoCpuCulling, NoFrustumCulling, RenderLayers, SetViewVisibility, VisibilityClass,
            VisibilityRange, VisibilitySystems, VisibleEntities, VisibleEntityRanges,
            check_visibility_cpu_culling, check_visibility_ranges,
        },
    },
    ecs::{query::QueryData, schedule::ScheduleCleanupPolicy},
    math::Affine3A,
    prelude::*,
    utils::Parallel,
};

/// Visibility grouped by render layer.
pub struct LayerVisibilityPlugin;

impl Plugin for LayerVisibilityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            check_visibility
                .in_set(VisibilitySystems::CheckVisibility)
                .after(check_visibility_ranges),
        );
    }

    fn cleanup(&self, app: &mut App) {
        app.world_mut()
            .schedule_scope(PostUpdate, |world, schedule| {
                schedule.remove_systems_in_set(
                    check_visibility_cpu_culling,
                    world,
                    ScheduleCleanupPolicy::RemoveSystemsOnly,
                )
            })
            .expect("bevy's visibility system is registered in PostUpdate");
        if let Some(mut settings) = app
            .world_mut()
            .get_resource_mut::<bevy::light::cluster::GlobalClusterSettings>()
        {
            settings.gpu_clustering = None;
        }
    }
}

enum Bounds {
    Unculled,
    Aabb(Aabb, Affine3A, Sphere),
    Sphere(Sphere),
}

struct Candidate {
    entity: Entity,
    classes: VisibilityClass,
    bounds: Bounds,
    ranged: bool,
}

impl Candidate {
    fn in_view(
        &self,
        view: Entity,
        frustum: &Frustum,
        cull: bool,
        ranges: Option<&VisibleEntityRanges>,
    ) -> bool {
        if self.ranged && ranges.is_some_and(|r| !r.entity_is_in_range_of_view(self.entity, view)) {
            return false;
        }
        if !cull {
            return true;
        }
        match &self.bounds {
            Bounds::Unculled => true,
            Bounds::Aabb(aabb, world_from_local, sphere) => {
                frustum.intersects_sphere(sphere, false)
                    && frustum.intersects_obb(aabb, world_from_local, true, false)
            }
            Bounds::Sphere(sphere) => frustum.intersects_sphere(sphere, false),
        }
    }
}

#[derive(Default)]
struct State {
    candidates: Vec<Candidate>,
    by_layer: Vec<Vec<u32>>,
    seen: Vec<u32>,
    visible: Vec<u64>,
}

impl State {
    fn clear(&mut self) {
        self.candidates.clear();
        for bucket in &mut self.by_layer {
            bucket.clear();
        }
        self.visible.fill(0);
    }

    fn bucket(&mut self, layer: usize) -> &mut Vec<u32> {
        if self.by_layer.len() <= layer {
            self.by_layer.resize_with(layer + 1, Vec::new);
        }
        &mut self.by_layer[layer]
    }

    fn mark(&mut self, entity: Entity) {
        let index = entity.index_u32() as usize;
        let word = index / 64;
        if self.visible.len() <= word {
            self.visible.resize(word + 1, 0);
        }
        self.visible[word] |= 1 << (index % 64);
    }

    fn is_marked(&self, entity: Entity) -> bool {
        let index = entity.index_u32() as usize;
        self.visible
            .get(index / 64)
            .is_some_and(|word| word & (1 << (index % 64)) != 0)
    }
}

#[derive(QueryData)]
struct VisibilityCandidate {
    entity: Entity,
    inherited: &'static InheritedVisibility,
    classes: Option<&'static VisibilityClass>,
    layers: Option<&'static RenderLayers>,
    aabb: Option<&'static Aabb>,
    sphere: Option<&'static Sphere>,
    transform: &'static GlobalTransform,
    no_frustum_culling: Has<NoFrustumCulling>,
    ranged: Has<VisibilityRange>,
}

fn check_visibility(
    mut state: Local<State>,
    mut thread_candidates: Local<Parallel<Vec<(Candidate, RenderLayers)>>>,
    mut views: Query<(
        Entity,
        &mut VisibleEntities,
        &Frustum,
        Option<&RenderLayers>,
        &Camera,
        Has<NoCpuCulling>,
    )>,
    entities: Query<VisibilityCandidate, (With<ViewVisibility>, Without<NoCpuCulling>)>,
    mut view_visibility: Query<(Entity, &mut ViewVisibility), Without<NoCpuCulling>>,
    ranges: Option<Res<VisibleEntityRanges>>,
) {
    let state = &mut *state;
    state.clear();

    entities.par_iter().for_each_init(
        || thread_candidates.borrow_local_mut(),
        |queue, item| {
            if !item.inherited.get() {
                return;
            }
            let transform = item.transform;
            let bounds = match (item.no_frustum_culling, item.aabb, item.sphere) {
                (true, ..) => Bounds::Unculled,
                (false, Some(aabb), _) => {
                    let world_from_local = transform.affine();
                    let sphere = Sphere {
                        center: world_from_local.transform_point3a(aabb.center),
                        radius: transform.radius_vec3a(aabb.half_extents),
                    };
                    Bounds::Aabb(*aabb, world_from_local, sphere)
                }
                (false, None, Some(sphere)) => Bounds::Sphere(*sphere),
                (false, None, None) => Bounds::Unculled,
            };
            queue.push((
                Candidate {
                    entity: item.entity,
                    classes: item.classes.cloned().unwrap_or_default(),
                    bounds,
                    ranged: item.ranged,
                },
                item.layers.cloned().unwrap_or_default(),
            ));
        },
    );

    for queue in thread_candidates.iter_mut() {
        for (candidate, layers) in queue.drain(..) {
            let index = state.candidates.len() as u32;
            state.candidates.push(candidate);
            for layer in layers.iter() {
                state.bucket(layer).push(index);
            }
        }
    }

    let ranges = ranges.as_deref();
    for (view, mut visible_entities, frustum, view_layers, camera, no_cpu_culling) in &mut views {
        if !camera.is_active {
            continue;
        }
        visible_entities.clear_all();

        state.seen.clear();
        for layer in view_layers.unwrap_or_default().iter() {
            if let Some(bucket) = state.by_layer.get(layer) {
                state.seen.extend_from_slice(bucket);
            }
        }
        if view_layers.is_some_and(|layers| layers.iter().nth(1).is_some()) {
            state.seen.sort_unstable();
            state.seen.dedup();
        }

        for i in 0..state.seen.len() {
            let candidate = &state.candidates[state.seen[i] as usize];
            if !candidate.in_view(view, frustum, !no_cpu_culling, ranges) {
                continue;
            }
            let entity = candidate.entity;
            for class in candidate.classes.iter() {
                visible_entities.get_mut(*class).push(entity);
            }
            state.mark(entity);
        }

        for list in visible_entities.entities.values_mut() {
            list.sort_unstable();
        }
    }

    view_visibility
        .par_iter_mut()
        .for_each(|(entity, mut visibility)| {
            if state.is_marked(entity) {
                visibility.set_visible();
            }
        });
}
