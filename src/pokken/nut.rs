use super::reader::{BinaryReader, Endian};
use anyhow::{bail, Result};
use image_dds::{ImageFormat, Surface};
use nutexb::{NutexbFile, NutexbFormat};
use std::path::Path;

const DDS_CUBEMAP: u32 = 0x200;
const DDS_CUBEMAP_ALLFACES: u32 = 0xFC00;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NutFormat {
    Dxt1,
    Dxt3,
    Dxt5,
    Rgb565,
    Rgba4444,
    Rgba8,
    Abgr8,
    Rgba8Alt,
    Bc4,
    Bc5,
    Unknown(u8),
}

impl NutFormat {
    fn from_value(value: u8) -> Self {
        match value {
            0x0 => Self::Dxt1,
            0x1 => Self::Dxt3,
            0x2 => Self::Dxt5,
            0x8 => Self::Rgb565,
            0xC => Self::Rgba4444,
            0xE => Self::Rgba8,
            0x10 => Self::Abgr8,
            0x11 => Self::Rgba8Alt,
            0x15 => Self::Bc4,
            0x16 => Self::Bc5,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Clone, Debug)]
pub struct NutMipmap {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct NutTexture {
    pub texture_id: u32,
    pub width: u32,
    pub height: u32,
    pub format: NutFormat,
    pub mipmaps: Vec<NutMipmap>,
}

pub fn parse_nut_file(path: &Path) -> Result<Vec<NutTexture>> {
    parse_nut(BinaryReader::from_path(path)?)
}

pub fn parse_nut(mut r: BinaryReader) -> Result<Vec<NutTexture>> {
    r.set_endian(Endian::Big);
    let magic = r.read_string(4)?;
    let version = r.read_u16()?;
    match magic.as_str() {
        "NTP3" => r.set_endian(Endian::Big),
        "NTWD" => r.set_endian(Endian::Little),
        "NTWU" => bail!("NTWU (Wii U tiled) NUT textures are not supported"),
        _ => bail!("invalid NUT magic: {magic:?}"),
    }
    read_ntp3(&mut r, version)
}

fn read_ntp3(r: &mut BinaryReader, version: u16) -> Result<Vec<NutTexture>> {
    r.seek(0x6);
    let count = r.read_u16()? as usize;
    r.skip(8);

    let mut textures = Vec::new();
    let mut header_ptr = 0x10usize;
    for _ in 0..count {
        r.seek(header_ptr);
        let total_size = r.read_i32()? as usize;
        r.skip(4);
        let data_size = r.read_i32()? as usize;
        let header_size = r.read_u16()? as usize;
        r.skip(2);
        r.skip(1);
        let mipmap_count = r.read_u8()?.max(1) as usize;
        r.skip(1);
        let format = NutFormat::from_value(r.read_u8()?);
        let width = u32::from(r.read_u16()?);
        let height = u32::from(r.read_u16()?);
        r.skip(4);
        let caps2 = r.read_u32()?;
        let is_cubemap = caps2 & DDS_CUBEMAP != 0 && caps2 & DDS_CUBEMAP_ALLFACES == DDS_CUBEMAP_ALLFACES;
        let surface_count = if is_cubemap { 6 } else { 1 };

        let data_offset = if version < 0x0200 {
            let _ = r.read_i32()?;
            header_ptr + header_size
        } else {
            r.read_i32()? as usize + header_ptr
        };
        let _ = (r.read_i32()?, r.read_i32()?, r.read_i32()?);

        let mut cmap_size1 = 0usize;
        if is_cubemap {
            cmap_size1 = r.read_i32()? as usize;
            let _ = r.read_i32()?;
            r.skip(8);
        }

        let mut mip_sizes = vec![0usize; mipmap_count];
        if mipmap_count <= 1 {
            mip_sizes[0] = if is_cubemap { cmap_size1 } else { data_size };
        } else {
            for size in &mut mip_sizes {
                *size = r.read_i32()? as usize;
            }
            r.align_to(0x10);
        }

        r.skip(0x10);
        r.skip(4);
        let _ = r.read_i32()?;
        let hash_id = r.read_u32()?;
        r.skip(4);

        let mut current = data_offset;
        let mut mipmaps = Vec::new();
        for (mip_level, size) in mip_sizes.iter().copied().enumerate().take(mipmap_count) {
            let mip_width = (width >> mip_level).max(1);
            let mip_height = (height >> mip_level).max(1);
            if size == 0 || current + size > r.len() {
                log::warn!(
                    "Texture 0x{hash_id:08X} mip {mip_level} is missing or truncated"
                );
                break;
            }
            let data = r.as_slice()[current..current + size].to_vec();
            current += size;
            mipmaps.push(NutMipmap {
                width: mip_width,
                height: mip_height,
                data,
            });
        }

        if is_cubemap && surface_count > 1 {
            for _ in 1..surface_count {
                for size in mip_sizes.iter().take(mipmap_count) {
                    current += *size;
                }
            }
        }

        header_ptr = if version < 0x0200 {
            header_ptr + total_size
        } else {
            header_ptr + header_size
        };

        if !mipmaps.is_empty() {
            textures.push(NutTexture {
                texture_id: hash_id,
                width,
                height,
                format,
                mipmaps,
            });
        }
    }
    Ok(textures)
}

pub fn nut_to_nutexb(texture: &NutTexture) -> Result<NutexbFile> {
    let mip = texture
        .mipmaps
        .first()
        .ok_or_else(|| anyhow::anyhow!("texture 0x{:08X} has no mipmaps", texture.texture_id))?;
    let rgba = decode_to_rgba(texture, mip)?;
    let name = format!("{:08X}", texture.texture_id);
    Ok(NutexbFile::from_surface(
        nutexb::Surface {
            width: mip.width,
            height: mip.height,
            depth: 1,
            image_data: rgba,
            mipmap_count: 1,
            layer_count: 1,
            image_format: NutexbFormat::R8G8B8A8Srgb,
        },
        name,
    )?)
}

fn decode_to_rgba(texture: &NutTexture, mip: &NutMipmap) -> Result<Vec<u8>> {
    match texture.format {
        NutFormat::Dxt1 => decode_bc(mip, ImageFormat::BC1RgbaUnormSrgb),
        NutFormat::Dxt3 => decode_bc(mip, ImageFormat::BC2RgbaUnormSrgb),
        NutFormat::Dxt5 => decode_bc(mip, ImageFormat::BC3RgbaUnormSrgb),
        NutFormat::Bc4 => decode_bc(mip, ImageFormat::BC4RUnorm),
        NutFormat::Bc5 => decode_bc(mip, ImageFormat::BC5RgUnorm),
        NutFormat::Rgba8 | NutFormat::Rgba8Alt => decode_rgba8_swapped(mip),
        NutFormat::Abgr8 => decode_abgr8(mip),
        NutFormat::Rgb565 => decode_rgb565(mip),
        NutFormat::Rgba4444 => decode_rgba4444(mip),
        NutFormat::Unknown(value) => {
            log::warn!("Unknown NUT format 0x{value:02X}, filling magenta");
            Ok(fallback_pixels(mip))
        }
    }
}

fn decode_bc(mip: &NutMipmap, image_format: ImageFormat) -> Result<Vec<u8>> {
    let surface = Surface {
        width: mip.width,
        height: mip.height,
        depth: 1,
        layers: 1,
        mipmaps: 1,
        image_format,
        data: mip.data.as_slice(),
    };
    match surface.decode_rgba8() {
        Ok(decoded) => Ok(decoded.data),
        Err(e) => {
            log::warn!("Failed to decode compressed NUT mip: {e}");
            Ok(fallback_pixels(mip))
        }
    }
}

fn decode_rgba8_swapped(mip: &NutMipmap) -> Result<Vec<u8>> {
    let expected = (mip.width * mip.height * 4) as usize;
    let mut data = mip.data.clone();
    data.resize(expected, 0);
    for pixel in data.chunks_exact_mut(4) {
        pixel.rotate_left(1);
    }
    Ok(data)
}

fn decode_abgr8(mip: &NutMipmap) -> Result<Vec<u8>> {
    let expected = (mip.width * mip.height * 4) as usize;
    let mut data = mip.data.clone();
    data.resize(expected, 0);
    for pixel in data.chunks_exact_mut(4) {
        pixel.swap(0, 3);
        pixel.swap(1, 2);
    }
    Ok(data)
}

fn decode_rgb565(mip: &NutMipmap) -> Result<Vec<u8>> {
    let count = (mip.width * mip.height) as usize;
    let mut out = vec![0u8; count * 4];
    for (i, chunk) in mip.data.chunks_exact(2).take(count).enumerate() {
        let value = u16::from_le_bytes([chunk[0], chunk[1]]);
        let r = ((((value >> 11) & 0x1F) * 255) / 31) as u8;
        let g = ((((value >> 5) & 0x3F) * 255) / 63) as u8;
        let b = (((value & 0x1F) * 255) / 31) as u8;
        out[i * 4..i * 4 + 4].copy_from_slice(&[r, g, b, 255]);
    }
    Ok(out)
}

fn decode_rgba4444(mip: &NutMipmap) -> Result<Vec<u8>> {
    let count = (mip.width * mip.height) as usize;
    let mut out = vec![0u8; count * 4];
    for (i, chunk) in mip.data.chunks_exact(2).take(count).enumerate() {
        let value = u16::from_le_bytes([chunk[0], chunk[1]]);
        let r = ((((value >> 12) & 0xF) * 255) / 15) as u8;
        let g = ((((value >> 8) & 0xF) * 255) / 15) as u8;
        let b = ((((value >> 4) & 0xF) * 255) / 15) as u8;
        let a = (((value & 0xF) * 255) / 15) as u8;
        out[i * 4..i * 4 + 4].copy_from_slice(&[r, g, b, a]);
    }
    Ok(out)
}

fn fallback_pixels(mip: &NutMipmap) -> Vec<u8> {
    let count = (mip.width * mip.height) as usize;
    let mut data = Vec::with_capacity(count * 4);
    for _ in 0..count {
        data.extend_from_slice(&[255, 0, 255, 255]);
    }
    data
}
