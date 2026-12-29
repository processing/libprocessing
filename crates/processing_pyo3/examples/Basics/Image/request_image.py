# Request Image
# by Ira Greenberg
#
# Shows how to use the request_image() function with preloader animation.
# The request_image() function loads images on a separate thread so that
# the sketch does not freeze while they load. It's useful when you are
# loading large images. These images are small for a quick download, but
# try it with your own huge images to get the full effect.
from processing_py import *

img_count = 12


class Model:
    def __init__(self):
        self.img_w = width / img_count
        # Load images asynchronously
        self.imgs = []
        for i in range(img_count):
            self.imgs.append(request_image("data/PT_anim" + str(i).zfill(4) + ".png"))
        # Keeps track of loaded images (True or False)
        self.load_states = [False] * img_count
        # For loading animation
        self.loader_x = 0.0
        self.loader_y = 0.0
        self.theta = 0.0


def setup():
    size(640, 360)
    return Model()


def draw(m):
    background(0.0)

    # Start loading animation
    run_loader_ani(m)

    for i in range(len(m.imgs)):
        # Check if individual images are fully loaded
        if m.imgs[i].width != 0 and m.imgs[i].width != -1:
            # As images are loaded set True in the list
            m.load_states[i] = True
    # When all images are loaded draw them to the screen
    if check_load_states(m):
        draw_images(m.imgs)


def draw_images(imgs):
    y = (height - imgs[0].height) // 2
    for i in range(len(imgs)):
        image(imgs[i], width // len(imgs) * i, y, imgs[i].height, imgs[i].height)


# Loading animation
def run_loader_ani(m):
    # Only run when images are loading
    if not check_load_states(m):
        ellipse(m.loader_x, m.loader_y, 10, 10)
        m.loader_x += 2
        m.loader_y = height / 2 + sin(m.theta) * (height / 8)
        m.theta += PI / 22
        # Reposition ellipse if it goes off the screen
        if m.loader_x > width + 5:
            m.loader_x = -5


# Return True when all images are loaded - no False values left in the list
def check_load_states(m):
    for i in range(len(m.imgs)):
        if not m.load_states[i]:
            return False
    return True


run()
