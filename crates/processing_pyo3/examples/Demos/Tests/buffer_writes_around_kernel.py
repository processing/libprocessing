"""A kernel moves one particle and CPU writes move its neighbours: three points on top, three below."""
from processing_py import *

p = None
position = None
drop = None


def setup():
    global p, position, drop
    size(300, 200)
    p = create_particles(3, attributes=[Attribute.position()])
    position = p.buffer("position")
    drop = create_compute(create_shader("""
@group(0) @binding(0) var<storage, read_write> position: array<vec3<f32>>;

@compute @workgroup_size(1)
fn main() {
    position[1].y = 150.0;
}
"""))


def draw():
    background(40)
    stroke(255)
    stroke_weight(16)
    position.write([[75.0, 50.0, 0.0], [150.0, 50.0, 0.0], [225.0, 50.0, 0.0]])
    particles(p)
    p.apply(drop)
    position[0] = [75.0, 150.0, 0.0]
    position[2] = [225.0, 150.0, 0.0]
    particles(p)


run()
