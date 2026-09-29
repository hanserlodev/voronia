use std::io::Read;
use std::path::Path;

use vor_core::world::World;

use crate::error::FormatError;
use crate::header::{VornHeader, VornMetadata};

const MAX_META: u64 = 16 * 1024 * 1024;
const MAX_PAYLOAD: u64 = 512 * 1024 * 1024;

/// Loads a `World` from a `.vorn` file.
///
/// Reads the header, validates magic + version, then deserializes metadata and payload.
pub fn load(path: impl AsRef<Path>) -> Result<(World, VornMetadata), FormatError> {
    let mut file = std::fs::File::open(path.as_ref())?;

    // Read fixed 16-byte header
    let mut header_buf = [0u8; 16];
    file.read_exact(&mut header_buf)?;
    let header = VornHeader::decode(&header_buf)?;
    if header.metadata_len as u64 > MAX_META {
        return Err(FormatError::TooLarge {
            what: "metadata",
            size: header.metadata_len as u64,
            limit: MAX_META,
        });
    }

    // Read metadata
    let mut meta_buf = vec![0u8; header.metadata_len as usize];
    (&mut file).take(MAX_META).read_exact(&mut meta_buf)?;
    let metadata: VornMetadata = bincode::deserialize(&meta_buf)?;

    // Read payload (rest of the file)
    let mut payload = Vec::new();
    file.take(MAX_PAYLOAD + 1).read_to_end(&mut payload)?;
    if payload.len() as u64 > MAX_PAYLOAD {
        return Err(FormatError::TooLarge {
            what: "payload",
            size: payload.len() as u64,
            limit: MAX_PAYLOAD,
        });
    }

    let world: World = bincode::deserialize(&payload)?;
    Ok((world, metadata))
}

/// Loads only the metadata of a `.vorn` (without deserializing the full World).
pub fn load_metadata(path: impl AsRef<Path>) -> Result<VornMetadata, FormatError> {
    let mut file = std::fs::File::open(path.as_ref())?;

    let mut header_buf = [0u8; 16];
    file.read_exact(&mut header_buf)?;
    let header = VornHeader::decode(&header_buf)?;
    if header.metadata_len as u64 > MAX_META {
        return Err(FormatError::TooLarge {
            what: "metadata",
            size: header.metadata_len as u64,
            limit: MAX_META,
        });
    }

    let mut meta_buf = vec![0u8; header.metadata_len as usize];
    (&mut file).take(MAX_META).read_exact(&mut meta_buf)?;
    let metadata: VornMetadata = bincode::deserialize(&meta_buf)?;
    Ok(metadata)
}
