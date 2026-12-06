//! The container: a header, an index of offsets, and the blobs the index names, each a FourCC, a size and its data.
//!
//! ```text
//! 0   'DXBC'
//! 4   hash, 16 bytes
//! 20  version: major u16 (1), minor u16 (0)
//! 24  size of the container in bytes
//! 28  number of blobs
//! 32  offset of each blob's header from the start of the container
//! ```

use crate::u32_at;

pub const HEADER_SIZE: usize = 32;
pub const BLOB_HEADER_SIZE: usize = 8;

pub const fn fourcc(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

pub const DXBC: u32 = fourcc(b"DXBC");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// shorter than a header
    TooShort,
    /// the size in the header is not the size given
    SizeMismatch,
    /// not 'DXBC' version 1.0
    NotDxbc,
    /// the index does not fit in the container
    IndexOutOfBounds,
    /// a blob's header or data does not fit in the container
    BlobOutOfBounds,
    /// a blob does not start where the one before it (or the index) ends
    BlobNotContiguous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blob<'a> {
    pub fourcc: u32,
    pub data: &'a [u8],
}

/// A container whose header, index and blobs have been checked.
#[derive(Debug, Clone, Copy)]
pub struct Container<'a> {
    bytes: &'a [u8],
    blobs: usize,
}

impl<'a> Container<'a> {
    /// `bytes` is the whole container and nothing more. Every blob has to follow the one before it with nothing
    /// between, as Microsoft's parser has it: what was read is then all of the container.
    pub fn read(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.len() < HEADER_SIZE {
            return Err(Error::TooShort);
        }
        let field = |at| u32_at(bytes, at).expect("inside the header");
        if field(24) as usize != bytes.len() {
            return Err(Error::SizeMismatch);
        }
        if field(0) != DXBC || field(20) != 1 {
            return Err(Error::NotDxbc);
        }
        let blobs = field(28) as usize;
        // in u64: a count from the file times four does not fit 32 bits
        let mut end = HEADER_SIZE as u64 + 4 * blobs as u64;
        if end > bytes.len() as u64 {
            return Err(Error::IndexOutOfBounds);
        }
        for blob in 0..blobs {
            let at = field(HEADER_SIZE + 4 * blob) as u64;
            if at + BLOB_HEADER_SIZE as u64 > bytes.len() as u64 {
                return Err(Error::BlobOutOfBounds);
            }
            let size = field(at as usize + 4) as u64;
            if at + BLOB_HEADER_SIZE as u64 + size > bytes.len() as u64 {
                return Err(Error::BlobOutOfBounds);
            }
            if at != end {
                return Err(Error::BlobNotContiguous);
            }
            end = at + BLOB_HEADER_SIZE as u64 + size;
        }
        Ok(Self { bytes, blobs })
    }

    pub fn len(&self) -> usize {
        self.blobs
    }

    pub fn is_empty(&self) -> bool {
        self.blobs == 0
    }

    pub fn hash(&self) -> &'a [u8; 16] {
        self.bytes[4..20].try_into().expect("16 bytes")
    }

    pub fn blob(&self, index: usize) -> Option<Blob<'a>> {
        if index >= self.blobs {
            return None;
        }
        // read() checked all of these
        let at = u32_at(self.bytes, HEADER_SIZE + 4 * index)? as usize;
        let size = u32_at(self.bytes, at + 4)? as usize;
        let data = self.bytes.get(at + BLOB_HEADER_SIZE..at + BLOB_HEADER_SIZE + size)?;
        Some(Blob { fourcc: u32_at(self.bytes, at)?, data })
    }

    pub fn blobs(&self) -> impl Iterator<Item = Blob<'a>> + '_ {
        (0..self.blobs).filter_map(|index| self.blob(index))
    }

    /// the first blob of that FourCC
    pub fn find(&self, fourcc: u32) -> Option<Blob<'a>> {
        self.blobs().find(|blob| blob.fourcc == fourcc)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// a container of these blobs, as the compiler lays one out
    pub(crate) fn build(blobs: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"DXBC");
        bytes.extend_from_slice(&[0xab; 16]);
        bytes.extend_from_slice(&[1, 0, 0, 0]);
        bytes.extend_from_slice(&[0; 4]);
        bytes.extend_from_slice(&(blobs.len() as u32).to_le_bytes());
        let mut at = HEADER_SIZE + 4 * blobs.len();
        for (_, data) in blobs {
            bytes.extend_from_slice(&(at as u32).to_le_bytes());
            at += BLOB_HEADER_SIZE + data.len();
        }
        for (name, data) in blobs {
            bytes.extend_from_slice(*name);
            bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
            bytes.extend_from_slice(data);
        }
        let size = bytes.len() as u32;
        bytes[24..28].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    fn set(bytes: &mut [u8], at: usize, value: u32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn reads_what_it_is_given() {
        let bytes = build(&[(b"ISGN", &[1, 2, 3, 4]), (b"SHEX", &[]), (b"ISGN", &[9])]);
        let container = Container::read(&bytes).unwrap();
        assert_eq!(container.len(), 3);
        assert_eq!(container.hash(), &[0xab; 16]);
        assert_eq!(container.blob(0), Some(Blob { fourcc: fourcc(b"ISGN"), data: &[1, 2, 3, 4] }));
        assert_eq!(container.blob(1), Some(Blob { fourcc: fourcc(b"SHEX"), data: &[] }));
        assert_eq!(container.blob(3), None);
        assert_eq!(container.find(fourcc(b"ISGN")).unwrap().data, &[1, 2, 3, 4]);
        assert_eq!(container.find(fourcc(b"OSGN")), None);
        let empty = build(&[]);
        assert!(Container::read(&empty).unwrap().is_empty());
    }

    #[test]
    fn refuses_a_header_that_is_not_one() {
        let good = build(&[(b"ISGN", &[1, 2, 3, 4])]);
        assert_eq!(Container::read(&good[..31]).unwrap_err(), Error::TooShort);
        assert_eq!(Container::read(&good[..good.len() - 1]).unwrap_err(), Error::SizeMismatch);
        let mut longer = good.clone();
        longer.push(0);
        assert_eq!(Container::read(&longer).unwrap_err(), Error::SizeMismatch);
        let mut bytes = good.clone();
        bytes[0] = b'X';
        assert_eq!(Container::read(&bytes).unwrap_err(), Error::NotDxbc);
        let mut bytes = good.clone();
        bytes[22] = 1;
        assert_eq!(Container::read(&bytes).unwrap_err(), Error::NotDxbc);
    }

    #[test]
    fn refuses_an_index_or_a_blob_outside_the_container() {
        let good = build(&[(b"ISGN", &[1, 2, 3, 4]), (b"OSGN", &[5, 6])]);
        for count in [3, 1000, u32::MAX / 4 + 1, u32::MAX] {
            let mut bytes = good.clone();
            set(&mut bytes, 28, count);
            assert!(Container::read(&bytes).is_err(), "{count} blobs");
        }
        let mut bytes = good.clone();
        set(&mut bytes, 32, good.len() as u32 - 4);
        assert_eq!(Container::read(&bytes).unwrap_err(), Error::BlobOutOfBounds);
        let mut bytes = good.clone();
        set(&mut bytes, 32, u32::MAX);
        assert_eq!(Container::read(&bytes).unwrap_err(), Error::BlobOutOfBounds);
        // a size that wraps 32 bits when the offset is added to it
        let mut bytes = good.clone();
        set(&mut bytes, 40 + 4, u32::MAX - 40);
        assert_eq!(Container::read(&bytes).unwrap_err(), Error::BlobOutOfBounds);
        let mut bytes = good.clone();
        set(&mut bytes, 40 + 4, 5);
        assert!(Container::read(&bytes).is_err());
    }

    #[test]
    fn refuses_blobs_that_overlap_or_leave_a_gap() {
        let good = build(&[(b"ISGN", &[1, 2, 3, 4]), (b"OSGN", &[5, 6, 7, 8, 9, 10, 11, 12])]);
        // the second blob named as the first as well
        let mut bytes = good.clone();
        let second = u32_at(&bytes, 36).unwrap();
        set(&mut bytes, 32, second);
        assert_eq!(Container::read(&bytes).unwrap_err(), Error::BlobNotContiguous);
        // the first blob shorter than the gap to the second
        let mut bytes = good.clone();
        set(&mut bytes, 40 + 4, 3);
        assert_eq!(Container::read(&bytes).unwrap_err(), Error::BlobNotContiguous);
        // an index that points into the header
        let mut bytes = good.clone();
        set(&mut bytes, 32, 0);
        assert!(Container::read(&bytes).is_err());
    }
}
