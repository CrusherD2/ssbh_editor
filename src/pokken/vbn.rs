use super::reader::{BinaryReader, Endian};
use anyhow::{Result, bail};
use std::path::Path;

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct VbnBone {
    pub name: String,
    pub parent_index: i32,
    pub bone_type: u32,
    pub bone_id: u32,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
}

#[derive(Clone, Debug)]
pub struct VbnSkeleton {
    pub bones: Vec<VbnBone>,
}

impl VbnSkeleton {
    pub fn bone_name(&self, index: i32) -> Option<&str> {
        self.bones.get(index as usize).map(|b| b.name.as_str())
    }

    pub fn name_for_hash(&self, hash: u32) -> Option<&str> {
        self.bones
            .iter()
            .find(|b| b.bone_id == hash)
            .map(|b| b.name.as_str())
    }
}

pub fn parse_vbn_file(path: &Path) -> Result<VbnSkeleton> {
    parse_vbn(BinaryReader::from_path(path)?)
}

pub fn parse_vbn(mut r: BinaryReader) -> Result<VbnSkeleton> {
    let magic = r.read_string(4)?;
    match magic.as_str() {
        "VBN " => r.set_endian(Endian::Big),
        " NBV" => r.set_endian(Endian::Little),
        _ => bail!("invalid VBN magic: {magic:?}"),
    }

    let _unk1 = r.read_i16()?;
    let _unk2 = r.read_i16()?;
    let total_bone_count = r.read_u32()? as usize;
    for _ in 0..4 {
        let _ = r.read_u32()?;
    }

    if total_bone_count > 1000 {
        bail!("unreasonable VBN bone count: {total_bone_count}");
    }

    let mut bones = Vec::with_capacity(total_bone_count);
    for _ in 0..total_bone_count {
        let name = r.read_string(64)?;
        let bone_type = r.read_u32()?;
        let mut parent_index = r.read_i32()?;
        let bone_id = r.read_u32()?;
        if parent_index == 0x0FFF_FFFF || parent_index == -1 {
            parent_index = -1;
        }
        bones.push(VbnBone {
            name,
            parent_index,
            bone_type,
            bone_id,
            position: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
        });
    }

    for bone in &mut bones {
        bone.position = [r.read_f32()?, r.read_f32()?, r.read_f32()?];
        bone.rotation = [r.read_f32()?, r.read_f32()?, r.read_f32()?];
        bone.scale = [r.read_f32()?, r.read_f32()?, r.read_f32()?];
    }

    Ok(VbnSkeleton { bones })
}
