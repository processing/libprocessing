struct Globals {
    time: f32,
    delta_time: f32,
    frame_count: u32,
}

@group(0) @binding(8) var<uniform> globals: Globals;

// what a custom fragment stage receives: `world_position`, `world_normal`, `uv`, `color`
alias VertexOutput = bevy_pbr::render::forward_io::VertexOutput;
