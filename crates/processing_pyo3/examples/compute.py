import struct

from processing_py import *

g = Graphics.new_offscreen(1, 1, "", None)
g.begin_draw()

shader = create_shader("""
@group(0) @binding(0)
var<storage, read_write> output: array<u32>;

@compute @workgroup_size(1)
fn main() {
    output[0] = 1u;
    output[1] = 2u;
    output[2] = 3u;
    output[3] = 4u;
}
""")

buf = create_buffer(size=16)
compute1 = create_compute(shader)
compute1.set(output=buf)
compute1.dispatch(1, 1, 1)

data = buf.read()
assert isinstance(data, bytes), f"expected bytes, got {type(data)}"
assert list(struct.unpack("<4I", data)) == [1, 2, 3, 4]
print("PASS")


buf2 = create_buffer(data=[10.0, 20.0, 30.0, 40.0])
assert len(buf2) == 4
assert buf2[0] == 10.0
assert buf2[-1] == 40.0
assert buf2[1:3] == [20.0, 30.0]

buf2[2] = 99.0
assert buf2[2] == 99.0

buf2[0:2] = [111.0, 222.0]
assert buf2[0] == 111.0
assert buf2[1] == 222.0
print("PASS")


double_shader = create_shader("""
@group(0) @binding(0)
var<storage, read_write> data: array<f32>;

@compute @workgroup_size(4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    data[id.x] = data[id.x] * 2.0;
}
""")

buf3 = create_buffer(data=[1.0, 2.0, 3.0, 4.0])
compute3 = create_compute(double_shader)
compute3.set(data=buf3)
compute3.dispatch(1, 1, 1)
assert buf3.read() == [2.0, 4.0, 6.0, 8.0]
print("PASS")


compute3.dispatch(1, 1, 1)
assert buf3.read() == [4.0, 8.0, 12.0, 16.0]
print("PASS")


wg_shader = create_shader("""
@group(0) @binding(0)
var<storage, read_write> output: array<u32>;

@compute @workgroup_size(4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    output[id.x] = id.x + 1u;
}
""")

buf5 = create_buffer(size=32)
compute5 = create_compute(wg_shader)
compute5.set(output=buf5)
compute5.dispatch(2, 1, 1)
assert list(struct.unpack("<8I", buf5.read())) == [1, 2, 3, 4, 5, 6, 7, 8]
print("PASS")


copy_shader = create_shader("""
@group(0) @binding(0) var<storage, read>       src: array<f32>;
@group(0) @binding(1) var<storage, read_write> dst: array<f32>;

@compute @workgroup_size(4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    dst[id.x] = src[id.x] * 10.0;
}
""")

src_buf = create_buffer(data=[1.0, 2.0, 3.0, 4.0])
dst_buf = create_buffer(size=16)
compute6 = create_compute(copy_shader)
compute6.set(src=src_buf, dst=dst_buf)
compute6.dispatch(1, 1, 1)
assert list(struct.unpack("<4f", dst_buf.read())) == [10.0, 20.0, 30.0, 40.0]
print("PASS")


compute(compute6, 4)
assert list(struct.unpack("<4f", dst_buf.read())) == [10.0, 20.0, 30.0, 40.0]
print("PASS")


scale_shader = create_shader("""
struct Params { scale: f32 }
@group(0) @binding(0) var<storage, read_write> data: array<f32>;
@group(0) @binding(1) var<uniform> params: Params;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x < arrayLength(&data) {
        data[id.x] = data[id.x] * params.scale;
    }
}
""")

values = create_buffer(float, 100)
values.write([1.0] * 100)
scale = create_compute(scale_shader)
scale.set(data=values, scale=3.0)
compute(scale, 100)
assert values.read() == [3.0] * 100
compute(scale, 100, scale=0.5)
assert values.read() == [1.5] * 100
print("PASS")

g.end_draw()
