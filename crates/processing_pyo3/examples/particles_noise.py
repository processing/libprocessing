from processing_py import *

p = None
particle = None
mat = None
sun = None
noise = None


def setup():
    global p, particle, mat, sun, noise

    size(900, 700)
    mode_3d()

    sun = create_directional_light((0.95, 0.9, 0.85), 0.06)

    source = Geometry.sphere(5.0, 32, 24)
    p = create_particles(
        source,
        attributes=[Attribute.position(), Attribute.uv(), Attribute.color()],
    )

    uv_buf = p.buffer("uv")
    color_buf = p.buffer("color")

    colors = []
    for uv in uv_buf.read():
        c = hsva(uv[0] * 360.0, 0.85, 1.0)
        colors.append([c.r, c.g, c.b, 1.0])
    color_buf.write(colors)

    particle = Geometry.sphere(0.18, 10, 8)
    mat = create_material(albedo=color_buf)
    noise = Particles.noise()


def draw():
    camera_position(0.0, -4.0, 18.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(15, 15, 20)
    ambient_light(1.0, 0.04)
    light(sun)

    material(mat)
    particles(p, particle)

    noise.set(scale=0.25, strength=0.02, time=elapsed_time * 0.5)
    p.apply(noise)


run()
