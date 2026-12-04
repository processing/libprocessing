// what a custom vertex stage needs from the mesh; the layouts mirror bevy_pbr's
import package::VertexOutput;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(5) color: vec4<f32>,
}

// the leading field of bevy_render::view::View
struct View {
    clip_from_world: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

// bevy_pbr::mesh_types::Mesh
struct Mesh {
    world_from_local: mat3x4<f32>,
    previous_world_from_local: mat3x4<f32>,
    local_from_world_transpose_a: mat2x4<f32>,
    local_from_world_transpose_b: f32,
    flags: u32,
    lightmap_uv_rect: vec2<u32>,
    first_vertex_index: u32,
    current_skin_index: u32,
    material_and_lightmap_bind_group_slot: u32,
    tag: u32,
    morph_descriptor_index: u32,
}

@group(2) @binding(0) var<storage> mesh: array<Mesh>;

fn world_from_local(instance_index: u32) -> mat4x4<f32> {
    let m = transpose(mesh[instance_index].world_from_local);
    return mat4x4<f32>(vec4(m[0], 0.0), vec4(m[1], 0.0), vec4(m[2], 0.0), vec4(m[3], 1.0));
}

fn world_normal(normal: vec3<f32>, instance_index: u32) -> vec3<f32> {
    let a = mesh[instance_index].local_from_world_transpose_a;
    let b = mesh[instance_index].local_from_world_transpose_b;
    let m = mat3x3<f32>(a[0].xyz, vec3(a[0].w, a[1].xy), vec3(a[1].zw, b));
    // a zero normal stays zero instead of becoming NaN
    if all(normal == vec3(0.0)) {
        return normal;
    }
    return normalize(m * normal);
}

fn clip_from_world(world_position: vec3<f32>) -> vec4<f32> {
    return view.clip_from_world * vec4(world_position, 1.0);
}

// the fill of this instance, linear rgba
@if(tag_is_fill)
fn instance_fill(instance_index: u32) -> vec4<f32> {
    let tag = mesh[instance_index].tag;
    let srgb = vec4<f32>(
        f32(tag & 0xffu),
        f32((tag >> 8u) & 0xffu),
        f32((tag >> 16u) & 0xffu),
        f32(tag >> 24u),
    ) / 255.0;
    let linear = select(
        pow((srgb.rgb + 0.055) / 1.055, vec3<f32>(2.4)),
        srgb.rgb / 12.92,
        srgb.rgb <= vec3<f32>(0.04045),
    );
    return vec4<f32>(linear, srgb.a);
}

// a particle's tag is its index, not a fill
@if(!tag_is_fill)
fn instance_fill(instance_index: u32) -> vec4<f32> {
    return vec4<f32>(1.0);
}

// the color a vertex is drawn in: its own color times the fill
fn fill_color(vertex: Vertex) -> vec4<f32> {
    return vertex.color * instance_fill(vertex.instance_index);
}

// the `VertexOutput` of an untouched `vertex`
fn vertex_output(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    out.world_position = world_from_local(vertex.instance_index) * vec4(vertex.position, 1.0);
    out.position = clip_from_world(out.world_position.xyz);
    out.world_normal = world_normal(vertex.normal, vertex.instance_index);
    out.uv = vertex.uv;
    out.color = fill_color(vertex);
    return out;
}
