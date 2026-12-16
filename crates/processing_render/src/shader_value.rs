use bevy::prelude::*;

#[derive(Debug, Clone)]
pub enum ShaderValue {
    Float(f32),
    Float2([f32; 2]),
    Float3([f32; 3]),
    Float4([f32; 4]),
    Int(i32),
    Int2([i32; 2]),
    Int3([i32; 3]),
    Int4([i32; 4]),
    UInt(u32),
    UInt2([u32; 2]),
    UInt3([u32; 3]),
    UInt4([u32; 4]),
    Mat4([f32; 16]),
    /// Linear RGBA.
    Color(Color),
    Texture(Entity),
    Buffer(Entity),
    MeshAttribute(Entity, Entity),
    MeshIndex(Entity),
    /// binds `{name}_offsets`, `{name}_sorted` and the `{name}` uniform
    Grid(Entity),
}

impl ShaderValue {
    /// The entities this value binds.
    pub fn entities(&self, mut f: impl FnMut(Entity)) {
        match *self {
            ShaderValue::Texture(entity)
            | ShaderValue::Buffer(entity)
            | ShaderValue::MeshIndex(entity)
            | ShaderValue::Grid(entity) => f(entity),
            ShaderValue::MeshAttribute(geometry, attribute) => {
                f(geometry);
                f(attribute);
            }
            _ => {}
        }
    }

    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        match self {
            ShaderValue::Float(v) => Some(v.to_le_bytes().to_vec()),
            ShaderValue::Float2(v) => Some(v.iter().flat_map(|f| f.to_le_bytes()).collect()),
            ShaderValue::Float3(v) => Some(v.iter().flat_map(|f| f.to_le_bytes()).collect()),
            ShaderValue::Float4(v) => Some(v.iter().flat_map(|f| f.to_le_bytes()).collect()),
            ShaderValue::Int(v) => Some(v.to_le_bytes().to_vec()),
            ShaderValue::Int2(v) => Some(v.iter().flat_map(|i| i.to_le_bytes()).collect()),
            ShaderValue::Int3(v) => Some(v.iter().flat_map(|i| i.to_le_bytes()).collect()),
            ShaderValue::Int4(v) => Some(v.iter().flat_map(|i| i.to_le_bytes()).collect()),
            ShaderValue::UInt(v) => Some(v.to_le_bytes().to_vec()),
            ShaderValue::UInt2(v) => Some(v.iter().flat_map(|u| u.to_le_bytes()).collect()),
            ShaderValue::UInt3(v) => Some(v.iter().flat_map(|u| u.to_le_bytes()).collect()),
            ShaderValue::UInt4(v) => Some(v.iter().flat_map(|u| u.to_le_bytes()).collect()),
            ShaderValue::Mat4(v) => Some(v.iter().flat_map(|f| f.to_le_bytes()).collect()),
            ShaderValue::Color(c) => Some(
                c.to_linear()
                    .to_f32_array()
                    .iter()
                    .flat_map(|f| f.to_le_bytes())
                    .collect(),
            ),
            ShaderValue::Texture(_)
            | ShaderValue::Buffer(_)
            | ShaderValue::MeshAttribute(..)
            | ShaderValue::MeshIndex(_)
            | ShaderValue::Grid(_) => None,
        }
    }

    pub fn byte_size(&self) -> Option<usize> {
        match self {
            ShaderValue::Float(_) | ShaderValue::Int(_) | ShaderValue::UInt(_) => Some(4),
            ShaderValue::Float2(_) | ShaderValue::Int2(_) | ShaderValue::UInt2(_) => Some(8),
            ShaderValue::Float3(_) | ShaderValue::Int3(_) | ShaderValue::UInt3(_) => Some(12),
            ShaderValue::Float4(_)
            | ShaderValue::Int4(_)
            | ShaderValue::UInt4(_)
            | ShaderValue::Color(_) => Some(16),
            ShaderValue::Mat4(_) => Some(64),
            ShaderValue::Texture(_)
            | ShaderValue::Buffer(_)
            | ShaderValue::MeshAttribute(..)
            | ShaderValue::MeshIndex(_)
            | ShaderValue::Grid(_) => None,
        }
    }

    pub fn read_from_bytes(&self, bytes: &[u8]) -> Option<ShaderValue> {
        fn f32s<const N: usize>(bytes: &[u8]) -> Option<[f32; N]> {
            let mut arr = [0f32; N];
            for i in 0..N {
                arr[i] = f32::from_le_bytes(bytes[i * 4..(i + 1) * 4].try_into().ok()?);
            }
            Some(arr)
        }
        fn i32s<const N: usize>(bytes: &[u8]) -> Option<[i32; N]> {
            let mut arr = [0i32; N];
            for i in 0..N {
                arr[i] = i32::from_le_bytes(bytes[i * 4..(i + 1) * 4].try_into().ok()?);
            }
            Some(arr)
        }
        fn u32s<const N: usize>(bytes: &[u8]) -> Option<[u32; N]> {
            let mut arr = [0u32; N];
            for i in 0..N {
                arr[i] = u32::from_le_bytes(bytes[i * 4..(i + 1) * 4].try_into().ok()?);
            }
            Some(arr)
        }
        match self {
            ShaderValue::Float(_) => Some(ShaderValue::Float(f32::from_le_bytes(
                bytes[..4].try_into().ok()?,
            ))),
            ShaderValue::Float2(_) => Some(ShaderValue::Float2(f32s::<2>(bytes)?)),
            ShaderValue::Float3(_) => Some(ShaderValue::Float3(f32s::<3>(bytes)?)),
            ShaderValue::Float4(_) => Some(ShaderValue::Float4(f32s::<4>(bytes)?)),
            ShaderValue::Int(_) => Some(ShaderValue::Int(i32::from_le_bytes(
                bytes[..4].try_into().ok()?,
            ))),
            ShaderValue::Int2(_) => Some(ShaderValue::Int2(i32s::<2>(bytes)?)),
            ShaderValue::Int3(_) => Some(ShaderValue::Int3(i32s::<3>(bytes)?)),
            ShaderValue::Int4(_) => Some(ShaderValue::Int4(i32s::<4>(bytes)?)),
            ShaderValue::UInt(_) => Some(ShaderValue::UInt(u32::from_le_bytes(
                bytes[..4].try_into().ok()?,
            ))),
            ShaderValue::UInt2(_) => Some(ShaderValue::UInt2(u32s::<2>(bytes)?)),
            ShaderValue::UInt3(_) => Some(ShaderValue::UInt3(u32s::<3>(bytes)?)),
            ShaderValue::UInt4(_) => Some(ShaderValue::UInt4(u32s::<4>(bytes)?)),
            ShaderValue::Mat4(_) => Some(ShaderValue::Mat4(f32s::<16>(bytes)?)),
            ShaderValue::Color(_) => {
                let [r, g, b, a] = f32s::<4>(bytes)?;
                Some(ShaderValue::Color(Color::linear_rgba(r, g, b, a)))
            }
            ShaderValue::Texture(_)
            | ShaderValue::Buffer(_)
            | ShaderValue::MeshAttribute(..)
            | ShaderValue::MeshIndex(_)
            | ShaderValue::Grid(_) => None,
        }
    }
}
