# Flocking inside a duck: GPU boids seeded from
# the vertices of the Duck glTF mesh. Each boid remembers its spawn vertex
# in a `home` attribute; a homing force that is negligible near home but
# grows quadratically with distance lets the boids swirl and flock locally
# while the swarm as a whole never loses the duck's shape.
from processing_py import *
from math import cos, sin
from random import uniform

DT = 1.0 / 60.0

# Pass 1: Reynolds' three rules plus the tether. Every boid reads the whole
# flock's state and writes only its steering force, so no boid ever sees a
# half-updated neighbor.

# Pass 2: integrate the steering force and point each instanced boid along
# its velocity. No wrapping — the tether is the only containment needed.


# Two triangles folded slightly along the nose-tail spine, like a paper
# boid pointing down +Z. The fold keeps the boid visible edge-on and gives
# each wing its own normal, so the flock glints as it banks.
def boid_geometry(half_width, length, droop):
    g = create_geometry()
    n = (half_width * half_width + droop * droop) ** 0.5
    nose = (0.0, 0.0, length * 0.5)
    tail = (0.0, 0.0, -length * 0.5)
    g.normal(-droop / n, half_width / n, 0.0)
    g.vertex(*nose)
    g.vertex(-half_width, -droop, -length * 0.5)
    g.vertex(*tail)
    g.normal(droop / n, half_width / n, 0.0)
    g.vertex(*nose)
    g.vertex(*tail)
    g.vertex(half_width, -droop, -length * 0.5)
    for i in range(6):
        g.index(i)
    return g


class Model:
    def __init__(self):
        self.sun = create_directional_light((0.95, 0.9, 0.85), 0.25)

        gltf = load_gltf("gltf/Duck.glb")
        duck = gltf.geometry("LOD3spShape")

        self.p = create_particles(
            duck,
            attributes=[
                Attribute("home", AttributeFormat.Float3),
                Attribute("steer", AttributeFormat.Float3),
            ],
        )

        # The duck's vertices become the boids' homes. Every tuning constant is
        # derived from the mesh's bounding box, so the sketch doesn't care what
        # units the model was authored in.
        homes = self.p.buffer(POSITION).read()
        self.boid_count = len(homes)
        window_title(f"GPU Flocking Duck — {self.boid_count:,} boids")
        lo = [min(v[i] for v in homes) for i in range(3)]
        hi = [max(v[i] for v in homes) for i in range(3)]
        self.center = [(lo[i] + hi[i]) * 0.5 for i in range(3)]
        self.extent = sum((hi[i] - lo[i]) ** 2 for i in range(3)) ** 0.5
        self.max_speed = 0.15 * self.extent

        self.p.buffer("home").write(homes)

        velocities = []
        rotations = []
        colors = []
        for _ in homes:
            velocities.append([uniform(-1.0, 1.0) * self.max_speed * 0.4 for _ in range(3)])
            rotations.append([0.0, 0.0, 0.0, 1.0])
            c = hsva(uniform(38.0, 58.0), 0.85, 1.0)
            colors.append([c.r, c.g, c.b, 1.0])

        self.p.buffer(VELOCITY).write(velocities)
        self.p.buffer(ROTATION).write(rotations)
        color_buf = self.p.buffer(COLOR)
        color_buf.write(colors)

        s = 0.008 * self.extent
        self.boid = boid_geometry(1.2 * s, 3.5 * s, 0.4 * s)
        self.mat = create_material(albedo=color_buf)

        self.flock_pass = create_compute(load_shader("shaders/flocking_duck_flock.wesl"))
        self.integrate_pass = create_compute(load_shader("shaders/flocking_duck_integrate.wesl"))

        self.title_last_time = 0.0
        self.title_last_frame = 0


def setup():
    size(900, 700)
    mode_3d()

    return Model()


def draw(m):
    title_elapsed = elapsed_time - m.title_last_time
    if title_elapsed >= 0.5:
        fps = (frame_count - m.title_last_frame) / title_elapsed
        window_title(f"GPU Flocking Duck — {m.boid_count:,} boids — {fps:.0f} FPS")
        m.title_last_time = elapsed_time
        m.title_last_frame = frame_count

    t = elapsed_time * 0.2
    r = m.extent * 1.1
    camera_position(m.center[0] + cos(t) * r, m.center[1] - m.extent * 0.35, m.center[2] + sin(t) * r)
    camera_look_at(m.center[0], m.center[1], m.center[2])
    background(10, 12, 18)
    ambient_light(1.0, 0.04)
    light(m.sun)

    material(m.mat)
    particles(m.p, m.boid)

    m.flock_pass.set(
        neighbor_dist=0.06 * m.extent,
        separation_dist=0.03 * m.extent,
        max_speed=m.max_speed,
        max_force=2.0 * m.max_speed,
        home_radius=0.04 * m.extent,
    )
    m.p.apply(m.flock_pass)

    m.integrate_pass.set(dt=DT, max_speed=m.max_speed)
    m.p.apply(m.integrate_pass)


run()
