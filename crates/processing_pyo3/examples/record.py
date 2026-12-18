from processing_py import *

SECONDS = 4


def setup():
    size(640, 360)
    frame_rate(60)
    # one video frame per draw(), however long each draw() takes
    begin_record("record.mp4")


def draw():
    background(0.1)
    no_stroke()
    for i in range(12):
        angle = frame_count * 0.03 + i * TWO_PI / 12
        fill(0.5 + 0.5 * cos(angle), 0.4, 0.5 + 0.5 * sin(angle))
        circle(width / 2 + cos(angle) * 120, height / 2 + sin(angle) * 120, 40)

    if frame_count == SECONDS * 60:
        frames = end_record()
        print("wrote", frames, "frames to record.mp4")
        exit_sketch()


run()
