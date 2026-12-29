from processing_py import *

CAPACITY = 30_000
BURST = 250

p = None
particle = None
mat = None
duck = None


def setup():
    global p, particle, mat, duck

    size(900, 700)
    mode_3d()

    camera_position(0.0, -100.0, 400.0)
    camera_look_at(0.0, -80.0, 0.0)
    orbit_camera()

    gltf = load_gltf("gltf/Duck.glb")
    duck = gltf.geometry("LOD3spShape")

    particle = Geometry.sphere(0.15, 4, 3)

    p = create_particles(CAPACITY)
    mat = create_material(unlit=True, albedo=[1.0, 1.0, 1.0, 1.0])


def draw():
    background(8, 8, 13)
    material(mat)
    particles(p, particle)

    seed = (int(elapsed_time * 1000.0) ^ 0xC0FFEE) & 0xFFFFFFFF
    p.emit(BURST, SCATTER_VOLUME, geometry=duck, seed=seed)
    p.apply(MAP, SCALE, op=AFFINE, scale=0.985, offset=0.0)


run()
