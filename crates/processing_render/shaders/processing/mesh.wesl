// The vertex stage every mesh draw runs, in pieces a custom vertex shader can reuse:
//
//     @vertex
//     fn vertex(vertex_in: Vertex) -> VertexOutput {
//         var vertex = vertex_input(vertex_in);
//         vertex.position.y += 1.0;
//         return vertex_output(vertex);
//     }
import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    mesh_types::MESH_FLAGS_SKIN_INSTANCE_COMPOSE_BIT,
    skinning,
    morph::{morph_position, morph_normal, morph_tangent},
    forward_io,
    view_transformations::position_world_to_clip,
};

// a vertex as the stage works on it: `position`, `normal`, `uv`, `color`
alias MeshVertex = forward_io::UncompressedVertex;
alias VertexOutput = forward_io::VertexOutput;

// a vertex as the mesh stores it: forward_io's Vertex, without the attributes a mesh lacks
struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @if(VERTEX_POSITIONS && VERTEX_POSITIONS_COMPRESSED)
    @location(0) compressed_position: vec4<f32>,
    @if(VERTEX_POSITIONS && !VERTEX_POSITIONS_COMPRESSED)
    @location(0) position: vec3<f32>,
    @if(VERTEX_NORMALS && VERTEX_NORMALS_COMPRESSED)
    @location(1) compressed_normal: vec2<f32>,
    @if(VERTEX_NORMALS && !VERTEX_NORMALS_COMPRESSED)
    @location(1) normal: vec3<f32>,
    @if(VERTEX_UVS_A && VERTEX_UVS_A_COMPRESSED && !MESH_UVS_MISSING)
    @location(2) compressed_uv: vec2<f32>,
    @if(VERTEX_UVS_A && !VERTEX_UVS_A_COMPRESSED && !MESH_UVS_MISSING)
    @location(2) uv: vec2<f32>,
    @if(VERTEX_UVS_B && VERTEX_UVS_B_COMPRESSED)
    @location(3) compressed_uv_b: vec2<f32>,
    @if(VERTEX_UVS_B && !VERTEX_UVS_B_COMPRESSED)
    @location(3) uv_b: vec2<f32>,
    @if(VERTEX_TANGENTS && VERTEX_TANGENTS_COMPRESSED)
    @location(4) compressed_tangent: vec2<f32>,
    @if(VERTEX_TANGENTS && !VERTEX_TANGENTS_COMPRESSED)
    @location(4) tangent: vec4<f32>,
    @if(VERTEX_COLORS && !MESH_COLORS_MISSING)
    @location(5) color: vec4<f32>,
    @if(SKINNED)
    @location(6) joint_indices: vec4<u32>,
    @if(SKINNED)
    @location(7) joint_weights: vec4<f32>,
    @if(MORPH_TARGETS)
    @builtin(vertex_index) index: u32,
};

// forward_io's decompress_vertex, for the `Vertex` above
fn decompress_vertex(vertex_in: Vertex, instance_index: u32) -> MeshVertex {
    let mesh_metadata = mesh_functions::get_metadata(instance_index);
    var uncompressed_vertex: MeshVertex;
    uncompressed_vertex.instance_index = instance_index;
@if(VERTEX_POSITIONS && VERTEX_POSITIONS_COMPRESSED)
    uncompressed_vertex.position = bevy_render::utils::decompress_vertex_position(vertex_in.compressed_position, mesh_metadata.aabb_center, mesh_metadata.aabb_half_extents);
@if(VERTEX_POSITIONS && !VERTEX_POSITIONS_COMPRESSED)
    uncompressed_vertex.position = vertex_in.position;
@if(VERTEX_NORMALS && VERTEX_NORMALS_COMPRESSED)
    uncompressed_vertex.normal = bevy_render::utils::decompress_vertex_normal(vertex_in.compressed_normal);
@if(VERTEX_NORMALS && !VERTEX_NORMALS_COMPRESSED)
    uncompressed_vertex.normal = vertex_in.normal;
@if(VERTEX_UVS_A && MESH_UVS_MISSING)
    uncompressed_vertex.uv = vec2<f32>(0.0);
@if(VERTEX_UVS_A && VERTEX_UVS_A_COMPRESSED && !MESH_UVS_MISSING) {
    let uv_min_and_extents_a = mesh_metadata.uv_channels_min_and_extents[0];
    uncompressed_vertex.uv = bevy_render::utils::decompress_vertex_uv(vertex_in.compressed_uv, uv_min_and_extents_a);
}
@if(VERTEX_UVS_A && !VERTEX_UVS_A_COMPRESSED && !MESH_UVS_MISSING)
    uncompressed_vertex.uv = vertex_in.uv;
@if(VERTEX_UVS_B && VERTEX_UVS_B_COMPRESSED) {
    let uv_min_and_extents_b = mesh_metadata.uv_channels_min_and_extents[1];
    uncompressed_vertex.uv_b = bevy_render::utils::decompress_vertex_uv(vertex_in.compressed_uv_b, uv_min_and_extents_b);
}
@if(VERTEX_UVS_B && !VERTEX_UVS_B_COMPRESSED)
    uncompressed_vertex.uv_b = vertex_in.uv_b;
@if(VERTEX_TANGENTS && VERTEX_TANGENTS_COMPRESSED)
    uncompressed_vertex.tangent = bevy_render::utils::decompress_vertex_tangent(vertex_in.compressed_tangent);
@if(VERTEX_TANGENTS && !VERTEX_TANGENTS_COMPRESSED)
    uncompressed_vertex.tangent = vertex_in.tangent;
@if(VERTEX_COLORS && MESH_COLORS_MISSING)
    uncompressed_vertex.color = vec4<f32>(1.0);
@if(VERTEX_COLORS && !MESH_COLORS_MISSING)
    uncompressed_vertex.color = vertex_in.color;
@if(SKINNED) {
    uncompressed_vertex.joint_indices = vertex_in.joint_indices;
    uncompressed_vertex.joint_weights = vertex_in.joint_weights;
}
@if(MORPH_TARGETS)
    uncompressed_vertex.index = vertex_in.index;
    return uncompressed_vertex;
}

// the fill of this instance, linear rgba; r is in the low byte of the tag
@if(INSTANCE_FILL)
fn instance_fill(instance_index: u32) -> vec4<f32> {
    let tag = mesh_functions::get_tag(instance_index);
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
@else
fn instance_fill(instance_index: u32) -> vec4<f32> {
    return vec4<f32>(1.0);
}

// the color a vertex is drawn in: its own color times the fill
@if(VERTEX_COLORS)
fn fill_color(vertex: MeshVertex) -> vec4<f32> {
    return vertex.color * instance_fill(vertex.instance_index);
}

@if(MORPH_TARGETS)
/// The instance_index parameter must match vertex_in.instance_index. This is a work around for a wgpu dx12 bug.
/// See https://github.com/gfx-rs/naga/issues/2416
fn morph_vertex(vertex_in: MeshVertex, instance_index: u32) -> MeshVertex {
    var vertex = vertex_in;
    let first_vertex = mesh[instance_index].first_vertex_index;
    let vertex_index = vertex.index - first_vertex;
    let morph_descriptor_index = mesh[instance_index].morph_descriptor_index;

    let weight_count = bevy_pbr::render::morph::layer_count(morph_descriptor_index);
    for (var i: u32 = 0u; i < weight_count; i ++) {
        let weight = bevy_pbr::render::morph::weight_at(i, morph_descriptor_index);
        if weight == 0.0 {
            continue;
        }
        vertex.position += weight * morph_position(vertex_index, i, morph_descriptor_index);
        @if(VERTEX_NORMALS)
        vertex.normal += weight * morph_normal(vertex_index, i, morph_descriptor_index);
        @if(VERTEX_TANGENTS)
        vertex.tangent += vec4(weight * morph_tangent(vertex_index, i, morph_descriptor_index), 0.0);
    }
    return vertex;
}

// the vertex ready to be changed: decompressed, with its morph targets applied
fn vertex_input(vertex_in: Vertex) -> MeshVertex {
    let vertex = decompress_vertex(vertex_in, vertex_in.instance_index);
@if(MORPH_TARGETS)
    return morph_vertex(vertex, vertex_in.instance_index);
@else
    return vertex;
}

// what the fragment stage receives for `vertex`
fn vertex_output(vertex: MeshVertex) -> VertexOutput {
    var out: VertexOutput;

    let mesh_world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);

@if(SKINNED)
    var world_from_local = skinning::skin_model(
        vertex.joint_indices,
        vertex.joint_weights,
        vertex.instance_index
    );
@else
    var world_from_local = mesh_world_from_local;
@if(SKINNED)
    if (mesh[vertex.instance_index].flags & MESH_FLAGS_SKIN_INSTANCE_COMPOSE_BIT) != 0u {
        world_from_local = mesh_world_from_local * world_from_local;
    }

@if(VERTEX_NORMALS && SKINNED)
    out.world_normal = skinning::skin_normals(world_from_local, vertex.normal);
@if(VERTEX_NORMALS && !SKINNED)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(
        vertex.normal,
        vertex.instance_index
    );

@if(VERTEX_POSITIONS)
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
@if(VERTEX_POSITIONS)
    out.position = position_world_to_clip(out.world_position.xyz);

@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;

@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(
        world_from_local,
        vertex.tangent,
        vertex.instance_index
    );

@if(VERTEX_COLORS)
    out.color = fill_color(vertex);

@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex.instance_index;

@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex.instance_index, mesh_world_from_local[3]);

    return out;
}
