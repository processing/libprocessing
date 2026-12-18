use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::mesh::VertexAttributeValues;

fn ensure_vertex_colors(mesh: &mut Mesh) {
    if mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_none() {
        let vertex_count = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .map(|a| a.len())
            .unwrap_or(0);
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            VertexAttributeValues::Float32x4(vec![[1.0, 1.0, 1.0, 1.0]; vertex_count]),
        );
    }
}

/// Bevy authors its primitives y-up, so they are mirrored to render as authored
fn finish(mesh: &mut Mesh) {
    crate::geometry::mirror_y(mesh);
    ensure_vertex_colors(mesh);
}

pub fn box_mesh(width: f32, height: f32, depth: f32) -> Mesh {
    let cuboid = bevy::shape::Cuboid::new(width, height, depth);
    let mut mesh = Mesh::from(cuboid);
    finish(&mut mesh);
    mesh
}

pub fn sphere_mesh(radius: f32, sectors: u32, stacks: u32) -> Mesh {
    let sphere = bevy::shape::Sphere::new(radius);
    let mut mesh = sphere.mesh().uv(sectors, stacks);
    quads_first(&mut mesh, sectors);
    finish(&mut mesh);
    mesh
}

/// Moves the first pole's row of single triangles to the end, so every pair of triangles
/// before the poles is one quad.
fn quads_first(mesh: &mut Mesh, sectors: u32) {
    let pole = sectors as usize * 3;
    match mesh.indices_mut() {
        Some(Indices::U32(indices)) if indices.len() >= pole => indices.rotate_left(pole),
        Some(Indices::U16(indices)) if indices.len() >= pole => indices.rotate_left(pole),
        _ => {}
    }
}

pub fn cylinder_mesh(radius: f32, height: f32, detail: u32) -> Mesh {
    let cylinder = bevy::shape::Cylinder::new(radius, height);
    let mut mesh = cylinder.mesh().resolution(detail).build();
    finish(&mut mesh);
    mesh
}

pub fn cone_mesh(radius: f32, height: f32, detail: u32) -> Mesh {
    let cone = bevy::shape::Cone::new(radius, height);
    let mut mesh = cone.mesh().resolution(detail).build();
    finish(&mut mesh);
    mesh
}

pub fn torus_mesh(radius: f32, tube_radius: f32, major_segments: u32, minor_segments: u32) -> Mesh {
    let torus = bevy::shape::Torus::new(tube_radius, radius);
    let mut mesh = torus
        .mesh()
        .major_resolution(major_segments as usize)
        .minor_resolution(minor_segments as usize)
        .build();
    finish(&mut mesh);
    mesh
}

pub fn capsule_mesh(radius: f32, length: f32, detail: u32) -> Mesh {
    let capsule = bevy::shape::Capsule3d::new(radius, length);
    let mut mesh = capsule
        .mesh()
        .longitudes(detail)
        .latitudes(detail / 2)
        .build();
    finish(&mut mesh);
    mesh
}

pub fn conical_frustum_mesh(radius_top: f32, radius_bottom: f32, height: f32, detail: u32) -> Mesh {
    let frustum = bevy::shape::ConicalFrustum {
        radius_top,
        radius_bottom,
        height,
    };
    let mut mesh = frustum.mesh().resolution(detail).build();
    finish(&mut mesh);
    mesh
}

pub fn tetrahedron_mesh(radius: f32) -> Mesh {
    let r = radius;
    let tetrahedron = bevy::shape::Tetrahedron::new(
        bevy::math::Vec3::new(r, r, r),
        bevy::math::Vec3::new(r, -r, -r),
        bevy::math::Vec3::new(-r, r, -r),
        bevy::math::Vec3::new(-r, -r, r),
    );
    let mut mesh = Mesh::from(tetrahedron);
    finish(&mut mesh);
    mesh
}

pub fn grid_mesh(nx: u32, ny: u32, nz: u32, spacing: f32) -> Mesh {
    let count = (nx as usize) * (ny as usize) * (nz as usize);
    let mut positions = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);

    let half_x = (nx as f32 - 1.0) * 0.5 * spacing;
    let half_y = (ny as f32 - 1.0) * 0.5 * spacing;
    let half_z = (nz as f32 - 1.0) * 0.5 * spacing;
    let inv_x = if nx > 1 { 1.0 / (nx as f32 - 1.0) } else { 0.0 };
    let inv_y = if ny > 1 { 1.0 / (ny as f32 - 1.0) } else { 0.0 };

    for ix in 0..nx {
        for iy in 0..ny {
            for iz in 0..nz {
                positions.push([
                    ix as f32 * spacing - half_x,
                    iy as f32 * spacing - half_y,
                    iz as f32 * spacing - half_z,
                ]);
                uvs.push([ix as f32 * inv_x, iy as f32 * inv_y]);
            }
        }
    }

    let mut mesh = Mesh::new(PrimitiveTopology::PointList, RenderAssetUsages::all());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    ensure_vertex_colors(&mut mesh);
    mesh
}

pub fn plane_mesh(width: f32, height: f32) -> Mesh {
    let plane = bevy::shape::Plane3d::default();
    let mut mesh = plane.mesh().size(width, height).build();
    finish(&mut mesh);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_odd_sphere_pairs_its_triangles_into_quads() {
        let (sectors, stacks) = (5, 4);
        let mesh = sphere_mesh(1.0, sectors, stacks);
        let indices: Vec<u32> = mesh.indices().unwrap().iter().map(|i| i as u32).collect();
        let quads = (sectors * (stacks - 2)) as usize;
        for quad in indices.chunks(6).take(quads) {
            let shared = quad[..3].iter().filter(|i| quad[3..].contains(i)).count();
            assert_eq!(shared, 2);
        }
    }
}
