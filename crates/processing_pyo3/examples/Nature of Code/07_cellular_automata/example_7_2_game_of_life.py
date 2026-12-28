# Example 7.2: Game of Life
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
            board[i][j] = int(random(2))


def draw():
    global board
    # The next board
    next = create_2d_array(columns, rows)

    # Looping but skipping the edge cells
    for i in range(1, columns - 1):
        for j in range(1, rows - 1):
            # Add up all the neighbor states to
            # calculate the number of live neighbors.
            neighbor_sum = 0
            for k in range(-1, 2):
                for l in range(-1, 2):
                    neighbor_sum += board[i + k][j + l]
            # Correct by subtracting the cell state itself.
            neighbor_sum -= board[i][j]

            # The rules of life!
            if board[i][j] == 1 and neighbor_sum < 2:
                next[i][j] = 0
            elif board[i][j] == 1 and neighbor_sum > 3:
                next[i][j] = 0
            elif board[i][j] == 0 and neighbor_sum == 3:
                next[i][j] = 1
            else:
                next[i][j] = board[i][j]

    for i in range(columns):
        for j in range(rows):
            # evaluates to 1.0 when state is 0 and 0.0 when state is 1
            fill(1.0 - board[i][j] * 1.0)
            stroke(0.0)
            square(i * w, j * w, w)

    board = next


def create_2d_array(columns, rows):
    arr = [None] * columns
    for i in range(columns):
        arr[i] = [None] * rows
        for j in range(rows):
            arr[i][j] = 0
    return arr


run()
