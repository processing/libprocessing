# P_4_2_3_03
#
# Generative Gestaltung – Creative Coding im Web
# ISBN: 978-3-87439-902-9, First Edition, Hermann Schmidt, Mainz, 2018
# Benedikt Groß, Hartmut Bohnacker, Julia Laub, Claudius Lazzeroni
# with contributions by Joey Lee and Niels Poldervaart
# Copyright 2018
#
# http://www.generative-gestaltung.de
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at http://www.apache.org/licenses/LICENSE-2.0
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
#
# Ported from the p5.js original to processing_py.

# Create montage of video with two root words to build limericks,
#
# CONTRIBUTED BY
# [Niels Poldervaart](http://NielsPoldervaart.nl)
#
# VIDEO CREDITS
# European Space Agency. (2016, December 23). The amazing adventures of Rosetta and Philae. Retrieved from http://m.esa.int/spaceinvideos/Videos/2016/12/The_amazing_adventures_of_Rosetta_and_Philae
#
# The QuickSettings panel of the original is not ported; its parameters
# (video_src, subtitle_src, search_query, tile_mode) are the variables below, and
# its buttons are the functions generate_montage() and toggle_playback().
# The original is a web page: the video is an HTML element lying over the canvas and
# the dialogs are HTML spans. Here the video is drawn onto the canvas in draw(), the
# dialogs are drawn as text, and the setTimeout() fragment timer is checked in draw().
#
# KEYS
# s                   : save png
import re
from datetime import datetime

from processing_py import *


class SubTitleObject:
    def __init__(self, start_time, end_time, dialog):
        self.start_time_stamp = start_time
        self.end_time_stamp = end_time
        self.start_time = get_time_in_seconds(start_time)
        self.end_time = get_time_in_seconds(end_time)
        self.dialog = re.sub(r"\s\d+\s$|<(?:.)*?>", "", dialog).strip()
        self.duration = self.end_time - self.start_time
        self.dialog_words = tokenize(strip_punctuation(self.dialog.lower()))


# You have to download the video file first
# Please see https://github.com/generative-design/Code-Package-p5.js/tree/master/data
video_src = "data/video.mp4"
subtitle_src = "data/subs.vtt"

search_query = "day mission"  # text field
lexicon = RiLexicon()  # GAP: no pronunciation lexicon (RiLexicon of the RiTa library); not an engine feature

tile_mode = True  # checkbox


class Model:
    def __init__(self):
        self.video = load_movie(video_src)  # GAP: load_movie(path) -> Movie is missing; create_video(path) needs a build with the video feature
        file = open(subtitle_src, encoding="utf-8")
        lines = file.read().split("\n")
        file.close()
        self.subtitles = parse_subtitles(lines)

        self.search_results = []
        self.current_result = None

        # time in milliseconds at which the current fragment ends, None if no timer is running
        self.fragment_timer = None
        self.fragment_index = 0

        self.row = 0
        self.col = 0
        self.frame_width = 0
        self.frame_height = 0

        # position, size and visibility of the playing video (the video element of the original)
        self.video_x = 0
        self.video_y = 0
        self.video_width = 0
        self.video_height = 0
        self.video_visible = False


def parse_subtitles(lines):
    subtitles = []
    timecode_reg_ex = re.compile(r"((\d{2}:){2}\d{2}(,|\.)\d{3})\s-->\s((\d{2}:){2}\d{2}(,|\.)\d{3})")
    start_time = None
    end_time = None
    dialog = None
    for i in range(len(lines)):
        line = lines[i]
        if timecode_reg_ex.search(line) or i == len(lines):
            if dialog:
                subtitles.append(SubTitleObject(start_time, end_time, dialog))

            if i < len(lines):
                start_time = re.sub(r"\s.+$", "", line)
                end_time = re.sub(r"^.+\s", "", line)
                dialog = ""
        else:
            if start_time and end_time:
                dialog += line + " "
    print(len(subtitles), "subtitles")
    return subtitles


# the leading digits of a string as a number (JavaScript parseInt)
def parse_int(number_string):
    digits = ""
    for character in number_string:
        if character.isdigit():
            digits += character
        else:
            break
    return int(digits)


def get_time_in_seconds(time_string):
    hours = parse_int(re.sub(r":.+$", "", time_string, count=1))
    minutes = parse_int(re.sub(r"^\d.+?:|:\d.+$", "", time_string, count=1))
    seconds = parse_int(re.sub(r"^\d.+:|(\,|\.).+$", "", time_string, count=1))
    mil_seconds = parse_int(re.sub(r"^.+(\,|\.)", "", time_string, count=1))
    return (hours * 60 * 60) + (minutes * 60) + seconds + (mil_seconds / 1000)


def find_subtiles(m, search_pattern):
    # AABBA
    search_pattern = search_pattern.split()
    results = []
    rhyme_a = []
    rhyme_b = []
    for subtitle in m.subtitles:
        last_word = subtitle.dialog_words[len(subtitle.dialog_words) - 1]
        for index in range(len(search_pattern)):
            rhyme_word = search_pattern[index]
            if lexicon.is_rhyme(rhyme_word, last_word):  # GAP: RiLexicon.isRhyme(a, b) of the RiTa library
                if index % 2 == 0:
                    rhyme_a.append(subtitle)
                else:
                    rhyme_b.append(subtitle)
    rhymes_length = len(rhyme_a) + len(rhyme_b)
    for i in range(rhymes_length + 1):
        if len(rhyme_a) == 0 or len(rhyme_b) == 0:
            break
        if i % 5 - 2 == 0 or i % 5 - 3 == 0:
            results.append(rhyme_b.pop(0))
        else:
            results.append(rhyme_a.pop(0))
    results = results[0 : len(results) - len(results) % 5]
    return results


# RiTa.stripPunctuation: remove all punctuation characters
def strip_punctuation(text):
    return re.sub(r"[^\w\s]", "", text)


# RiTa.tokenize: split a text into words
def tokenize(text):
    return text.split()


def generate_montage(m):
    m.fragment_timer = None
    m.video.stop()  # GAP: Movie.stop()
    if tile_mode:
        m.video_width = width * 0.25
    else:
        m.video_width = width
    m.video_height = m.video_width * m.video.height / m.video.width  # GAP: Movie.width / Movie.height
    m.video_x = 0
    m.video_y = 0
    m.video_visible = True
    background(0.0)
    m.row = 0
    m.col = 0

    m.search_results = find_subtiles(m, search_query)
    print("Found " + str(len(m.search_results)) + " results for search query " + search_query)

    if len(m.search_results) > 0:
        # the page of the original scrolls; a window taller than the screen is clamped to the screen
        window_resize(width, int(len(m.search_results) * m.video_height))  # GAP: a window_resize() taller than the screen leaves the canvas blank (white) from then on
        background(0.0)
        query_result_montage(m, m.search_results, 0)


def query_result_montage(m, search_results, i):
    m.current_result = search_results[i]
    duration = m.current_result.duration

    m.video.play()  # GAP: Movie.play()
    m.video.jump(m.current_result.start_time)  # GAP: Movie.jump(seconds)

    print(m.current_result.start_time_stamp, m.current_result.dialog)
    m.fragment_index = i
    m.fragment_timer = millis() + duration * 1000


# runs when the fragment timer has run out
def fragment_finished(m):
    i = m.fragment_index
    m.fragment_timer = None

    m.video.pause()  # GAP: Movie.pause()

    if tile_mode:
        frame_pos = get_frame_pos(m)
        img = m.video.get()  # GAP: Movie.get() (the current frame as an Image)
        image(img, frame_pos.x, frame_pos.y, m.frame_width, m.frame_height)

        draw_dialog(m.current_result.dialog, frame_pos.x, frame_pos.y, m.frame_width, m.frame_height)

        text(m.current_result.end_time_stamp, frame_pos.x, frame_pos.y)

        m.col += 1
        frame_pos = get_frame_pos(m)
        m.video_x = frame_pos.x
        m.video_y = frame_pos.y

    if i < len(m.search_results) - 1:
        query_result_montage(m, m.search_results, i + 1)
    else:
        m.fragment_timer = None


# the subtitle span of the original: white, centered at the bottom of the frame, with a black shadow
def draw_dialog(dialog, x, y, w, h):
    push_style()
    no_stroke()
    text_align(CENTER, BOTTOM)
    fill(0.0)
    text(dialog, x + 1, y + 1, max_w=w, max_h=h)
    fill(1.0)
    text(dialog, x, y, max_w=w, max_h=h)
    pop_style()


def toggle_playback(m):
    m.fragment_timer = None
    if m.video.is_playing():  # GAP: Movie.is_playing()
        m.video.pause()  # GAP: Movie.pause()
    else:
        m.video.play()  # GAP: Movie.play()


def get_frame_pos(m):
    m.frame_width = m.video_width
    m.frame_height = m.video_height
    x = m.frame_width * m.col
    y = m.frame_height * m.row
    if x + m.frame_width > width:
        m.col = 0
        m.row += 1
        x = m.frame_width * m.col
        y = m.frame_height * m.row
    return Vec2(x, y)


def setup():
    size(1280, 1000)
    m = Model()

    fill(1.0)
    stroke(0.0)
    text_size(10)
    text_align(LEFT, TOP)

    generate_montage(m)
    return m


def draw(m):
    # show the playing video at its current position
    if m.video_visible:
        image(m.video, m.video_x, m.video_y, m.video_width, m.video_height)  # GAP: image() with a Movie source

    if m.fragment_timer != None and millis() >= m.fragment_timer:
        fragment_finished(m)



def key_released():
    if key == "s" or key == "S":
        save_frame(timestamp() + ".png")


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
