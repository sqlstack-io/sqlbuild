//! Files of named, separately checksummed sections that readers may skip or carry forward.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use crate::digest::main::bytes_digest::bytes_digest;
use crate::digest::types::ContentDigest;
use crate::store::errors::StoreDecodeError;
use crate::store::models::{RecordReader, RecordWriter};

const MAGIC: &[u8; 8] = b"SQBREUSE";
const FORMAT_VERSION: u32 = 1;
const DIGEST_BYTES: usize = 32;

/// One file's sections in stored order and the digest identifying the file.
#[derive(Debug)]
pub(crate) struct SectionFile {
    pub(crate) identity: ContentDigest,
    pub(crate) sections: Vec<(String, Vec<u8>)>,
}

impl SectionFile {
    /// The bytes of the section called `name`.
    pub(crate) fn section(&self, name: &str) -> Option<&[u8]> {
        self.sections
            .iter()
            .find(|(section, _)| section == name)
            .map(|(_, bytes)| bytes.as_slice())
    }
}

/// Publish borrowed sections in order without assembling a second copy of the payload.
pub(crate) fn write_sections(
    path: &Path,
    role: &str,
    sections: &[(&str, &[u8])],
) -> std::io::Result<ContentDigest> {
    let mut header: RecordWriter = RecordWriter::default();
    header.put_str(role);
    header.put_u64(sections.len() as u64);
    for (name, bytes) in sections {
        header.put_str(name);
        header.put_u64(bytes.len() as u64);
        header.put_bytes(&bytes_digest(bytes));
    }
    let header: Vec<u8> = header.into_bytes();
    let identity: ContentDigest = bytes_digest(&header);
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(directory)?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(MAGIC)?;
    file.write_all(&FORMAT_VERSION.to_le_bytes())?;
    file.write_all(&(header.len() as u64).to_le_bytes())?;
    file.write_all(&header)?;
    file.write_all(&identity)?;
    for (_, bytes) in sections {
        file.write_all(bytes)?;
    }
    let _ = file.persist(path).map_err(|error| error.error)?;
    Ok(identity)
}

/// Read each section directly into its final buffer. Never reserve a size from an unchecked header.
pub(crate) fn read_sections(path: &Path, role: &str) -> Result<SectionFile, StoreDecodeError> {
    let file: File = File::open(path).map_err(|_| StoreDecodeError)?;
    let remaining: u64 = file.metadata().map_err(|_| StoreDecodeError)?.len();
    let mut source: BoundedFile = BoundedFile { file, remaining };
    let magic: [u8; 8] = source.exact()?;
    let version: [u8; 4] = source.exact()?;
    let length: [u8; 8] = source.exact()?;
    if &magic != MAGIC || u32::from_le_bytes(version) != FORMAT_VERSION {
        return Err(StoreDecodeError);
    }
    let header: Vec<u8> = source.part(u64::from_le_bytes(length))?;
    let identity: [u8; DIGEST_BYTES] = source.exact()?;
    if bytes_digest(&header) != identity {
        return Err(StoreDecodeError);
    }
    let mut reader: RecordReader<'_> = RecordReader::new(&header);
    if reader.string()? != role {
        return Err(StoreDecodeError);
    }
    let count: u64 = reader.u64()?;
    let mut sections: Vec<(String, Vec<u8>)> = Vec::new();
    for _ in 0..count {
        let name: String = reader.string()?;
        let size: u64 = reader.u64()?;
        let digest: &[u8] = reader.bytes()?;
        let section: Vec<u8> = source.part(size)?;
        if bytes_digest(&section).as_slice() != digest {
            return Err(StoreDecodeError);
        }
        sections.push((name, section));
    }
    reader.finish()?;
    if !source.exhausted()? {
        return Err(StoreDecodeError);
    }
    Ok(SectionFile { identity, sections })
}

/// An open section file and the bytes its length says are still unread.
struct BoundedFile {
    file: File,
    remaining: u64,
}

impl BoundedFile {
    /// The next `N` bytes.
    fn exact<const N: usize>(&mut self) -> Result<[u8; N], StoreDecodeError> {
        let bytes: Vec<u8> = self.part(N as u64)?;
        bytes.try_into().map_err(|_| StoreDecodeError)
    }

    /// The next `size` bytes, refused before reserving when the file is shorter.
    fn part(&mut self, size: u64) -> Result<Vec<u8>, StoreDecodeError> {
        self.remaining = self.remaining.checked_sub(size).ok_or(StoreDecodeError)?;
        let mut bytes: Vec<u8> = Vec::new();
        bytes
            .try_reserve_exact(usize::try_from(size).map_err(|_| StoreDecodeError)?)
            .map_err(|_| StoreDecodeError)?;
        (&mut self.file)
            .take(size)
            .read_to_end(&mut bytes)
            .map_err(|_| StoreDecodeError)?;
        if bytes.len() as u64 != size {
            return Err(StoreDecodeError);
        }
        Ok(bytes)
    }

    /// Whether every byte has been read and nothing follows.
    fn exhausted(&mut self) -> Result<bool, StoreDecodeError> {
        let trailing: usize = self.file.read(&mut [0]).map_err(|_| StoreDecodeError)?;
        Ok(self.remaining == 0 && trailing == 0)
    }
}
