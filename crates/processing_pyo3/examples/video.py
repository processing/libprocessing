from processing_py import *

movie = None


def setup():
    global movie
    size(640, 360)
    movie = create_video("video/file_example_MP4_640_3MG.mp4")
    movie.loop()


def draw():
    background(0)
    if movie.is_loaded():
        image(movie, 0, 0, width, height)


def key_pressed():
    if key_code == SPACE:
        movie.pause()
    elif key_code == RIGHT_ARROW:
        movie.seek(movie.position() + 1.0)
    elif key_code == LEFT_ARROW:
        movie.seek(max(0.0, movie.position() - 1.0))


def key_released():
    if key_code == SPACE:
        movie.play()


run()
