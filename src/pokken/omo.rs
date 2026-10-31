use super::reader::{BinaryReader, Endian};
use anyhow::{Result, bail};
use log::info;
use std::path::Path;

const ROT6_EPSILON: f64 = 1.0e-12;
const SCALE1: f64 = 1.0 / std::f64::consts::SQRT_2;
const SCALE2: f64 = (SCALE1 * 2.0) / 1_048_575.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrackType {
    None,
    Interpolated,
    Constant,
    Keyframe,
    Compressed,
}

#[derive(Clone, Debug, Default)]
pub struct OmoBoneFrame {
    pub location: Option<[f32; 3]>,
    pub rotation: Option<[f32; 4]>,
    pub scale: Option<[f32; 3]>,
}

#[derive(Clone, Debug)]
pub struct OmoBoneTrack {
    pub bone_hash: u32,
    pub frames: Vec<OmoBoneFrame>,
}

#[derive(Clone, Debug)]
pub struct OmoAnimation {
    pub name: String,
    pub frame_count: u16,
    pub bone_tracks: Vec<OmoBoneTrack>,
}

struct Node {
    hash: u32,
    key_offset: i32,
    t_type: TrackType,
    r_type: TrackType,
    s_type: TrackType,
    t: [f32; 3],
    t2: [f32; 3],
    rv: [f32; 3],
    rv2: [f32; 3],
    r_extra: f32,
    s: [f32; 3],
    s2: [f32; 3],
}

pub fn parse_omo_file(path: &Path) -> Result<OmoAnimation> {
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("OMO_Animation")
        .to_owned();
    parse_omo(BinaryReader::from_path(path)?, name)
}

pub fn parse_omo(mut r: BinaryReader, name: String) -> Result<OmoAnimation> {
    let magic = r.read_string(4)?;
    if magic != "OMO " {
        bail!("invalid OMO magic: {magic:?}");
    }

    // Smash 4 / Pokken clips are version (1, 3). Detect endian from those shorts so
    // little-endian DX files are not read as byte-swapped garbage.
    let version = r.read_exact(4)?;
    let be_major = u16::from_be_bytes([version[0], version[1]]);
    let be_minor = u16::from_be_bytes([version[2], version[3]]);
    let le_major = u16::from_le_bytes([version[0], version[1]]);
    let le_minor = u16::from_le_bytes([version[2], version[3]]);
    if be_major <= 8 && be_minor <= 16 {
        r.set_endian(Endian::Big);
    } else if le_major <= 8 && le_minor <= 16 {
        r.set_endian(Endian::Little);
        info!("OMO '{name}': little-endian header (version {le_major}.{le_minor})");
    } else {
        r.set_endian(Endian::Big);
    }

    let _ = r.read_u32()?;
    let _ = r.read_u16()?;

    let mut bone_count = r.read_u16()? as usize;
    let frame_count = r.read_u16()?;
    let frame_size = r.read_u16()? as usize;
    let node_offset = r.read_i32()? as usize;
    let inter_offset = r.read_i32()? as usize;
    let key_offset = r.read_i32()? as usize;

    if bone_count > inter_offset / 0x10 {
        bone_count = inter_offset / 0x10;
    }

    let nodes = read_nodes(&mut r, bone_count, node_offset, inter_offset)?;
    let bone_tracks =
        evaluate_frames(&mut r, &nodes, frame_count as usize, frame_size, key_offset)?;

    Ok(OmoAnimation {
        name,
        frame_count,
        bone_tracks,
    })
}

fn read_nodes(
    r: &mut BinaryReader,
    bone_count: usize,
    node_offset: usize,
    inter_offset: usize,
) -> Result<Vec<Node>> {
    r.seek(node_offset);
    let mut nodes = Vec::with_capacity(bone_count);
    for _ in 0..bone_count {
        let flags = r.read_u8()?;
        let t_flag = r.read_u8()?;
        let r_flag = r.read_u8()?;
        let s_flag = r.read_u8()?;
        let bone_hash = r.read_u32()?;
        let inter_rel = r.read_i32()?;
        let key_offset = r.read_i32()?;

        let has_trans = flags & 0x01 == 0x01;
        let has_rot = flags & 0x02 == 0x02;
        let has_scale = flags & 0x04 == 0x04;

        let mut node = Node {
            hash: bone_hash,
            key_offset,
            t_type: TrackType::None,
            r_type: TrackType::None,
            s_type: TrackType::None,
            t: [0.0; 3],
            t2: [0.0; 3],
            rv: [0.0; 3],
            rv2: [0.0; 3],
            r_extra: 0.0,
            s: [1.0; 3],
            s2: [0.0; 3],
        };

        let saved = r.position();
        r.seek(inter_rel as usize + inter_offset);

        if has_trans {
            match t_flag {
                0x8 => {
                    node.t_type = TrackType::Interpolated;
                    node.t = read_vec3(r)?;
                    node.t2 = read_vec3(r)?;
                }
                0x20 => {
                    node.t_type = TrackType::Constant;
                    node.t = read_vec3(r)?;
                }
                0x4 => node.t_type = TrackType::Keyframe,
                _ => {}
            }
        }

        if has_rot {
            match r_flag & 0xF0 {
                0xA0 => node.r_type = TrackType::Compressed,
                0x50 => {
                    node.r_type = TrackType::Interpolated;
                    node.rv = read_vec3(r)?;
                    node.rv2 = read_vec3(r)?;
                }
                0x60 => {
                    node.r_type = TrackType::Keyframe;
                    node.rv = read_vec3(r)?;
                    node.r_extra = r.read_f32()? / 65535.0;
                }
                0x70 => {
                    node.r_type = TrackType::Constant;
                    node.rv = read_vec3(r)?;
                }
                _ => {}
            }
        }

        if has_scale {
            if s_flag & 0xF0 == 0x80 {
                node.s_type = TrackType::Interpolated;
                node.s = read_vec3(r)?;
                node.s2 = read_vec3(r)?;
            }
            // Smash Forge stores constant-scale flags in the low nibble of rFlag.
            if r_flag & 0x0F == 0x02 || r_flag & 0x0F == 0x03 {
                node.s_type = TrackType::Constant;
                node.s = read_vec3(r)?;
            }
        }

        r.seek(saved);
        nodes.push(node);
    }
    Ok(nodes)
}

fn evaluate_frames(
    r: &mut BinaryReader,
    nodes: &[Node],
    frame_count: usize,
    frame_size: usize,
    key_offset: usize,
) -> Result<Vec<OmoBoneTrack>> {
    let mut tracks = Vec::with_capacity(nodes.len());
    for node in nodes {
        let mut frames = Vec::with_capacity(frame_count);
        for frame in 0..frame_count {
            r.seek(key_offset + frame_size * frame + node.key_offset as usize);
            frames.push(eval_node_frame(r, node)?);
        }
        tracks.push(OmoBoneTrack {
            bone_hash: node.hash,
            frames,
        });
    }
    Ok(tracks)
}

fn eval_node_frame(r: &mut BinaryReader, node: &Node) -> Result<OmoBoneFrame> {
    let mut result = OmoBoneFrame::default();
    if !r.can_read(2) {
        return Ok(result);
    }

    match node.t_type {
        TrackType::Interpolated => {
            let i1 = r.read_u16()? as f32 / 0xFFFF as f32;
            let i2 = r.read_u16()? as f32 / 0xFFFF as f32;
            let i3 = r.read_u16()? as f32 / 0xFFFF as f32;
            result.location = Some([
                node.t[0] + node.t2[0] * i1,
                node.t[1] + node.t2[1] * i2,
                node.t[2] + node.t2[2] * i3,
            ]);
        }
        TrackType::Constant => result.location = Some(node.t),
        TrackType::Keyframe => result.location = Some(read_vec3(r)?),
        _ => {}
    }

    match node.r_type {
        TrackType::Compressed => result.rotation = Some(read_compressed_rotation(r)?),
        TrackType::Interpolated => {
            let i1 = r.read_u16()? as f32 / 0xFFFF as f32;
            let i2 = r.read_u16()? as f32 / 0xFFFF as f32;
            let i3 = r.read_u16()? as f32 / 0xFFFF as f32;
            let x = node.rv[0] + node.rv2[0] * i1;
            let y = node.rv[1] + node.rv2[1] * i2;
            let z = node.rv[2] + node.rv2[2] * i3;
            let w = (1.0 - (x * x + y * y + z * z)).abs().sqrt();
            result.rotation = Some(normalize_quat([x, y, z, w]));
        }
        TrackType::Keyframe => {
            let scale = r.read_u16()? as f32 * node.r_extra;
            let x = node.rv[0];
            let y = node.rv[1];
            let z = node.rv[2] + scale;
            let w = rot6_calculate_w(x, y, z);
            result.rotation = Some([x, y, z, w]);
        }
        TrackType::Constant => {
            let [x, y, z] = node.rv;
            let w = (1.0 - (x * x + y * y + z * z)).abs().sqrt();
            result.rotation = Some(normalize_quat([x, y, z, w]));
        }
        _ => {}
    }

    match node.s_type {
        TrackType::Interpolated => {
            let i1 = r.read_u16()? as f32 / 0xFFFF as f32;
            let i2 = r.read_u16()? as f32 / 0xFFFF as f32;
            let i3 = r.read_u16()? as f32 / 0xFFFF as f32;
            result.scale = Some([
                node.s[0] + node.s2[0] * i1,
                node.s[1] + node.s2[1] * i2,
                node.s[2] + node.s2[2] * i3,
            ]);
        }
        TrackType::Constant => result.scale = Some(node.s),
        _ => {}
    }

    Ok(result)
}

fn read_vec3(r: &mut BinaryReader) -> Result<[f32; 3]> {
    Ok([r.read_f32()?, r.read_f32()?, r.read_f32()?])
}

fn read_compressed_rotation(r: &mut BinaryReader) -> Result<[f32; 4]> {
    let b = r.read_exact(8)?;
    let f1 = (u32::from(b[0]) << 12) | (u32::from(b[1]) << 4) | (u32::from(b[2] & 0xF0) >> 4);
    let f2 = (u32::from(b[2] & 0x0F) << 16) | (u32::from(b[3]) << 8) | u32::from(b[4]);
    let f3 = (u32::from(b[5]) << 12) | (u32::from(b[6]) << 4) | (u32::from(b[7] & 0xF0) >> 4);
    let flags = b[7] & 0x0F;
    let c1 = encoded_rot10(f1);
    let c2 = encoded_rot10(f2);
    let c3 = encoded_rot10(f3);
    let q = match flags {
        0 => {
            let (y, z, w) = (c1, c2, c3);
            let x = (1.0 - (y * y + z * z + w * w)).abs().sqrt();
            [x, y, z, w]
        }
        1 => {
            let (x, z, w) = (c1, c2, c3);
            let y = (1.0 - (x * x + z * z + w * w)).abs().sqrt();
            [x, y, z, w]
        }
        2 => {
            let (x, y, w) = (c1, c2, c3);
            let z = (1.0 - (x * x + y * y + w * w)).abs().sqrt();
            [x, y, z, w]
        }
        _ => {
            let (x, y, z) = (c1, c2, c3);
            let w = (1.0 - (x * x + y * y + z * z)).abs().sqrt();
            [x, y, z, w]
        }
    };
    Ok(q)
}

fn encoded_rot10(value: u32) -> f32 {
    (value as f64 * SCALE2 - SCALE1) as f32
}

fn rot6_calculate_w(x: f32, y: f32, z: f32) -> f32 {
    let cumulative = 1.0 - f64::from(x * x + y * y + z * z);
    let sqrt_cumulative = if cumulative - ROT6_EPSILON < 0.0 {
        0.0
    } else if cumulative > 0.0 {
        1.0 / cumulative.abs().sqrt()
    } else {
        0.0
    };
    let f7 = (0.5 * cumulative) * sqrt_cumulative;
    let f8 = 1.5 - (f7 * sqrt_cumulative);
    let mut f0 = f8 * sqrt_cumulative;
    let f9 = (0.5 * cumulative) * f0;
    let f10 = 1.5 - (f9 * f0);
    f0 *= f10;
    let f11 = (0.5 * cumulative) * f0;
    let f13 = 1.5 - (f11 * f0);
    f0 *= f13;
    (cumulative * f0) as f32
}

fn normalize_quat(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len < 1e-8 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    }
}
