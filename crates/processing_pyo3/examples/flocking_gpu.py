# GPU flocking: the boids from flocking.py, built from generic particle ops
# over each boid's neighbors. Nothing is read back to the CPU.
from processing_py import *
from math import cos, sin
from random import uniform

BOID_COUNT = 100000
BOUND = 30.0  # half-extent of the wrapping box
NEIGHBOR_DIST = 5.0
SEPARATION_DIST = 2.5
MAX_SPEED = 10.0  # units per second
MAX_FORCE = 6.0  # units per second²
DT = 1.0 / 60.0

# Separation steers away from the summed offsets, so its speed is negative.
RULES = [
    ("separation", -MAX_SPEED, 1.5, "close"),
    ("alignment", MAX_SPEED, 1.0, "near"),
    ("cohesion", MAX_SPEED, 1.0, "near"),
]


# Two triangles folded slightly along the nose-tail spine, like a paper
# boid pointing down +Z. The fold keeps the boid visible edge-on and gives
# each wing its own normal, so the flock glints as it banks.
def boid_geometry(half_width, length, droop):
    g = create_geometry()
    n = (half_width * half_width + droop * droop) ** 0.5
    nose = (0.0, 0.0, length * 0.5)
    tail = (0.0, 0.0, -length * 0.5)
    g.normal(-droop / n, -half_width / n, 0.0)
    g.vertex(*nose)
    g.vertex(-half_width, droop, -length * 0.5)
    g.vertex(*tail)
    g.normal(droop / n, -half_width / n, 0.0)
    g.vertex(*nose)
    g.vertex(*tail)
    g.vertex(half_width, droop, -length * 0.5)
    for i in range(6):
        g.index(i)
    return g


class Model:
    def __init__(self):
        self.sun = create_directional_light((0.95, 0.9, 0.85), 0.25)

        self.p = create_particles(BOID_COUNT)

        positions = []
        velocities = []
        rotations = []
        colors = []
        for _ in range(BOID_COUNT):
            positions.append([uniform(-BOUND, BOUND) for _ in range(3)])
            velocities.append([uniform(-1.0, 1.0) * MAX_SPEED * 0.4 for _ in range(3)])
            rotations.append([0.0, 0.0, 0.0, 1.0])
            c = hsva(uniform(190.0, 280.0), 0.7, 1.0)
            colors.append([c.r, c.g, c.b, 1.0])

        self.p.buffer(POSITION).write(positions)
        self.p.buffer(ROTATION).write(rotations)
        self.p.buffer(VELOCITY).write(velocities)
        color_buf = self.p.buffer(COLOR)
        color_buf.write(colors)

        self.boid = boid_geometry(0.4, 1.3, 0.15)
        self.mat = create_material(albedo=color_buf)

        cells = int((2.0 * BOUND) / NEIGHBOR_DIST) + 1
        self.grid = self.p.create_grid(
            min=[-BOUND, -BOUND, -BOUND],
            cell_size=NEIGHBOR_DIST,
            dims=[cells, cells, cells],
        )

        self.title_last_time = 0.0
        self.title_last_frame = 0


def setup():
    size(900, 700)
    window_title(f"GPU Flocking — {BOID_COUNT:,} boids")
    mode_3d()

    return Model()


# Reynolds steering. `mask` zeroes it for boids with no neighbors in range,
# which would otherwise brake.
def steer(p, desired, speed, mask):
    p.apply(MAP, desired, op=NORMALIZE, length=speed)
    p.apply(COMBINE, desired, VELOCITY, op=SUB)
    p.apply(MAP, desired, op=LIMIT, max_length=MAX_FORCE * DT)
    p.apply(COMBINE, desired, mask, op=MUL)


def flock(m):
    m.p.apply(FIND_NEIGHBORS, grid=m.grid, radius=NEIGHBOR_DIST)
    # what each rule steers toward, summed over the neighbors
    m.p.apply(NEIGHBOR, POSITION, out="separation", op=SUM,
              relative=True, radius=SEPARATION_DIST, falloff=INVERSE_SQUARE)
    m.p.apply(NEIGHBOR, VELOCITY, out="alignment", op=SUM)
    m.p.apply(NEIGHBOR, POSITION, out="cohesion", op=SUM, relative=True)
    # which boids have any neighbors for each rule
    m.p.apply(NEIGHBOR, out="close", op=COUNT, radius=SEPARATION_DIST)
    m.p.apply(NEIGHBOR, out="near", op=COUNT)
    m.p.apply(MAP, "close", op=GREATER, threshold=0)
    m.p.apply(MAP, "near", op=GREATER, threshold=0)

    for i, (rule, speed, weight, mask) in enumerate(RULES):
        steer(m.p, rule, speed, mask)
        if i == 0:
            m.p.apply(MAP, rule, out="force", op=AFFINE, scale=weight)
        else:
            m.p.apply(COMBINE, "force", rule, op="add", b_scale=weight)
    m.p.apply(COMBINE, VELOCITY, "force", op="add")
    m.p.apply(MAP, VELOCITY, op=LIMIT, min_length=MAX_SPEED * 0.25, max_length=MAX_SPEED)


def draw(m):
    title_elapsed = elapsed_time - m.title_last_time
    if title_elapsed >= 0.5:
        fps = (frame_count - m.title_last_frame) / title_elapsed
        window_title(f"GPU Flocking — {BOID_COUNT:,} boids — {fps:.0f} FPS")
        m.title_last_time = elapsed_time
        m.title_last_frame = frame_count

    t = elapsed_time * 0.1
    r = BOUND * 2.6
    camera_position(cos(t) * r, -BOUND * 0.8, sin(t) * r)
    camera_look_at(0.0, 0.0, 0.0)
    background(10, 12, 18)
    ambient_light(1.0, 0.04)
    light(m.sun)

    flock(m)

    material(m.mat)
    particles(m.p, m.boid)

    m.p.apply(INTEGRATE, dt=DT)
    m.p.apply(BOUNDS_BOX, aabb_min=[-BOUND] * 3, aabb_max=[BOUND] * 3, mode=2)
    m.p.apply(ORIENT, forward=[0.0, 0.0, 1.0], up=[0.0, -1.0, 0.0])


run()
