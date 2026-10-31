use super::reader::{BinaryReader, Endian};
use anyhow::{Result, bail};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct NudVertex {
    pub position: [f32; 3],
    pub normal: Option<[f32; 3]>,
    pub color: Option<[f32; 4]>,
    pub uv_coordinates: Vec<[f32; 2]>,
    pub bone_ids: Vec<i32>,
    pub bone_weights: Vec<f32>,
    pub tangent: Option<[f32; 3]>,
    pub bitangent: Option<[f32; 3]>,
}

#[derive(Clone, Debug)]
pub struct NudTexture {
    pub hash: u32,
    pub wrap_mode_s: u8,
    pub wrap_mode_t: u8,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct NudMaterial {
    pub flags: u32,
    pub src_factor: u16,
    pub dst_factor: u16,
    pub cull_mode: u16,
    pub textures: Vec<NudTexture>,
    pub properties: HashMap<String, [f32; 4]>,
}

#[derive(Clone, Debug)]
pub struct NudPolygon {
    pub vertices: Vec<NudVertex>,
    pub vertex_indices: Vec<u16>,
    pub materials: Vec<NudMaterial>,
    pub vert_size: u8,
    pub uv_size: u8,
    pub strip: u16,
}

impl NudPolygon {
    pub fn bone_type(&self) -> u8 {
        self.vert_size & 0xF0
    }

    pub fn normal_type(&self) -> u8 {
        self.vert_size & 0xF
    }

    pub fn uv_count(&self) -> u8 {
        self.uv_size >> 4
    }

    pub fn color_type(&self) -> u8 {
        self.uv_size & 0xE
    }

    pub fn uv_type(&self) -> u8 {
        self.uv_size & 1
    }
}

#[derive(Clone, Debug)]
pub struct NudMesh {
    pub name: String,
    pub polygons: Vec<NudPolygon>,
    pub sort_bias: f32,
    pub single_bind_bone: i16,
}

#[derive(Clone, Debug)]
pub struct NudModel {
    pub meshes: Vec<NudMesh>,
}

pub fn parse_nud_file(path: &Path) -> Result<NudModel> {
    parse_nud(BinaryReader::from_path(path)?)
}

pub fn parse_nud(mut r: BinaryReader) -> Result<NudModel> {
    let magic = r.read_exact(4)?;
    if magic == b"NDP3" {
        r.set_endian(Endian::Big);
    } else if magic == b"NDWD" {
        r.set_endian(Endian::Little);
    } else {
        bail!("invalid NUD magic: {magic:?}");
    }

    let _file_size = r.read_u32()?;
    let saved_endian = r.endian();
    r.set_endian(Endian::Big);
    let _version = r.read_u16()?;
    r.set_endian(saved_endian);

    let poly_sets = r.read_u16()? as usize;
    let _bone_index_start = r.read_i16()?;
    let _bone_index_end = r.read_i16()?;

    let poly_clump_start = r.read_u32()? as usize + 0x30;
    let poly_clump_size = r.read_u32()? as usize;
    let vert_clump_start = poly_clump_start + poly_clump_size;
    let vert_clump_size = r.read_u32()? as usize;
    let vert_add_clump_start = vert_clump_start + vert_clump_size;
    let vert_add_clump_size = r.read_u32()? as usize;
    let name_start = vert_add_clump_start + vert_add_clump_size;

    let _ = (r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?);

    struct MeshDesc {
        name: String,
        sort_bias: f32,
        single_bind: i16,
        poly_count: u16,
    }

    let mut mesh_descriptors = Vec::with_capacity(poly_sets);
    for _ in 0..poly_sets {
        let _ = (r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?);
        let _ = (r.read_f32()?, r.read_f32()?, r.read_f32()?);
        let sort_bias = r.read_f32()?;
        let name_offset = r.read_u32()? as usize;
        let name = r.read_cstring_at(name_start + name_offset, 256)?;
        let _ = r.read_u16()?;
        let _bone_flags = r.read_u16()?;
        let single_bind = r.read_i16()?;
        let poly_count = r.read_u16()?;
        let _position_b = r.read_u32()?;
        mesh_descriptors.push(MeshDesc {
            name,
            sort_bias,
            single_bind,
            poly_count,
        });
    }

    let mut meshes = Vec::with_capacity(mesh_descriptors.len());
    for desc in mesh_descriptors {
        let mut mesh = NudMesh {
            name: desc.name,
            polygons: Vec::new(),
            sort_bias: desc.sort_bias,
            single_bind_bone: desc.single_bind,
        };
        for _ in 0..desc.poly_count {
            match read_polygon(
                &mut r,
                poly_clump_start,
                vert_clump_start,
                vert_add_clump_start,
                name_start,
                mesh.single_bind_bone,
            ) {
                Ok(polygon) => mesh.polygons.push(polygon),
                Err(e) => log::warn!("Skipping NUD polygon in '{}': {e}", mesh.name),
            }
        }
        meshes.push(mesh);
    }

    Ok(NudModel { meshes })
}

fn read_polygon(
    r: &mut BinaryReader,
    poly_clump_start: usize,
    vert_clump_start: usize,
    vert_add_clump_start: usize,
    name_start: usize,
    single_bind: i16,
) -> Result<NudPolygon> {
    let poly_start = r.read_u32()? as usize + poly_clump_start;
    let vert_start = r.read_u32()? as usize + vert_clump_start;
    let ver_add_start = r.read_u32()? as usize + vert_add_clump_start;
    let vert_count = r.read_u16()? as usize;
    let vert_size = r.read_u8()?;
    let uv_size = r.read_u8()?;
    let tex_prop1 = r.read_u32()? as usize;
    let tex_prop2 = r.read_u32()? as usize;
    let tex_prop3 = r.read_u32()? as usize;
    let tex_prop4 = r.read_u32()? as usize;
    let face_count = r.read_u16()? as usize;
    let poly_flag = r.read_u16()?;
    r.skip(0xC);

    let next_polygon_pos = r.position();
    let mut polygon = NudPolygon {
        vertices: Vec::new(),
        vertex_indices: Vec::new(),
        materials: Vec::new(),
        vert_size,
        uv_size,
        strip: poly_flag >> 8,
    };

    let bone_type = vert_size & 0xF0;
    if vert_start >= r.len() || poly_start >= r.len() || (bone_type > 0 && ver_add_start >= r.len())
    {
        r.seek(next_polygon_pos);
        return Ok(polygon);
    }

    polygon.vertices = read_vertices(
        r,
        vert_start,
        ver_add_start,
        vert_count,
        &polygon,
        single_bind,
    )?;

    r.seek(poly_start);
    for _ in 0..face_count {
        polygon.vertex_indices.push(r.read_u16()?);
    }

    polygon.materials = read_materials(r, tex_prop1, tex_prop2, tex_prop3, tex_prop4, name_start)?;
    r.seek(next_polygon_pos);
    Ok(polygon)
}

fn read_vertices(
    r: &mut BinaryReader,
    vert_start: usize,
    ver_add_start: usize,
    vert_count: usize,
    polygon: &NudPolygon,
    single_bind: i16,
) -> Result<Vec<NudVertex>> {
    let mut vertices = vec![NudVertex::default(); vert_count];
    if polygon.bone_type() > 0 {
        r.seek(vert_start);
        for vertex in &mut vertices {
            read_uv_data(r, vertex, polygon)?;
        }
        r.seek(ver_add_start);
        for vertex in &mut vertices {
            read_vertex_data(r, vertex, polygon)?;
        }
    } else {
        r.seek(vert_start);
        for vertex in &mut vertices {
            read_vertex_data(r, vertex, polygon)?;
            read_uv_data(r, vertex, polygon)?;
            vertex.bone_ids = vec![i32::from(single_bind)];
            vertex.bone_weights = vec![1.0];
        }
    }
    Ok(vertices)
}

fn read_uv_data(r: &mut BinaryReader, vertex: &mut NudVertex, polygon: &NudPolygon) -> Result<()> {
    vertex.color = match polygon.color_type() {
        0 => None,
        2 | 6 | 10 | 14 => Some([
            r.read_u8()? as f32 / 255.0,
            r.read_u8()? as f32 / 255.0,
            r.read_u8()? as f32 / 255.0,
            r.read_u8()? as f32 / 255.0,
        ]),
        4 | 8 | 12 => Some([r.read_f16()?, r.read_f16()?, r.read_f16()?, r.read_f16()?]),
        _ => None,
    };

    for _ in 0..polygon.uv_count() {
        let (u, v) = if polygon.uv_type() == 0 {
            (r.read_f16()?, r.read_f16()?)
        } else if polygon.uv_type() == 1 {
            (r.read_f32()?, r.read_f32()?)
        } else {
            bail!("unsupported UV type {}", polygon.uv_type());
        };
        vertex.uv_coordinates.push([u, v]);
    }
    Ok(())
}

fn read_vertex_data(
    r: &mut BinaryReader,
    vertex: &mut NudVertex,
    polygon: &NudPolygon,
) -> Result<()> {
    vertex.position = [r.read_f32()?, r.read_f32()?, r.read_f32()?];

    match polygon.normal_type() {
        0 => {
            let _ = r.read_f32()?;
        }
        1 => {
            let _ = r.read_f32()?;
            vertex.normal = Some([r.read_f32()?, r.read_f32()?, r.read_f32()?]);
            let _ = r.read_f32()?;
        }
        2 | 3 => {
            let _ = r.read_f32()?;
            vertex.normal = Some([r.read_f32()?, r.read_f32()?, r.read_f32()?]);
            let _ = r.read_f32()?;
            vertex.bitangent = Some([r.read_f32()?, r.read_f32()?, r.read_f32()?]);
            let _ = r.read_f32()?;
            vertex.tangent = Some([r.read_f32()?, r.read_f32()?, r.read_f32()?]);
            let _ = r.read_f32()?;
        }
        6 => {
            vertex.normal = Some([r.read_f16()?, r.read_f16()?, r.read_f16()?]);
            let _ = r.read_f16()?;
        }
        7 => {
            vertex.normal = Some([r.read_f16()?, r.read_f16()?, r.read_f16()?]);
            let _ = r.read_f16()?;
            vertex.bitangent = Some([r.read_f16()?, r.read_f16()?, r.read_f16()?]);
            let _ = r.read_f16()?;
            vertex.tangent = Some([r.read_f16()?, r.read_f16()?, r.read_f16()?]);
            let _ = r.read_f16()?;
        }
        other => bail!("unsupported vertex type {other}"),
    }

    match polygon.bone_type() {
        0x00 => {}
        0x10 => {
            vertex.bone_ids = vec![
                r.read_u32()? as i32,
                r.read_u32()? as i32,
                r.read_u32()? as i32,
                r.read_u32()? as i32,
            ];
            vertex.bone_weights = vec![r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?];
        }
        0x20 => {
            vertex.bone_ids = vec![
                i32::from(r.read_u16()?),
                i32::from(r.read_u16()?),
                i32::from(r.read_u16()?),
                i32::from(r.read_u16()?),
            ];
            vertex.bone_weights = vec![r.read_f16()?, r.read_f16()?, r.read_f16()?, r.read_f16()?];
        }
        0x40 => {
            vertex.bone_ids = vec![
                i32::from(r.read_u8()?),
                i32::from(r.read_u8()?),
                i32::from(r.read_u8()?),
                i32::from(r.read_u8()?),
            ];
            vertex.bone_weights = vec![
                r.read_u8()? as f32 / 255.0,
                r.read_u8()? as f32 / 255.0,
                r.read_u8()? as f32 / 255.0,
                r.read_u8()? as f32 / 255.0,
            ];
        }
        other => bail!("unsupported bone type {other:#x}"),
    }
    Ok(())
}

fn read_materials(
    r: &mut BinaryReader,
    tex_prop1: usize,
    tex_prop2: usize,
    tex_prop3: usize,
    tex_prop4: usize,
    name_start: usize,
) -> Result<Vec<NudMaterial>> {
    let mut materials = Vec::new();
    let mut prop_off = tex_prop1;
    while prop_off != 0 {
        r.seek(prop_off);
        let mut material = NudMaterial {
            flags: r.read_u32()?,
            src_factor: 0,
            dst_factor: 0,
            cull_mode: 0,
            textures: Vec::new(),
            properties: HashMap::new(),
        };
        r.skip(4);
        material.src_factor = r.read_u16()?;
        let tex_count = r.read_u16()? as usize;
        material.dst_factor = r.read_u16()?;
        let _alpha_func = r.read_u16()?;
        let _ref_alpha = r.read_u16()?;
        material.cull_mode = r.read_u16()?;
        r.skip(4);
        let _unk2 = r.read_u32()?;
        let _z_buffer_offset = r.read_u32()?;

        for _ in 0..tex_count {
            let hash = r.read_u32()?;
            r.skip(6);
            let _map_mode = r.read_u16()?;
            let wrap_mode_s = r.read_u8()?;
            let wrap_mode_t = r.read_u8()?;
            r.skip(2);
            let _mip_detail = r.read_u8()?;
            let _unknown = r.read_u8()?;
            r.skip(4);
            let _unknown2 = r.read_i16()?;
            material.textures.push(NudTexture {
                hash,
                wrap_mode_s,
                wrap_mode_t,
            });
        }

        let mut mat_att_size = r.read_u32()?;
        if mat_att_size > 0 {
            r.seek(r.position() - 4);
            while mat_att_size != 0 {
                let pos = r.position();
                mat_att_size = r.read_u32()?;
                let name_start_offset = r.read_u32()? as usize;
                r.skip(3);
                let value_count = r.read_u8()? as usize;
                r.skip(4);
                if value_count == 0 {
                    if mat_att_size == 0 {
                        r.seek(pos + 0x10);
                    } else {
                        r.seek(pos + mat_att_size as usize);
                    }
                    continue;
                }
                let prop_name = r.read_cstring_at(name_start + name_start_offset, 256)?;
                let mut values = [0.0; 4];
                for value in values.iter_mut().take(value_count.min(4)) {
                    *value = r.read_f32()?;
                }
                material.properties.insert(prop_name, values);
                if mat_att_size == 0 {
                    r.seek(pos + 0x10 + value_count * 4);
                } else {
                    r.seek(pos + mat_att_size as usize);
                }
            }
        }

        prop_off = if prop_off == tex_prop1 {
            tex_prop2
        } else if prop_off == tex_prop2 {
            tex_prop3
        } else if prop_off == tex_prop3 {
            tex_prop4
        } else {
            0
        };
        materials.push(material);
    }
    Ok(materials)
}

pub fn convert_to_triangles(vertex_indices: &[u16], strip: u16) -> Vec<u32> {
    if strip == 0x40 {
        return vertex_indices.iter().map(|&i| u32::from(i)).collect();
    }
    if strip != 0x0 || vertex_indices.len() < 3 {
        return vertex_indices.iter().map(|&i| u32::from(i)).collect();
    }

    let mut triangles = Vec::new();
    let mut p = 0;
    let mut f1 = vertex_indices[p];
    p += 1;
    let mut f2 = vertex_indices[p];
    p += 1;
    let start_direction: i32 = 1;
    let mut face_direction = start_direction;

    while p < vertex_indices.len() {
        let f3 = vertex_indices[p];
        p += 1;
        if f3 == 0xFFFF {
            if p + 1 < vertex_indices.len() {
                f1 = vertex_indices[p];
                p += 1;
                f2 = vertex_indices[p];
                p += 1;
                face_direction = start_direction;
            }
        } else {
            face_direction *= -1;
            if f1 != f2 && f2 != f3 && f3 != f1 {
                if face_direction > 0 {
                    triangles.extend([u32::from(f3), u32::from(f2), u32::from(f1)]);
                } else {
                    triangles.extend([u32::from(f2), u32::from(f3), u32::from(f1)]);
                }
            }
            f1 = f2;
            f2 = f3;
        }
    }
    triangles
}

#[cfg(test)]
mod tests {
    use super::convert_to_triangles;

    #[test]
    fn triangles_pass_through() {
        assert_eq!(
            convert_to_triangles(&[0, 1, 2, 3, 4, 5], 0x40),
            vec![0, 1, 2, 3, 4, 5]
        );
    }
}
