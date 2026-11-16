// the fragment stage of a custom material that has none: the vertex color
@fragment
fn fragment(@location(5) color: vec4<f32>) -> @location(0) vec4<f32> {
    return color;
}
