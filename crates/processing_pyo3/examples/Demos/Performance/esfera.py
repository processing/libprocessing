# Esfera
# by David Pena.
#
# Distribucion aleatoria uniforme sobre la superficie de una esfera.
# The hairs are kept in one LINES geometry whose vertices are moved every frame.
from processing_py import *

cuantos = 16000


class Model:
    def __init__(self):
        self.radio = height / 3.5
        self.lista = []
        self.rx = 0
        self.ry = 0
        self.pelos = create_geometry(topology=LINES)


def setup():
    size(1024, 768)
    mode_3d()

    m = Model()

    # Two vertices per hair: black at the root, translucent gray at the tip
    for i in range(cuantos):
        m.lista.append(Pelo(i, m.radio))
        m.pelos.color(0.0, 0.0, 0.0, 1.0)
        m.pelos.vertex(0, 0, 0)
        m.pelos.color(0.78, 0.78, 0.78, 0.59)
        m.pelos.vertex(0, 0, 0)
        m.pelos.index(2 * i)
        m.pelos.index(2 * i + 1)
    noise_detail(3)
    return m


def draw(m):
    background(0.0)

    rxp = (mouse_x - (width / 2)) * 0.005
    ryp = (mouse_y - (height / 2)) * 0.005
    m.rx = m.rx * 0.9 + rxp * 0.1
    m.ry = m.ry * 0.9 + ryp * 0.1

    rotate_y(m.rx)
    rotate_x(m.ry)
    fill(0.0)
    no_stroke()
    sphere(m.radio)

    for i in range(len(m.lista)):
        m.lista[i].dibujar(m.radio, m.pelos)

    # Lines take the stroke color, multiplied by the vertex colors
    stroke(1.0)
    stroke_weight(1)
    draw_geometry(m.pelos)


class Pelo:
    def __init__(self, index, radio):
        self.index = index
        self.z = random(-radio, radio)
        self.phi = random(TWO_PI)
        self.largo = random(1.15, 1.2)
        self.theta = asin(self.z / radio)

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

        # Move this hair's two vertices in the shared geometry
        pelos.set_vertex(2 * self.index, x, y, z)
        pelos.set_vertex(2 * self.index + 1, xb, yb, zb)


run()
