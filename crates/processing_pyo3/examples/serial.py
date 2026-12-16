"""Pass a device name on the command line to display newline-delimited readings."""
import sys
from processing_py import *

if len(sys.argv) < 2:
    print(Serial.list())
    raise SystemExit

latest = "Waiting for a reading"


def setup():
    global sensor
    size(480, 160)
    sensor = Serial(sys.argv[1], 9600)
    sensor.buffer_until(10)


def serial_event(port):
    global latest
    while (line := port.read_bytes_until(10)) is not None:
        latest = line.decode("utf-8", errors="replace").strip()


def draw():
    background(24)
    fill(255)
    text(sensor.error() or latest, 24, 80)


run()
