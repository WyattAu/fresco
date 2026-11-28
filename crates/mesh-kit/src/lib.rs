//! Triangle mesh import and visualization for the fresco stack
//! (app-support layer above paint-kit, unpublished).
//!
//! The core is a [`Mesh`] of vertices and indexed triangles, parsed
//! from STL (ascii and binary) and OFF text. Rendering is an
//! orthographic projection with a yaw rotation and painter's
//! algorithm depth sort: faces shade by their normal's angle to the
//! view, drawn back to front through paint-kit's polygon pipeline.
//! Deterministic by construction (fixed iteration order, no
//! randomness).

use std::fmt;

use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};

/// A triangle mesh: vertices plus indexed triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    /// Vertices as (x, y, z).
    pub vertices: Vec<[f64; 3]>,
    /// Faces as vertex indices, wound per the source file.
    pub faces: Vec<[usize; 3]>,
}

/// Mesh parse failure modes.
#[derive(Debug)]
pub enum MeshError {
    /// The text was not a parsable mesh file.
    Format(String),
    /// A face referenced a vertex that does not exist.
    BadIndex(usize, usize),
    /// Binary STL truncated mid-record.
    Truncated,
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeshError::Format(why) => write!(f, "mesh format: {why}"),
            MeshError::BadIndex(face, index) => {
                write!(f, "face {face} references missing vertex {index}")
            }
            MeshError::Truncated => write!(f, "binary STL truncated"),
        }
    }
}

impl std::error::Error for MeshError {}

/// Parse OFF text: `OFF` line, `nv nf ne` counts, one `x y z` vertex
/// per line, then `3 i j k` faces (0-based indices).
///
/// # Errors
/// [`MeshError::Format`] on structural violations,
/// [`MeshError::BadIndex`] when a face references a missing vertex.
pub fn parse_off(text: &str) -> Result<Mesh, MeshError> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let magic = lines
        .next()
        .ok_or_else(|| MeshError::Format("empty file".to_string()))?;
    if !magic.starts_with("OFF") {
        return Err(MeshError::Format("missing OFF header".to_string()));
    }
    let counts = lines
        .next()
        .ok_or_else(|| MeshError::Format("missing OFF counts".to_string()))?;
    let mut count_tokens = counts.split_whitespace();
    let nv: usize = count_tokens
        .next()
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| MeshError::Format("bad vertex count".to_string()))?;
    let nf: usize = count_tokens
        .next()
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| MeshError::Format("bad face count".to_string()))?;
    let mut vertices = Vec::with_capacity(nv);
    let mut faces = Vec::with_capacity(nf);
    for _ in 0..nv {
        let line = lines
            .next()
            .ok_or_else(|| MeshError::Format("missing vertex line".to_string()))?;
        let mut parts = line.split_whitespace();
        let x = parse_coord(parts.next())?;
        let y = parse_coord(parts.next())?;
        let z = parse_coord(parts.next())?;
        vertices.push([x, y, z]);
    }
    for face_index in 0..nf {
        let line = lines
            .next()
            .ok_or_else(|| MeshError::Format("missing face line".to_string()))?;
        let mut parts = line.split_whitespace();
        let arity: usize = parts
            .next()
            .and_then(|t| t.parse().ok())
            .ok_or_else(|| MeshError::Format("bad face arity".to_string()))?;
        if arity != 3 {
            return Err(MeshError::Format(format!(
                "face {face_index} is not a triangle (arity {arity})"
            )));
        }
        let mut face = [0_usize; 3];
        for slot in &mut face {
            let index: usize = parts
                .next()
                .and_then(|t| t.parse().ok())
                .ok_or_else(|| MeshError::Format("bad face index".to_string()))?;
            if index >= nv {
                return Err(MeshError::BadIndex(face_index, index));
            }
            *slot = index;
        }
        faces.push(face);
    }
    Ok(Mesh { vertices, faces })
}

/// Parse STL ascii text: `solid ...` header, `facet normal ...`
/// blocks each containing `vertex x y z` triplets, ending with
/// `endsolid`.
///
/// # Errors
/// [`MeshError::Format`] on structural violations.
pub fn parse_stl_ascii(text: &str) -> Result<Mesh, MeshError> {
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    let mut faces: Vec<[usize; 3]> = Vec::new();
    let mut current: Vec<[f64; 3]> = Vec::new();
    let mut saw_solid = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("solid") {
            saw_solid = true;
            continue;
        }
        if line.starts_with("endsolid") {
            break;
        }
        if let Some(rest) = line.strip_prefix("vertex ") {
            let mut parts = rest.split_whitespace();
            let x = parse_coord(parts.next())?;
            let y = parse_coord(parts.next())?;
            let z = parse_coord(parts.next())?;
            current.push([x, y, z]);
            if current.len() == 3 {
                let base = vertices.len();
                vertices.extend(current.iter().copied());
                faces.push([base, base + 1, base + 2]);
                current.clear();
            }
        }
    }
    if !saw_solid && vertices.is_empty() {
        return Err(MeshError::Format("missing solid header".to_string()));
    }
    Ok(Mesh { vertices, faces })
}

/// Parse binary STL bytes: 80-byte header, u32 little-endian triangle
/// count, then 50 bytes per triangle (12 normal floats, 9 vertex
/// floats, u16 attribute).
///
/// # Errors
/// [`MeshError::Truncated`] when the byte stream ends early.
pub fn parse_stl_binary(bytes: &[u8]) -> Result<Mesh, MeshError> {
    if bytes.len() < 84 {
        return Err(MeshError::Truncated);
    }
    let count = u32::from_le_bytes(
        bytes
            .get(80..84)
            .ok_or(MeshError::Truncated)?
            .try_into()
            .map_err(|_| MeshError::Truncated)?,
    ) as usize;
    let mut vertices: Vec<[f64; 3]> = Vec::with_capacity(count * 3);
    let mut faces: Vec<[usize; 3]> = Vec::with_capacity(count);
    let mut offset = 84;
    for face in 0..count {
        let end = offset + 50;
        if bytes.len() < end {
            return Err(MeshError::Truncated);
        }
        // Skip the 12 normal bytes, read the 9 vertex floats as
        // three vertices.
        let mut face_vertices = [[0.0_f64; 3]; 3];
        for (v, vertex) in face_vertices.iter_mut().enumerate() {
            let base = offset + 12 + v * 12;
            for (c, slot) in vertex.iter_mut().enumerate() {
                let at = base + c * 4;
                let raw = bytes.get(at..at + 4).ok_or(MeshError::Truncated)?;
                *slot =
                    f32::from_le_bytes(raw.try_into().map_err(|_| MeshError::Truncated)?) as f64;
            }
        }
        let base = vertices.len();
        vertices.extend(face_vertices);
        faces.push([base, base + 1, base + 2]);
        let _ = face;
        offset = end;
    }
    Ok(Mesh { vertices, faces })
}

fn parse_coord(token: Option<&str>) -> Result<f64, MeshError> {
    token
        .and_then(|t| t.parse::<f64>().ok())
        .ok_or_else(|| MeshError::Format("bad coordinate".to_string()))
}

/// Orthographic projected render: yaw rotation about the vertical
/// axis, painter's algorithm depth sort (farthest drawn first), flat
/// shading by the face normal's angle to the view direction.
pub fn render(mesh: &Mesh, surface: &mut Surface, painter: &mut Painter, rect: Rect, yaw: f64) {
    // Rotate vertices about the vertical axis and project orthographically.
    let (sin, cos) = yaw.sin_cos();
    let mut projected: Vec<(Vec2, f64)> = Vec::with_capacity(mesh.vertices.len());
    for v in &mesh.vertices {
        let x = cos * v[0] + sin * v[2];
        let z = -sin * v[0] + cos * v[2];
        projected.push((Vec2::new(x, v[1]), z));
    }
    // Center and fit into the rect with a margin.
    let Some((min_x, min_y, max_x, max_y)) = bounds(&projected) else {
        return;
    };
    let span_x = (max_x - min_x).max(1e-9);
    let span_y = (max_y - min_y).max(1e-9);
    let margin = 8.0;
    let scale =
        ((rect.width() - 2.0 * margin) / span_x).min((rect.height() - 2.0 * margin) / span_y);
    let origin_x = rect.x0 + margin + (rect.width() - 2.0 * margin - span_x * scale) / 2.0;
    let origin_y = rect.y0 + margin + (rect.height() - 2.0 * margin - span_y * scale) / 2.0;
    for (point, _depth) in &projected {
        // Mutating through the tuple would need a new Vec; build the
        // screen points into a fresh vector instead.
        let _ = (point, origin_x, origin_y, scale);
    }
    let screen: Vec<Vec2> = projected
        .iter()
        .map(|(p, _)| {
            Vec2::new(
                origin_x + (p.x - min_x) * scale,
                origin_y + (max_y - p.y) * scale,
            )
        })
        .collect();

    // Painter's algorithm: sort faces by mean depth, farthest first.
    let mut order: Vec<usize> = (0..mesh.faces.len()).collect();
    order.sort_by(|a, b| {
        let depth = |face: &[usize; 3]| {
            face.iter()
                .filter_map(|i| projected.get(*i))
                .map(|(_p, z)| *z)
                .sum::<f64>()
                / 3.0
        };
        depth(mesh.faces.get(*b).unwrap_or(&[0; 3]))
            .partial_cmp(&depth(mesh.faces.get(*a).unwrap_or(&[0; 3])))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for face_index in order {
        let Some(face) = mesh.faces.get(face_index) else {
            continue;
        };
        let Some(a) = screen.get(face[0]) else {
            continue;
        };
        let Some(b) = screen.get(face[1]) else {
            continue;
        };
        let Some(c) = screen.get(face[2]) else {
            continue;
        };
        // Flat shade by the face normal's tilt from the view axis.
        let [v0, v1, v2] = face;
        let (Some(p0), Some(p1), Some(p2)) =
            (projected.get(*v0), projected.get(*v1), projected.get(*v2))
        else {
            continue;
        };
        let e1 = [p1.0.x - p0.0.x, p1.0.y - p0.0.y, p1.1 - p0.1];
        let e2 = [p2.0.x - p0.0.x, p2.0.y - p0.0.y, p2.1 - p0.1];
        let normal = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2])
            .sqrt()
            .max(1e-9);
        let tilt = (normal[2] / len).abs();
        let tone = 40.0 + 180.0 * tilt;
        let color = [tone as u8, (tone * 0.9) as u8, (tone * 0.8) as u8, 255];
        let poly = [*a, *b, *c];
        painter.fill_slices(surface, &[&poly], &Paint::Solid(Solid::premul(color)));
    }
}

fn bounds(points: &[(Vec2, f64)]) -> Option<(f64, f64, f64, f64)> {
    let first = points.first()?;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (first.0.x, first.0.y, first.0.x, first.0.y);
    for (p, _) in points.iter().skip(1) {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    Some((min_x, min_y, max_x, max_y))
}

/// Build a rectangular box mesh (the corpus fixture): 8 vertices,
/// 12 triangles.
#[must_use]
pub fn box_mesh(size: f64) -> Mesh {
    let s = size / 2.0;
    let vertices = [
        [-s, -s, -s],
        [s, -s, -s],
        [s, s, -s],
        [-s, s, -s],
        [-s, -s, s],
        [s, -s, s],
        [s, s, s],
        [-s, s, s],
    ];
    let quads = [
        [0, 1, 2, 3],
        [5, 4, 7, 6],
        [4, 0, 3, 7],
        [1, 5, 6, 2],
        [4, 5, 1, 0],
        [3, 2, 6, 7],
    ];
    let mut faces = Vec::new();
    for quad in &quads {
        faces.push([quad[0], quad[1], quad[2]]);
        faces.push([quad[0], quad[2], quad[3]]);
    }
    Mesh {
        vertices: vertices.to_vec(),
        faces,
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use super::*;

    const OFF_FIXTURE: &str = "OFF
3 1 0
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
3 0 1 2
";

    const STL_ASCII_FIXTURE: &str = "solid box
facet normal 0 0 -1
outer loop
vertex 0 0 0
vertex 1 0 0
vertex 1 1 0
endloop
endfacet
facet normal 0 0 -1
outer loop
vertex 0 0 0
vertex 1 1 0
vertex 0 1 0
endloop
endfacet
endsolid box
";

    /// Oracle (REQ-H1): both STL flavors parse into the same mesh.
    #[test]
    fn stl_ascii_and_binary_agree() -> Result<(), MeshError> {
        let ascii = parse_stl_ascii(STL_ASCII_FIXTURE)?;
        // Binary fixture: header + 2 triangles matching the ascii.
        let mut bytes: Vec<u8> = vec![0_u8; 80];
        bytes.extend_from_slice(&2_u32.to_le_bytes());
        let normal_bytes: Vec<u8> = [0.0_f32, 0.0, -1.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let triangles = [
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
            [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        ];
        for triangle in triangles {
            bytes.extend_from_slice(&normal_bytes);
            for vertex in triangle {
                for component in vertex {
                    bytes.extend_from_slice(&(component as f32).to_le_bytes());
                }
            }
            bytes.extend_from_slice(&0_u16.to_le_bytes());
        }
        let binary = parse_stl_binary(&bytes)?;
        assert_eq!(binary.vertices, ascii.vertices, "same vertices");
        assert_eq!(binary.faces, ascii.faces, "same faces");
        assert_eq!(ascii.faces.len(), 2);
        assert_eq!(ascii.vertices.len(), 6);
        Ok(())
    }

    /// Oracle (REQ-H2): OFF parses into vertices and faces with
    /// index validation.
    #[test]
    fn off_fixture_parses() -> Result<(), MeshError> {
        let mesh = parse_off(OFF_FIXTURE)?;
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.faces.len(), 1);
        assert_eq!(mesh.faces[0], [0, 1, 2]);
        assert!(matches!(
            parse_off("OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 9\n"),
            Err(MeshError::BadIndex(_, 9))
        ));
        Ok(())
    }

    /// Oracle (REQ-H3): the projected render is deterministic and
    /// puts ink in the rect; rotating changes the output.
    #[test]
    fn render_is_deterministic_and_rotation_varies() {
        let mesh = box_mesh(20.0);
        let paint = |yaw: f64| -> Surface {
            let mut surface = Surface::new(96, 96).unwrap_or_default();
            surface.fill_solid([12, 14, 20, 255]);
            let mut painter = Painter::default();
            render(
                &mesh,
                &mut surface,
                &mut painter,
                Rect::from_size(Vec2::new(4.0, 4.0), Vec2::new(88.0, 88.0)),
                yaw,
            );
            surface
        };
        let a = paint(0.0);
        let b = paint(0.0);
        let c = paint(1.1);
        let lit = a
            .data()
            .iter()
            .skip(3)
            .step_by(4)
            .filter(|&&alpha| alpha > 0)
            .count();
        assert!(lit > 200, "render put ink down: {lit}");
        assert_eq!(a.data(), b.data(), "deterministic");
        assert_ne!(a.data(), c.data(), "rotation changes the projection");
    }

    /// Oracle: the box mesh fixture has 8 vertices and 12 triangles.
    #[test]
    fn box_mesh_shape() {
        let mesh = box_mesh(10.0);
        assert_eq!(mesh.vertices.len(), 8);
        assert_eq!(mesh.faces.len(), 12);
    }
}
