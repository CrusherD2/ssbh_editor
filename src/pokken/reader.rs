use anyhow::{bail, Result};
use half::f16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endian {
    Big,
    Little,
}

pub struct BinaryReader {
    data: Vec<u8>,
    pos: usize,
    endian: Endian,
}

impl BinaryReader {
    pub fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            pos: 0,
            endian: Endian::Big,
        }
    }

    pub fn from_path(path: &std::path::Path) -> Result<Self> {
        Ok(Self::new(std::fs::read(path)?))
    }

    pub fn set_endian(&mut self, endian: Endian) {
        self.endian = endian;
    }

    pub fn endian(&self) -> Endian {
        self.endian
    }

    pub fn seek(&mut self, pos: usize) {
        self.pos = pos.min(self.data.len());
    }

    pub fn skip(&mut self, count: usize) {
        self.seek(self.pos.saturating_add(count));
    }

    pub fn align_to(&mut self, alignment: usize) {
        if alignment == 0 {
            return;
        }
        let remainder = self.pos % alignment;
        if remainder != 0 {
            self.skip(alignment - remainder);
        }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn can_read(&self, size: usize) -> bool {
        self.remaining() >= size
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    pub fn read_bytes(&mut self, size: usize) -> Result<&[u8]> {
        if !self.can_read(size) {
            bail!(
                "tried to read {size} bytes at {} but only {} remain",
                self.pos,
                self.remaining()
            );
        }
        let start = self.pos;
        self.pos += size;
        Ok(&self.data[start..self.pos])
    }

    pub fn read_exact(&mut self, size: usize) -> Result<Vec<u8>> {
        Ok(self.read_bytes(size)?.to_vec())
    }

    pub fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    pub fn read_u16(&mut self) -> Result<u16> {
        let endian = self.endian;
        let bytes: [u8; 2] = self.read_exact(2)?.try_into().unwrap();
        Ok(match endian {
            Endian::Big => u16::from_be_bytes(bytes),
            Endian::Little => u16::from_le_bytes(bytes),
        })
    }

    pub fn read_i16(&mut self) -> Result<i16> {
        Ok(self.read_u16()? as i16)
    }

    pub fn read_u32(&mut self) -> Result<u32> {
        let endian = self.endian;
        let bytes: [u8; 4] = self.read_exact(4)?.try_into().unwrap();
        Ok(match endian {
            Endian::Big => u32::from_be_bytes(bytes),
            Endian::Little => u32::from_le_bytes(bytes),
        })
    }

    pub fn read_i32(&mut self) -> Result<i32> {
        Ok(self.read_u32()? as i32)
    }

    pub fn read_f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.read_u32()?))
    }

    pub fn read_f16(&mut self) -> Result<f32> {
        Ok(f16::from_bits(self.read_u16()?).to_f32())
    }

    pub fn read_string(&mut self, length: usize) -> Result<String> {
        let bytes = self.read_bytes(length)?;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        Ok(String::from_utf8_lossy(&bytes[..end]).into_owned())
    }

    pub fn read_cstring(&mut self, max_length: usize) -> Result<String> {
        let mut bytes = Vec::new();
        for _ in 0..max_length {
            if !self.can_read(1) {
                break;
            }
            let b = self.read_u8()?;
            if b == 0 {
                break;
            }
            bytes.push(b);
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn read_cstring_at(&mut self, offset: usize, max_length: usize) -> Result<String> {
        let saved = self.pos;
        self.seek(offset);
        let result = self.read_cstring(max_length);
        self.seek(saved);
        result
    }
}
