from processing_py import *

mat = None

def setup():
    global mat
    size(800, 600)
    mode_3d()

    shader = load_shader("shaders/custom_vertex.wesl")
    mat = create_material(shader, bulge=0.15)

def draw():
    camera_position(0.0, 0.0, 500.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(12, 12, 18)

    no_stroke()
    material(mat)

    fill(255, 80, 40)
    push_matrix()
    translate(-200, 0, 0)
    sphere(70)
    pop_matrix()

    fill(40, 200, 120)
    sphere(70)

    fill(60, 120, 255)
    push_matrix()
    translate(200, 0, 0)
    sphere(70)
    pop_matrix()

run()
