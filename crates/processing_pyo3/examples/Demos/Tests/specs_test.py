# Specs Test
#
# The Java sketch prints the OpenGL vendor, renderer, version, GLSL version
# and extensions. Here renderer_info() describes the GPU and the graphics API
# it is driven through.
from processing_py import *

size(100, 100)
mode_3d()
print("display:", display_width, "x", display_height, "density", display_density())
print("pixel density:", pixel_density(), "canvas:", pixel_width, "x", pixel_height)
print("monitors:", len(monitors()))
print("fonts:", len(list_fonts()))
info = renderer_info()
print("renderer:", info.name)
print("backend:", info.backend)
print("device type:", info.device_type)
print("driver:", info.driver, info.driver_info)

run()
