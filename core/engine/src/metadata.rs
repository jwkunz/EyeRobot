//! What travels from the original into the result.
//!
//! Only two things do: camera details (EXIF) rebuilt from a list of known tags,
//! and the color profile. Location data therefore has no way through
//! (requirement IO-10): the EXIF GPS block is not copied, and neither are XMP,
//! IPTC, text chunks, thumbnails or maker notes, any of which may hold it.
use std::io::Cursor;

use exif::{experimental::Writer, Context, Field, In, Tag, Value};

/// EXIF's size limit inside a JPEG segment.
const MAX_EXIF: usize = 65_000;

/// Tags that must not be copied.
fn is_dropped(tag: Tag) -> bool {
    // Kept in the main directory but really containers of other metadata.
    const XMP: u16 = 700;
    const IPTC: u16 = 33723;
    const PHOTOSHOP: u16 = 34377;
    match tag.context() {
        Context::Tiff => {
            matches!(tag.number(), XMP | IPTC | PHOTOSHOP)
                // The pixels are rotated and resized, so these would be wrong.
                || matches!(
                    tag,
                    Tag::Orientation
                        | Tag::ImageWidth
                        | Tag::ImageLength
                        | Tag::StripOffsets
                        | Tag::StripByteCounts
                        | Tag::TileOffsets
                        | Tag::TileByteCounts
                        | Tag::JPEGInterchangeFormat
                        | Tag::JPEGInterchangeFormatLength
                )
        }
        // Maker notes are private to each camera maker and may hold anything.
        Context::Exif => matches!(tag, Tag::MakerNote),
        Context::Interop => false,
        // GPS, and anything the library may add later.
        _ => true,
    }
}

/// Rebuilds raw EXIF (TIFF) data for a result of the given size. Returns `None`
/// if there is nothing worth keeping or the original cannot be understood.
pub fn clean_exif(raw: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let parsed = exif::Reader::new().read_raw(raw.to_vec()).ok()?;
    let size = |tag: Tag| match tag {
        Tag::PixelXDimension => Some(width),
        Tag::PixelYDimension => Some(height),
        _ => None,
    };
    let fields: Vec<Field> = parsed
        .fields()
        .filter(|f| f.ifd_num == In::PRIMARY)
        // Tags without a description are unknown ones: leave them behind.
        .filter(|f| f.tag.description().is_some() && !is_dropped(f.tag))
        .filter(|f| !matches!(f.value, Value::Unknown(..)))
        .map(|f| Field {
            tag: f.tag,
            ifd_num: In::PRIMARY,
            value: size(f.tag).map_or_else(|| f.value.clone(), |n| Value::Long(vec![n])),
        })
        .collect();
    if fields.is_empty() {
        return None;
    }
    let mut writer = Writer::new();
    fields.iter().for_each(|f| writer.push_field(f));
    let mut out = Cursor::new(Vec::new());
    writer.write(&mut out, parsed.little_endian()).ok()?;
    Some(out.into_inner()).filter(|bytes| bytes.len() <= MAX_EXIF)
}

/// A color profile is only valid for the kind of pixels it describes. Results
/// are always RGB, so gray and CMYK profiles are left behind.
pub fn rgb_profile(icc: Vec<u8>) -> Option<Vec<u8>> {
    (icc.get(16..20) == Some(b"RGB ")).then_some(icc)
}
