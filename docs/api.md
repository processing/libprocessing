# API

## API Objects

All objects are referenced via an entity identifier returned to the caller as an opaque
`u64` value via a `create` function. When an object is no longer needed, it must be
explicitly destroyed via a `destroy` function.

### Surface

A surface represents a drawing area. It is primarily used as a target for rendering and typically
is associated with a window or an off-screen buffer. The equivalent of a surface in Bevy is 
a `RenderTarget`, which can be a window or a texture.

Note, a "surface" is also a technical term in graphics APIs like Vulkan and WebGPU, where it refers to
the platform-specific representation of a drawing area that the swapchain presents images to. However,
in this API, we use "surface" in a more general sense to refer to any drawing area, not just those tied 
to swapchains.

Processing users are not typically expected to interact directly with surfaces. Rather, a graphics object
is created and associated with a surface internally, which will implicitly be a new window unless the user
specifically requests a headless drawing context, in which case an off-screen surface is created.

### Graphics

Graphics objects encapsulate the rendering context and state and provide the core methods for drawing shapes,
images, and text. They manage the current drawing state, including colors, stroke weights, transformations,
and other properties that affect rendering. In Bevy, this is equivalent to a `Camera` entity.

In the Java Processing API, graphics objects are a subclass of `PImage`. In this API, graphics objects are distinct from 
images rather than bearing an explicit is-a relationship. Importantly, the "image" for a Bevy `Camera` is the internal
rendering texture that the camera draws to (`ViewTarget`), which is not typically directly exposed to users.

For consistency, all image functions should accept a graphics object, although its internal image representation is 
not guaranteed to be the same as a user-created image.

A color is given as a `Color`, a hex string, a vector, one to four numbers, or a tuple or list of those numbers. Until
`color_mode()` sets a range, a whole number is on the 8-bit scale (0 to 255, or degrees and percent for hue, saturation
and brightness) and a fractional number is the stored value, 0 to 1, so `fill(255, 0, 0)` and `fill(1.0, 0.0, 0.0)` are
the same red. Fractional values above 1 are kept as brighter than white.

`color_mode(RGB, 255)` sets a range, and every number is then on it, whole or fractional, as in Processing:
`fill(255.0, 0.0, 0.0)` is red and `fill(1.0, 0.0, 0.0)` is nearly black. Three ranges leave the alpha range as it was.
`color_mode(RGB)` with no range goes back to the first rule. `red()`, `hue()` and the other readers answer on the
same ranges. Languages without separate whole numbers, such as C and JavaScript, use the fractional rule.

`depth_test(False)` draws the shapes that follow over everything already drawn, whatever is in front of them, and
`depth_write(False)` lets shapes drawn later cover them; Processing's `hint()` names for both work too. Neither is
saved by `push()`. Changing either one renders what was drawn so far, so shapes are drawn in the order of the calls
around a change. A material has the same two settings, which win over these; a material that sets one is drawn after
the shapes that write depth.

Translucent shapes blend correctly only when drawn back to front. Separate draws are ordered that way already;
`depth_sort()` (Processing's `hint(ENABLE_DEPTH_SORT)`) also orders the triangles of shapes that were batched into one
draw, which costs a sort every frame.

`frustum(left, right, bottom, top, near, far)` is a perspective view through that window at distance `near`; the
window does not have to be centered, which is how a large image is rendered in tiles. As in Processing, the `bottom` and `top` of
`ortho()` and `frustum()` are heights above the view axis, so the top of the screen shows y = `-top`.

### Light

`directional_light`, `point_light` and `spot_light` add a light to the frame. `create_directional_light`,
`create_point_light` and `create_spot_light` return a `Light` that `light(l)` adds to the frame. Both use the current
matrix. A `Light` belongs to the graphics that created it.

A light's strength is a plain number: at 1, a white matte surface facing a directional light renders white. The color
is separate, and strengths add up in linear light. `ambient_light` lights every surface evenly, and `lights()` is an
ambient light plus a directional light along the -z axis. There is no light until a sketch adds one.

Point and spot lights are equally strong at every distance unless `reach` is given, which is the distance at which the
light has its stated strength; `falloff` is the exponent it dims by with distance (2 is physical) and `range`
cuts it off. A spot light's `angle` runs from its axis to the edge of the cone, and `softness` fades that much of it.

Shapes drawn after a light in the frame are lit; `no_lights()` turns that off for the shapes that follow. A shape with
a material property set (such as `roughness`) is lit wherever it is drawn, also by lights that come later in the frame,
unless a flush (such as `filter`) came between them.

### Image

Images are 2D or 3D arrays of pixels that can be drawn onto surfaces. They can be created from files, generated procedurally,
or created as empty canvases for off-screen rendering. In Bevy, images are represented as `Image` assets. Images exist
simultaneously as GPU resources and CPU-side data structures and have a lifecycle that requires the use to load pixels
from the GPU to the CPU before accessing pixel data directly and to flush pixel data from the CPU to the GPU after
modifying pixel data directly.

An image can be the target of the same filters and composites as a graphics: `filter`, `mask`, `blend` and `copy`
rewrite its own pixels. `request_image` returns an image at once and loads its file in the background; until then its
size is 0, and a failed load leaves it at -1 in Python.

A file path is read from the sketch's folder, and may also point outside it (`../shared/photo.jpg`, an absolute path).
A path that starts with `http://` or `https://` is fetched from the web. The format is taken from the file extension;
when the path has none, as many URLs do not, it is taken from the file's first bytes, or from an `extension` argument.

#### Formats

An image or an offscreen graphics is stored in a texture format, chosen with `format=` on `create_image`,
`load_image`, `request_image` and `create_graphics`. The default is `RGBA8_SRGB`.

| Format | Stores |
| --- | --- |
| `RGBA8_SRGB` | 8 bits a channel, sRGB encoded: decoded when read and encoded when written |
| `RGBA8` | 8 bits a channel, as written |
| `RGBA16F`, `RGBA32F` | floats, as written, including values below 0 and above 1 |
| `R8`, `R16F`, `R32F` | one channel |
| `RG8`, `RG16F`, `RG32F` | two channels |

A channel a format lacks reads as 0, or 1 for alpha, so a one-channel image draws in red. Drawing into a
graphics with fewer channels keeps the ones it has.

`set` and `update_pixels` convert a `Color` to the format. Plain numbers are the values to store: a whole
number is 8-bit (`128` stores 128/255) and a fraction is stored as given. `get_values(x, y)` reads the stored
numbers back as `(r, g, b, a)`, where `get(x, y)` reads a `Color`. A color mode never applies to pixels.

`load_image(path, format=RGBA8)` keeps the file's bytes without decoding them, so filters work on the
encoded values, as Processing's do, and the image draws paler than the file.

### Font

[//]: # (TODO: Document Font API object)

### Geometry

Geometry (also known as `PShape` in the Java Processing API) represents complex shapes defined by vertices, edges, and 
faces. Geometry objects can encapsulate 2D shapes, 3D models, or custom vertex data. They can be created 
programmatically or loaded from external files. In Bevy, geometry is typically represented using `Mesh` assets and
require an associated `Material` to be rendered.

Like an image, geometry exists as both a GPU resource and a CPU-side data structure. Users must ensure that any changes
to the CPU-side geometry are synchronized with the GPU resource before rendering.

### Layout

A layout describes which vertex attributes are present in geometry and how they are arranged in a vertex buffer. 
In Bevy, this corresponds to a `MeshVertexBufferLayout`.

### Attribute

An attribute describe a single element of the layout of a vertex buffer. Every geometry must have a position attribute,
and may optionally have other standard attributes such as normal, tangent, color, and texture coordinates (UVs). Custom 
attributes can be defined for passing additional data to a material shader. In Bevy, these map to `MeshVertexAttribute`.

### Material

A material defines the appearance of geometry when rendered. In Bevy, materials are represented using `Material` assets 
that define how geometry interacts with light and other visual effects, typically a PBR `StandardMaterial`. Processing
has a simpler material model based on Blinn-Phong shading and in the Java Processing API, materials are typically defined
as vertex attributes within a `PShape`.

We define materials as their own API objects as this is key to enabling instanced rendering in retained mode graphics.
Bevy will batch draws of geometry that share the same material, allowing for efficient rendering of many instances of 
the same geometry with the same appearance.

This API also helps define the high level interface to work with shaders, which are used to implement custom materials.
While materials are typically defined in terms of their interaction with light in a 3D scene, the simplest "sketch"
implementation of a shader is simply a fragment shader that is applied to a full-screen quad. In this way, materials
can also be used to implement 2D image processing effects, etc.

A material's blend mode sets how it combines with what is behind it; a material without one follows the blend mode it
is drawn with. Its mask is separate: fragments with alpha below the cutoff are discarded, with or without blending. A
custom shader takes part by importing `processing::material` and calling `mask(alpha)`, or by reading `mask_cutoff`
itself. Material bindings from 100 up are the engine's; a shader declares its own below that.

### Shader

A shader is compiled WGSL or WESL source. What it can be used for follows from the entry points it has: a
`@vertex` or `@fragment` entry point makes it usable for a material, a `@fragment` entry point for a filter, and a
`@compute` entry point for a compute.

A shader holds no values. A material or a compute made from it holds them, so one shader can be used with more than
one set.

### Compute

`create_compute(shader)` makes a compute from a shader with a `@compute` entry point. Its values are set by name
with `c.set(name=value)`: numbers, vectors, matrices, colors, images and buffers.

`compute(c, x, y=1, z=1)` runs it `x` by `y` by `z` times. Keywords set values first, so `compute(c, n, dt=0.016)`
is `c.set(dt=0.016)` followed by `compute(c, n)`. The shader's `@workgroup_size` decides how the work is grouped; the
count is rounded up to whole workgroups, so a shader whose workgroup is larger than one checks its invocation id
against the size of what it writes. `c.dispatch(x, y, z)` counts workgroups instead. `Particles.apply(c)` runs a
compute once for each particle, and takes a shader in place of one.

### Buffer

A buffer is memory on the GPU that a compute shader or material reads and writes as a storage array. A buffer either
holds raw bytes or has an element type: one to four floats or integers.

A typed buffer stores its elements the way WGSL lays out an array of that type, so a shader declares it by its element
type: `array<f32>`, `array<vec2<f32>>`, `array<vec3<f32>>` or `array<vec4<f32>>`. A `vec3<f32>` takes 16 bytes in a WGSL
array. Reads and writes through the API use tightly packed elements, 12 bytes for a `vec3<f32>`, and the library adds
and removes the spacing. Binding a typed buffer to an array declared with a different element type is an error.

Particle attributes are typed buffers, created the first time a sketch uses them. The built-in names have constants, as
in `p.buffer(POSITION)`. `position`, `velocity`, `scale` and `normal` are `vec3<f32>`, `rotation` and
`color` are `vec4<f32>`, and `uv` is `vec2<f32>`.

A buffer of raw bytes is bound as it is, and the shader's declaration decides how its bytes are read. Vertex data
bound from a geometry is raw and tightly packed, so a shader declares a geometry's positions as `array<f32>` and reads
three floats per vertex.

### Particle kernels

`emit` makes new particles and `apply` changes the ones that exist. Both take a constant for a built-in kernel or a
compute for your own, and the kernel's parameters by name. A built-in kernel starts from its default parameters on each
call.

```python
p.emit(250, SCATTER_VOLUME, geometry=duck, seed=frame_count)
p.apply(NOISE, scale=0.25, strength=0.02)
p.apply(BOUNDS_BOX, geometry=duck)
```

`SCATTER_SURFACE` and `SCATTER_VOLUME` place particles on or inside a geometry. The library prepares the geometry the
first time and again after it changes.

### Sketch model

In Python, a sketch can keep its state in one object instead of globals. The value `setup()` returns is the sketch's
model, and `draw` and the event callbacks receive it.

```python
class Ball:
    x = 0.0
    speed = 3.0

def setup():
    size(400, 400)
    return Ball()

def draw(ball):
    ball.x = (ball.x + ball.speed) % width
    background(20)
    circle(ball.x, height / 2, 40)

def mouse_pressed(ball):
    ball.speed = -ball.speed
```

- A function can change the model in place, or return a new one that replaces it. Returning nothing keeps the current
  one.
- Event callbacks take the model first and then the event, as in `key_pressed(model, event)`. A file dialog's callback
  can take the model and the path, as in `file_selected(model, path)`.
- With hot reload, the model survives an edit. Editing `setup()` makes a new one.
- When `setup()` returns nothing, the sketch uses globals.

### Lazy functions

In Python, `@lazy` marks a function that runs only when something it uses has changed. Otherwise the call returns the last
result. Use it for base textures, geometry and other slow steps that change now and then.

```python
@lazy
def softened(source, radius):
    g = create_graphics(width, height)
    g.begin_draw()
    g.image(source, 0, 0)
    g.filter(BLUR, radius)
    g.end_draw()
    return g
```

- The function uses its arguments and the globals it reads, including through the sketch's own functions.
- An image, `Graphics`, buffer, geometry, material or particle system has changed once it has been written to.
- Changing the result afterwards doesn't run the function again.
- `random()` doesn't make the function run again. Reading the clock, a webcam or a video makes it run every time.
- If it uses something that can't be compared, it runs every time and warns once.
- It can't draw on the window. Draw into a `Graphics` and return it.

### DMX

Import `ArtNet` or `Sacn` from `processing_py.dmx`. Each output holds one universe.
Set channels 1–512 to values 0–255 with `lights[channel] = value` or `lights.write(start, values)`.
Call `lights.send()` each frame to transmit. `clear()` zeros the buffer and `stop()` closes the output.
