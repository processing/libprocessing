use std::io::{BufReader, Cursor};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use processing_core::error::{ProcessingError, Result};

use crate::geometry::vertex_normals;

fn error(e: impl std::fmt::Display) -> ProcessingError {
    ProcessingError::ModelLoadError(e.to_string())
}

/// A triangle mesh with the attributes every geometry has.
#[derive(Default)]
struct Triangles {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Triangles {
    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Reads an OBJ; `material_file` gives the bytes of a `.mtl` it names, if it can be found.
pub fn obj_mesh(data: &[u8], material_file: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Mesh> {
    let options = tobj::LoadOptions {
        triangulate: true,
        single_index: true,
        ..Default::default()
    };
    let (models, materials) =
        tobj::load_obj_buf(&mut BufReader::new(Cursor::new(data)), &options, |path| {
            let bytes =
                material_file(&path.to_string_lossy()).ok_or(tobj::LoadError::OpenFileFailed)?;
            tobj::load_mtl_buf(&mut BufReader::new(Cursor::new(bytes)))
        })
        .map_err(error)?;
    // a model without its material file is still a model
    let materials = materials.unwrap_or_default();

    let mut out = Triangles::default();
    for model in models {
        let mesh = model.mesh;
        let base = out.positions.len() as u32;
        let count = mesh.positions.len() / 3;
        let positions: Vec<[f32; 3]> = mesh.positions.as_chunks::<3>().0.to_vec();
        let triangles: Vec<[u32; 3]> = mesh.indices.as_chunks::<3>().0.to_vec();
        let normals = if mesh.normals.len() == mesh.positions.len() {
            mesh.normals.as_chunks::<3>().0.to_vec()
        } else {
            vertex_normals(&positions, &triangles)
        };
        // OBJ puts v = 0 at the bottom of the image
        let uvs = if mesh.texcoords.len() == count * 2 {
            mesh.texcoords
                .as_chunks::<2>()
                .0
                .iter()
                .map(|uv| [uv[0], 1.0 - uv[1]])
                .collect()
        } else {
            vec![[0.0, 0.0]; count]
        };
        let color = mesh
            .material_id
            .and_then(|id| materials.get(id))
            .map_or([1.0; 4], material_color);
        out.positions.extend(positions);
        out.normals.extend(normals);
        out.uvs.extend(uvs);
        out.colors.extend(std::iter::repeat_n(color, count));
        out.indices.extend(mesh.indices.iter().map(|i| base + i));
    }
    if out.positions.is_empty() {
        return Err(error("the file has no faces"));
    }
    Ok(out.mesh())
}

/// A material's diffuse color; white under a texture, which carries the color itself.
fn material_color(material: &tobj::Material) -> [f32; 4] {
    let alpha = material.dissolve.unwrap_or(1.0);
    match (&material.diffuse_texture, material.diffuse) {
        (None, Some([r, g, b])) => Color::srgba(r, g, b, alpha).to_linear().to_f32_array(),
        _ => [1.0, 1.0, 1.0, alpha],
    }
}

/// Reads a binary or ASCII STL as flat-shaded triangles.
pub fn stl_mesh(data: &[u8]) -> Result<Mesh> {
    let stl = stl_io::read_stl(&mut Cursor::new(data)).map_err(error)?;
    let mut out = Triangles::default();
    for face in &stl.faces {
        let corners = face.vertices.map(|i| Vec3::from(stl.vertices[i].0));
        let stored = Vec3::from(face.normal.0);
        let normal = match stored.try_normalize() {
            Some(normal) => normal,
            None => (corners[1] - corners[0])
                .cross(corners[2] - corners[0])
                .try_normalize()
                .unwrap_or(Vec3::Z),
        };
        for corner in corners {
            out.indices.push(out.positions.len() as u32);
            out.positions.push(corner.to_array());
            out.normals.push(normal.to_array());
            out.colors.push([1.0; 4]);
            out.uvs.push([0.0, 0.0]);
        }
    }
    if out.positions.is_empty() {
        return Err(error("the file has no faces"));
    }
    Ok(out.mesh())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    const OBJ: &str = "mtllib one.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl red\nf 1/1 2/2 3/3 4/4\n";
    const MTL: &str = "newmtl red\nKd 1 0 0\n";

    #[test]
    fn an_obj_quad_becomes_two_triangles_with_normals() {
        let mesh = obj_mesh(OBJ.as_bytes(), |_| None).unwrap();
        assert_eq!(mesh.count_vertices(), 4);
        assert_eq!(mesh.indices().unwrap().len(), 6);
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("no normals");
        };
        assert_eq!(normals[0], [0.0, 0.0, 1.0]);
        let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("no uvs");
        };
        assert_eq!(uvs[0], [0.0, 1.0]);
    }

    #[test]
    fn a_material_file_colors_the_vertices() {
        let colors = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(colors)) => colors[0],
            _ => panic!("no colors"),
        };
        let plain = obj_mesh(OBJ.as_bytes(), |_| None).unwrap();
        assert_eq!(colors(&plain), [1.0; 4]);
        let red = obj_mesh(OBJ.as_bytes(), |name| {
            (name == "one.mtl").then(|| MTL.as_bytes().to_vec())
        })
        .unwrap();
        assert_eq!(colors(&red), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn an_ascii_stl_is_flat_shaded() {
        let stl = "solid t\nfacet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
        let mesh = stl_mesh(stl.as_bytes()).unwrap();
        assert_eq!(mesh.count_vertices(), 3);
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("no normals");
        };
        assert_eq!(normals[2], [0.0, 0.0, 1.0]);
    }

    #[test]
    fn an_empty_file_is_an_error() {
        assert!(obj_mesh(b"# nothing\n", |_| None).is_err());
    }
}
