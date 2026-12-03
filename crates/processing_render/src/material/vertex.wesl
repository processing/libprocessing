// the vertex stage of the built-in material, and of a custom material that has none
import processing::mesh::{Vertex, VertexOutput, vertex_input, vertex_output};

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    return vertex_output(vertex_input(vertex));
}
