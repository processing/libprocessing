# Example 7.3: Object-Oriented Game of Life
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

from processing_py import *

w = 8
columns = 0
rows = 0
board = []


def setup():
    global columns, rows, board
    size(640, 360)
    columns = width // w
    rows = height // w
    board = create_2d_array(columns, rows)
    for i in range(1, columns - 1):
        for j in range(1, rows - 1):
            board[i][j] = Cell(int(random(2)), i * w, j * w, w)


def draw():
    # Looping but skipping the edge cells
    for x in range(1, columns - 1):
        for y in range(1, rows - 1):
            neighbor_sum = 0
            for i in range(-1, 2):
                for j in range(-1, 2):
                    # Use the previous state when counting neighbors
                    neighbor_sum += board[x + i][y + j].previous
            neighbor_sum -= board[x][y].previous

            # Set the cell's new state based on the neighbor count
            if board[x][y].state == 1 and neighbor_sum < 2:
                board[x][y].state = 0
            elif board[x][y].state == 1 and neighbor_sum > 3:
                board[x][y].state = 0
            elif board[x][y].state == 0 and neighbor_sum == 3:
                board[x][y].state = 1
            # else do nothing!

    for i in range(columns):
        for j in range(rows):
            # evaluates to 255 when state is 0 and 0 when state is 1
            board[i][j].show()

            # save the previous state before the next generation!
            board[i][j].previous = board[i][j].state


def create_2d_array(columns, rows):
    arr = [None] * columns
    for i in range(columns):
        arr[i] = [None] * rows
        for j in range(rows):
            arr[i][j] = Cell(0, i * w, j * w, w)
    return arr


class Cell:
    def __init__(self, state, x, y, w):
        # Cell State -> 1 = Alive, 0 = Not Alive
        self.state = state
        self.previous = self.state

        # position and size
        self.x = x
        self.y = y
        self.w = w

    def show(self):
        stroke(0.0)
        # If the cell is born, color it blue!
        if self.previous == 0 and self.state == 1:
            fill(0.0, 0.0, 1.0)
        elif self.state == 1:
            fill(0.0)
            # If the cell dies, color it red!
        elif self.previous == 1 and self.state == 0:
            fill(1.0, 0.0, 0.0)
        else:
            fill(1.0)
        square(self.x, self.y, self.w)


run()
