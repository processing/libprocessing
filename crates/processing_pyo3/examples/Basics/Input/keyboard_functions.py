# Keyboard Functions
# by Martin Gomez
#
# Click on the window to give it focus and press the letter keys to type colors.
# The keyboard function key_pressed() is called whenever
# a key is pressed. key_released() is another keyboard
# function that is called when a key is released.
#
# Original 'Color Typewriter' concept by John Maeda.
from processing_py import *

max_height = 40
min_height = 20
letter_width = 20  # Width of the letter

num_chars = 26  # There are 26 characters in the alphabet
colors = []


class Model:
    def __init__(self):
        self.letter_height = max_height  # Height of the letters
        self.x = -letter_width  # X position of the letters
        self.y = 0  # Y position of the letters
        self.newletter = False


def setup():
    size(640, 360)
    no_stroke()
    background(0.5)
    # Set a hue value for each key
    for i in range(num_chars):
        colors.append(hsva(i / num_chars * 360, 1.0, 1.0))
    return Model()


def draw(m):
    if m.newletter:
        # Draw the "letter"
        if m.letter_height == max_height:
            y_pos = m.y
            rect(m.x, y_pos, letter_width, m.letter_height)
        else:
            y_pos = m.y + min_height
            rect(m.x, y_pos, letter_width, m.letter_height)
            fill(0.5)
            rect(m.x, y_pos - min_height, letter_width, m.letter_height)
        m.newletter = False


def key_pressed(m):
    # If the key is between 'A' and 'Z' or 'a' and 'z'
    if key is not None and ("A" <= key <= "Z" or "a" <= key <= "z"):
        if key <= "Z":
            key_index = ord(key) - ord("A")
            m.letter_height = max_height
            fill(colors[key_index])
        else:
            key_index = ord(key) - ord("a")
            m.letter_height = min_height
            fill(colors[key_index])
    else:
        fill(0.0)
        m.letter_height = 10

    m.newletter = True

    # Update the "letter" position
    m.x = m.x + letter_width

    # Wrap horizontally
    if m.x > width - letter_width:
        m.x = 0
        m.y += max_height

    # Wrap vertically
    if m.y > height - m.letter_height:
        m.y = 0  # reset y to 0


run()
