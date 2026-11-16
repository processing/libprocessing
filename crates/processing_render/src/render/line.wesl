// stroke segments drawn as camera-facing capsules, widened in screen space with round ends
import bevy_pbr::render::{
    mesh_functions::get_world_from_local,
    mesh_view_bindings::view,
};

struct LineMaterial {
    // 0 keeps the weight in pixels; 1 scales it with distance
    perspective: u32,
    // the fraction of its distance a stroke is pulled toward the camera
    depth_bias: f32,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> material: LineMaterial;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    // this vertex's end of the segment
    @location(0) position: vec3<f32>,
    // the other end
    @location(1) other: vec3<f32>,
    // side (-1 or 1), end (0 = start, 1 = finish), weight at this end, weight at the other end
    @location(2) params: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) other_color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    // pixels along the segment from its start, and pixels across it
    @location(1) @interpolate(linear) along_across: vec2<f32>,
    // the segment's length in pixels
    @location(2) @interpolate(flat) segment_length: f32,
    // half the width in pixels at the start and at the finish
    @location(3) @interpolate(flat) half_widths: vec2<f32>,
};

const EPSILON: f32 = 4.88e-04;

// clip position with P3D's stroke depth bias
fn clip_position(world_from_local: mat4x4<f32>, position: vec3<f32>) -> vec4<f32> {
    var view_position = view.view_from_world * world_from_local * vec4(position, 1.0);
    // orthographic
    if view.clip_from_view[3][3] == 1.0 {
        view_position.z += material.depth_bias * abs(view_position.z);
    } else {
        view_position = vec4(view_position.xyz * (1.0 - material.depth_bias), view_position.w);
    }
    return view.clip_from_view * view_position;
}

// how far `a` moves toward `b` to reach the near plane; 0 when it stays
fn near_plane_cut(a: vec4<f32>, b: vec4<f32>) -> f32 {
    if a.z > a.w && b.z <= b.w {
        let distance_a = a.z - a.w;
        let distance_b = b.z - b.w;
        return distance_a / (distance_a - distance_b) + EPSILON;
    }
    return 0.0;
}

// half the stroke width in pixels at a clip-space point
fn half_width_pixels(weight: f32, clip_w: f32) -> f32 {
    if material.perspective == 0u {
        return weight * 0.5;
    }
    // pixels per world unit at this depth
    let scale = abs(view.clip_from_view[1][1]) * view.viewport.w * 0.5 / max(clip_w, EPSILON);
    return weight * 0.5 * scale;
}

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    let world_from_local = get_world_from_local(vertex.instance_index);
    let unclipped_this = clip_position(world_from_local, vertex.position);
    let unclipped_other = clip_position(world_from_local, vertex.other);

    // an end behind the near plane moves onto it, with the color and weight there
    let cut_this = near_plane_cut(unclipped_this, unclipped_other);
    let cut_other = near_plane_cut(unclipped_other, unclipped_this);
    let clip_this = mix(unclipped_this, unclipped_other, cut_this);
    let clip_other = mix(unclipped_other, unclipped_this, cut_other);
    let weight_this = mix(vertex.params.z, vertex.params.w, cut_this);
    let weight_other = mix(vertex.params.w, vertex.params.z, cut_other);

    let half_viewport = view.viewport.zw * 0.5;
    let screen_this = clip_this.xy / clip_this.w * half_viewport;
    let screen_other = clip_other.xy / clip_other.w * half_viewport;

    let side = vertex.params.x;
    let is_finish = vertex.params.y;

    var toward_other = screen_other - screen_this;
    let segment_length = length(toward_other);
    if segment_length > 1e-4 {
        toward_other = toward_other / segment_length;
    } else {
        // a point: any direction makes a square that the fragment shader rounds into a dot
        toward_other = vec2(1.0 - 2.0 * is_finish, 0.0);
    }
    // from the segment's start to its finish, the same for all four vertices
    let direction = toward_other * (1.0 - 2.0 * is_finish);
    let normal = vec2(-direction.y, direction.x);

    let half_width_this = half_width_pixels(weight_this, clip_this.w);
    let half_width_other = half_width_pixels(weight_other, clip_other.w);
    // the quad covers the wider end, plus a pixel for the antialiased edge
    let reach = max(half_width_this, half_width_other) + 1.0;
    let offset = normal * side * reach - toward_other * reach;

    var out: VertexOutput;
    out.clip_position = vec4(
        clip_this.xy + offset / half_viewport * clip_this.w,
        clip_this.z,
        clip_this.w,
    );
    out.color = mix(vertex.color, vertex.other_color, cut_this);
    out.along_across = vec2(mix(-reach, segment_length + reach, is_finish), side * reach);
    out.segment_length = segment_length;
    out.half_widths = mix(
        vec2(half_width_this, half_width_other),
        vec2(half_width_other, half_width_this),
        is_finish,
    );
    return out;
}

struct FragmentOutput {
    @location(0) color: vec4<f32>,
    @if(!LINE_BLENDED)
    @builtin(sample_mask) sample_mask: u32,
};

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    let along = in.along_across.x;
    let across = in.along_across.y;

    // distance to the center line rounds the ends
    let nearest = clamp(along, 0.0, in.segment_length);
    let distance = length(vec2(along - nearest, across));
    let half_width = mix(
        in.half_widths.x,
        in.half_widths.y,
        nearest / max(in.segment_length, 1e-4),
    );
    let coverage = 1.0 - smoothstep(half_width - 0.5, half_width + 0.5, distance);

    var out: FragmentOutput;
    @if(LINE_BLENDED) {
    if coverage <= 0.0 {
        discard;
    }
    out.color = vec4(in.color.rgb, in.color.a * coverage);
    } @else {
    // coverage becomes an MSAA sample mask
    let samples = u32(round(coverage * f32(constants::MSAA_SAMPLES)));
    if samples == 0u {
        discard;
    }
    out.color = in.color;
    out.sample_mask = (1u << samples) - 1u;
    }
    return out;
}
