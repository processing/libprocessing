import { processing::VertexOutput };
import { processing::mesh::{Vertex, vertex_input, vertex_output} };

@group(3) @binding(0) var<uniform> bulge: f32;

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var vertex = vertex_input(vertex_in);
    // `sphere()` draws a unit sphere scaled by its transform
    vertex.position += vertex.normal * bulge * sin(vertex.position.y * 12.0);
    return vertex_output(vertex);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let light_dir = normalize(vec3(0.4, -0.6, 0.7));
    let diffuse = max(dot(normalize(mesh.world_normal), light_dir), 0.2);
    // the fill arrives as the vertex color
    return vec4(mesh.color.rgb * diffuse, mesh.color.a);
}
