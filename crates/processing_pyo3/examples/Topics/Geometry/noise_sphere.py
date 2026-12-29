# Noise Sphere
# by David Pena.
#
# Uniform random distribution on the surface of a sphere.
from processing_py import *

cuantos = 4000


class Model:
    def __init__(self):
        self.radio = height / 3
        self.rx = 0
        self.ry = 0
        # All the hairs are segments of one LINES geometry, moved in place each frame
        self.pelos = create_geometry(topology=LINES)
        self.lista = []
        for i in range(cuantos):
            self.lista.append(Pelo(i, self.radio, self.pelos))


def setup():
    size(640, 360)
    mode_3d()
    noise_detail(3)
    return Model()


def draw(m):
    background(0.0)

    rxp = ((mouse_x - (width / 2)) * 0.005)
    ryp = ((mouse_y - (height / 2)) * 0.005)
    m.rx = (m.rx * 0.9) + (rxp * 0.1)
    m.ry = (m.ry * 0.9) + (ryp * 0.1)
    rotate_y(m.rx)
    rotate_x(m.ry)
    fill(0.0)
    no_stroke()
    sphere(m.radio)

    for i in range(cuantos):
        m.lista[i].dibujar(m.radio, m.pelos)
    # Lines take the stroke color, multiplied by the vertex colors
    stroke(1.0)
    draw_geometry(m.pelos)


class Pelo:
    def __init__(self, index, radio, pelos):
        self.z = random(-radio, radio)
        self.phi = random(TWO_PI)
        self.largo = random(1.15, 1.2)
        self.theta = asin(self.z / radio)
        self.index = index
        # the two ends of the line: black at the sphere, translucent gray at the tip
        pelos.color(0.0, 0.0, 0.0, 1.0)
        pelos.vertex(0, 0, 0)
        pelos.color(0.78, 0.78, 0.78, 0.59)
        pelos.vertex(0, 0, 0)

    def dibujar(self, radio, pelos):
        off = (noise(millis() * 0.0005, sin(self.phi)) - 0.5) * 0.3
        offb = (noise(millis() * 0.0007, sin(self.z) * 0.01) - 0.5) * 0.3

        thetaff = self.theta + off
        phff = self.phi + offb
        x = radio * cos(self.theta) * cos(self.phi)
        y = radio * cos(self.theta) * sin(self.phi)
        z = radio * sin(self.theta)

        xo = radio * cos(thetaff) * cos(phff)
        yo = radio * cos(thetaff) * sin(phff)
        zo = radio * sin(thetaff)

        xb = xo * self.largo
        yb = yo * self.largo
        zb = zo * self.largo

        pelos.set_vertex(self.index * 2, x, y, z)
        pelos.set_vertex(self.index * 2 + 1, xb, yb, zb)


run()
