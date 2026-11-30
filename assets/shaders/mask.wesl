import { lygia::generative::snoise::snoise3 };
import { processing::{globals, VertexOutput} };
import { processing::material::mask };

@group(3) @binding(0) var<uniform> color: vec4<f32>;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let p = mesh.world_position.xyz * 0.03 + globals.time * 0.1;
    let alpha = snoise3(p) * 0.5 + 0.5;

    // discards this fragment when alpha is below the material's mask cutoff
    mask(alpha);
    return vec4(color.rgb, 1.0);
}
