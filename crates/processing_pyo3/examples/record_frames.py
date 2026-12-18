from processing_py import *

poster = None
recorder = None


def setup():
    global poster, recorder
    size(640, 360)
    poster = create_graphics(1280, 720)
    recorder = create_recorder("record_frames.mp4", fps=30)


def draw():
    background(0.1)

    # every other draw() becomes one frame of the video
    if frame_count % 2 == 0:
        poster.begin_draw()
        poster.background(0.2, 0.1, 0.3)
        poster.no_stroke()
        poster.fill(1.0, 0.8, 0.2)
        poster.circle(frame_count * 8, 360, 120)
        poster.end_draw()
        recorder.add_frame(poster)

    image(poster, 0, 0, width, height)

    if frame_count == 150:
        frames = recorder.close()
        print("wrote", frames, "frames to record_frames.mp4")
        exit_sketch()


run()
