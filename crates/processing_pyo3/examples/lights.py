from processing_py import *

angle = 0.0
dir_light = None
point_light_a = None
point_light_b = None
spot_light_a = None

def setup():
    global dir_light, point_light_a, point_light_b, spot_light_a
    size(800, 600)
    mode_3d()

    # Directional Light
    dir_light = create_directional_light((0.5, 0.24, 1.0), 0.5)

    # Point Lights
    point_light_a = create_point_light((1.0, 0.5, 0.25), reach=60.0, range=200.0, radius=0.5)
    point_light_a.position(-25.0, -5.0, 51.0)
    point_light_a.look_at(0.0, 0.0, 0.0)

    point_light_b = create_point_light((0.0, 0.5, 0.75), reach=60.0, range=200.0, radius=0.25)
    point_light_b.position(0.0, -5.0, 50.5)
    point_light_b.look_at(0.0, 0.0, 0.0)

    # Spot Light
    spot_light_a = create_spot_light((0.25, 0.8, 0.19), reach=80.0, range=200.0, radius=0.84, angle=PI / 4, softness=1.0)
    spot_light_a.position(40.0, 0.0, 70.0)
    spot_light_a.look_at(0.0, 0.0, 0.0)

def draw():
    global angle
    camera_position(100.0, -100.0, 300.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(220)
    light(dir_light)
    light(point_light_a)
    light(point_light_b)
    light(spot_light_a)

    roughness(0.0)
    push_matrix()
    rotate(-angle)
    box(100.0, 100.0, 100.0)
    pop_matrix()

    angle += 0.02


# TODO: this should happen implicitly on module load somehow
run()

