"""A material changed between draws in a frame: every row is red, green, blue."""
from processing_py import *

pbr = None
added = None
custom = None


def setup():
    global pbr, added, custom
    size(400, 300)
    pbr = Material.pbr()
    pbr.unlit()
    added = Material.pbr()
    added.unlit()
    custom = create_material(create_shader("""
import processing::VertexOutput;

@group(3) @binding(0) var<uniform> color: vec4<f32>;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    return color;
}
"""), color=[1.0, 1.0, 1.0, 1.0])


def draw():
    background(0)
    no_stroke()

    material(pbr)
    pbr.set(base_color=[1.0, 0.0, 0.0, 1.0], roughness=0.5)
    rect(40, 20, 80, 70)
    pbr.set(base_color=[0.0, 1.0, 0.0, 1.0], roughness=0.2)
    rect(160, 20, 80, 70)
    pbr.set(base_color=[0.0, 0.0, 1.0, 1.0])
    rect(280, 20, 80, 70)

    blend_mode(ADD)
    material(added)
    added.set(base_color=[1.0, 0.0, 0.0, 1.0])
    rect(40, 115, 80, 70)
    added.set(base_color=[0.0, 1.0, 0.0, 1.0])
    rect(160, 115, 80, 70)
    added.set(base_color=[0.0, 0.0, 1.0, 1.0])
    rect(280, 115, 80, 70)
    blend_mode(BLEND)

    material(custom)
    custom.set(color=[1.0, 0.0, 0.0, 1.0])
    rect(40, 210, 80, 70)
    custom.set(color=[0.0, 1.0, 0.0, 1.0])
    rect(160, 210, 80, 70)
    custom.set(color=[0.0, 0.0, 1.0, 1.0])
    rect(280, 210, 80, 70)


run()
