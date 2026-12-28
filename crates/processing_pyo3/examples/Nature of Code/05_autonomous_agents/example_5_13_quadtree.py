# Example 5.13: QuadTree
#
# Daniel Shiffman
# http://codingtra.in
# http://patreon.com/codingtrain
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# QuadTree
# 1: https://www.youtube.com/watch?v=OJxEcs0w_kE
# 2: https://www.youtube.com/watch?v=QQx_NmCIuCY

# For more:
# https://github.com/CodingTrain/QuadTree
from processing_py import *

qtree = None


def setup():
    global qtree
    size(640, 360)
    boundary = Rectangle(width / 2, height / 2, width, height)
    qtree = QuadTree(boundary, 8)
    for i in range(2000):
        mean = width / 2.0
        std_dev = width / 8.0
        x = random_gaussian() * std_dev + mean
        y = random_gaussian() * std_dev + mean
        p = Point(x, y)
        qtree.insert(p)


def draw():
    background(1.0)
    qtree.show()

    rect_mode(CENTER)
    range = Rectangle(mouse_x, mouse_y, 50, 50)

    # This check has been introduced due to a bug discussed in https://github.com/CodingTrain/website/pull/556
    if mouse_x < width and mouse_y < height:
        stroke_weight(2)
        stroke(1.0, 0.2, 0.2)
        fill(1.0, 0.2, 0.2, 0.2)
        rect(range.x, range.y, range.w * 2, range.h * 2)
        points = []
        points = qtree.query(range, points)
        print(points)
        for p in points:
            stroke_weight(3)
            stroke(0.2, 0.2, 0.2)
            point(p.x, p.y)


class Point:
    def __init__(self, x, y):
        self.x = x
        self.y = y


class Rectangle:
    def __init__(self, x, y, w, h):
        self.x = x
        self.y = y
        self.w = w
        self.h = h

    def contains(self, point):
        return (
            point.x >= self.x - self.w
            and point.x < self.x + self.w
            and point.y >= self.y - self.h
            and point.y < self.y + self.h
        )

    def intersects(self, range):
        return not (
            range.x - range.w > self.x + self.w
            or range.x + range.w < self.x - self.w
            or range.y - range.h > self.y + self.h
            or range.y + range.h < self.y - self.h
        )


class QuadTree:
    def __init__(self, boundary, n):
        self.boundary = boundary
        self.capacity = n
        self.points = []
        self.divided = False
        self.northeast = None
        self.northwest = None
        self.southeast = None
        self.southwest = None

    def subdivide(self):
        x = self.boundary.x
        y = self.boundary.y
        w = self.boundary.w
        h = self.boundary.h
        ne = Rectangle(x + w / 2, y - h / 2, w / 2, h / 2)
        self.northeast = QuadTree(ne, self.capacity)
        nw = Rectangle(x - w / 2, y - h / 2, w / 2, h / 2)
        self.northwest = QuadTree(nw, self.capacity)
        se = Rectangle(x + w / 2, y + h / 2, w / 2, h / 2)
        self.southeast = QuadTree(se, self.capacity)
        sw = Rectangle(x - w / 2, y + h / 2, w / 2, h / 2)
        self.southwest = QuadTree(sw, self.capacity)
        self.divided = True

    def insert(self, point):
        if not self.boundary.contains(point):
            return False

        if len(self.points) < self.capacity:
            self.points.append(point)
            return True
        else:
            if not self.divided:
                self.subdivide()
            if self.northeast.insert(point):
                return True
            elif self.northwest.insert(point):
                return True
            elif self.southeast.insert(point):
                return True
            elif self.southwest.insert(point):
                return True
        return False

    def query(self, range, found):
        if not self.boundary.intersects(range):
            return found
        else:
            for p in self.points:
                if range.contains(p):
                    found.append(p)
            if self.divided:
                self.northwest.query(range, found)
                self.northeast.query(range, found)
                self.southwest.query(range, found)
                self.southeast.query(range, found)
        return found

    def show(self):
        stroke(0.0)
        no_fill()
        stroke_weight(1)
        rect_mode(CENTER)
        rect(self.boundary.x, self.boundary.y, self.boundary.w * 2, self.boundary.h * 2)
        for p in self.points:
            stroke_weight(1)
            stroke(0.0)
            point(p.x, p.y)

        if self.divided:
            self.northeast.show()
            self.northwest.show()
            self.southeast.show()
            self.southwest.show()


run()
