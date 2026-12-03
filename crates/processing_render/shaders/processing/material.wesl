// What a custom fragment stage can ask of its material:
//
//     import { processing::material::{mask, mask_cutoff} };
//
//     @fragment
//     fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
//         let color = ...;
//         mask(color.a);
//         return color;
//     }

// the alpha the material's `mask()` cuts below; 0 without a mask
// (material bindings from 100 up are the engine's; a shader's own go below)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> mask_cutoff: f32;

// drops the fragment when the material's mask cuts `alpha` away
fn mask(alpha: f32) {
    if alpha < mask_cutoff {
        discard;
    }
}
