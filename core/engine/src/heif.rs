//! The little that EyeRobot reads from HEIC pictures itself (requirement IO-9).
//!
//! The pixels are decoded by the system, on Android. The system's decoder drops
//! the camera details, so they are taken from the file here and carried over to
//! the decoded picture, without the location (IO-4, IO-10).
use crate::metadata;

/// The kinds of still picture, as a file declares them at its start.
const BRANDS: [&[u8]; 8] = [
    b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1",
];

pub fn is_heif(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp") && bytes.get(8..12).is_some_and(|b| BRANDS.contains(&b))
}

/// Reads big-endian numbers off the front of a slice, giving up at its end.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    /// A number `size` bytes long; zero bytes stand for zero.
    fn number(&mut self, size: usize) -> Option<u64> {
        if size > 8 {
            return None;
        }
        Some(
            self.take(size)?
                .iter()
                .fold(0, |n, &b| n << 8 | u64::from(b)),
        )
    }

    /// The next box: its four-letter name and what it holds.
    fn next_box(&mut self) -> Option<(&'a [u8], &'a [u8])> {
        let size = self.number(4)?;
        let name = self.take(4)?;
        let body = match size {
            // To the end of what contains it.
            0 => self.0.len(),
            1 => usize::try_from(self.number(8)?.checked_sub(16)?).ok()?,
            _ => usize::try_from(size.checked_sub(8)?).ok()?,
        };
        Some((name, self.take(body)?))
    }
}

/// What the first box of this name in `data` holds.
fn find<'a>(data: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let mut reader = Reader(data);
    while let Some((found, body)) = reader.next_box() {
        if found == name {
            return Some(body);
        }
    }
    None
}

/// The number of the item that holds the EXIF data, from the item list.
fn exif_item(iinf: &[u8]) -> Option<u64> {
    let mut reader = Reader(iinf);
    let version = reader.number(1)?;
    reader.take(3)?;
    reader.take(if version == 0 { 2 } else { 4 })?; // how many follow
    while let Some((name, body)) = reader.next_box() {
        let mut entry = Reader(body);
        let version = entry.number(1)?;
        entry.take(3)?;
        if name != b"infe" || version < 2 {
            continue;
        }
        let id = entry.number(if version == 2 { 2 } else { 4 })?;
        entry.take(2)?; // protection
        if entry.take(4)? == b"Exif" {
            return Some(id);
        }
    }
    None
}

/// The contents of item `wanted`, put together from where the item locations
/// say its pieces are: in the file, or in the `idat` box.
fn item(file: &[u8], idat: Option<&[u8]>, iloc: &[u8], wanted: u64) -> Option<Vec<u8>> {
    let mut reader = Reader(iloc);
    let version = reader.number(1)?;
    reader.take(3)?;
    let sizes = reader.number(2)?;
    let size = |shift: u32| (sizes >> shift) as usize & 0xf;
    let (offset_size, length_size, base_size) = (size(12), size(8), size(4));
    let index_size = if version == 0 { 0 } else { size(0) };
    let id_size = if version < 2 { 2 } else { 4 };
    let count = reader.number(id_size)?;
    for _ in 0..count {
        let id = reader.number(id_size)?;
        let method = if version == 0 {
            0
        } else {
            reader.number(2)? & 0xf
        };
        reader.take(2)?; // which file: this one
        let base = reader.number(base_size)?;
        let extents = reader.number(2)?;
        let mut data = Vec::new();
        for _ in 0..extents {
            reader.take(index_size)?;
            let offset = reader.number(offset_size)?;
            let length = reader.number(length_size)?;
            if id != wanted {
                continue;
            }
            let source = match method {
                0 => file,
                1 => idat?,
                _ => return None,
            };
            let start = usize::try_from(base.checked_add(offset)?).ok()?;
            let length = usize::try_from(length).ok()?;
            let piece = source.get(start..start.checked_add(length)?)?;
            // A damaged file must not make this grow without end.
            if data.len() + piece.len() > source.len() {
                return None;
            }
            data.extend_from_slice(piece);
        }
        if id == wanted {
            return Some(data);
        }
    }
    None
}

/// The raw EXIF (TIFF) data of a HEIC file, if it has any. It may include the
/// location.
pub fn exif(file: &[u8]) -> Option<Vec<u8>> {
    // The `meta` box begins with a version and flags.
    let meta = find(file, b"meta")?.get(4..)?;
    let wanted = exif_item(find(meta, b"iinf")?)?;
    let data = item(file, find(meta, b"idat"), find(meta, b"iloc")?, wanted)?;
    // The item starts by saying how far on the TIFF header is.
    let mut reader = Reader(&data);
    let skip = usize::try_from(reader.number(4)?).ok()?;
    reader.take(skip)?;
    Some(reader.0.to_vec()).filter(|tiff| !tiff.is_empty())
}

/// Gives `png`, decoded from the HEIC file `heic`, that file's camera details,
/// without location or orientation. The picture is returned unchanged if there
/// are none, or either file is not understood.
pub fn carry_exif(heic: &[u8], mut png: Vec<u8>) -> Vec<u8> {
    // A PNG starts with its signature and then the header chunk, which holds the
    // width and height. New chunks may follow it.
    const AFTER_HEADER: usize = 8 + 4 + 4 + 13 + 4;
    let number = |at: usize| {
        png.get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_be_bytes)
    };
    let (Some(width), Some(height)) = (number(16), number(20)) else {
        return png;
    };
    if png.len() < AFTER_HEADER || png.get(12..16) != Some(b"IHDR") {
        return png;
    }
    let Some(clean) = exif(heic).and_then(|raw| metadata::clean_exif(&raw, width, height)) else {
        return png;
    };
    let mut chunk = Vec::with_capacity(clean.len() + 12);
    chunk.extend((clean.len() as u32).to_be_bytes());
    chunk.extend(b"eXIf");
    chunk.extend(&clean);
    let check = crc32fast::hash(&chunk[4..]);
    chunk.extend(check.to_be_bytes());
    png.splice(AFTER_HEADER..AFTER_HEADER, chunk);
    png
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode, encode, rows::Buffer};
    use exif::{experimental::Writer, Field, In, Rational, Tag, Value};
    use std::io::Cursor;

    fn boxed(name: &[u8], body: &[u8]) -> Vec<u8> {
        let mut out = (body.len() as u32 + 8).to_be_bytes().to_vec();
        out.extend(name);
        out.extend(body);
        out
    }

    fn camera() -> Vec<u8> {
        let field = |tag, value| Field {
            tag,
            ifd_num: In::PRIMARY,
            value,
        };
        let fields = [
            field(Tag::Make, Value::Ascii(vec![b"TestMake".to_vec()])),
            field(Tag::Orientation, Value::Short(vec![6])),
            field(
                Tag::GPSLatitude,
                Value::Rational(vec![Rational { num: 1, denom: 1 }]),
            ),
        ];
        let mut writer = Writer::new();
        fields.iter().for_each(|f| writer.push_field(f));
        let mut out = Cursor::new(Vec::new());
        writer.write(&mut out, false).unwrap();
        out.into_inner()
    }

    /// The parts of a HEIC file that matter here, laid out as phones do: the item
    /// list and locations in `meta`, the EXIF data after it or in `idat`.
    fn heic(exif: &[u8], in_idat: bool) -> Vec<u8> {
        let mut payload = 6u32.to_be_bytes().to_vec();
        payload.extend(b"Exif\0\0");
        payload.extend(exif);

        let entry = |id: u16, kind: &[u8]| {
            let mut body = vec![2, 0, 0, 0];
            body.extend(id.to_be_bytes());
            body.extend([0, 0]);
            body.extend(kind);
            body.push(0);
            boxed(b"infe", &body)
        };
        let mut iinf = vec![0, 0, 0, 0, 0, 2];
        iinf.extend(entry(1, b"hvc1"));
        iinf.extend(entry(2, b"Exif"));
        // Version 1, with 4-byte offsets and lengths, two items.
        let iloc = |offset: u32| {
            let mut body = vec![1, 0, 0, 0, 0x44, 0x00, 0, 2];
            for (id, method, at, length) in [
                (1u16, 0u16, 0u32, 4u32),
                (2, u16::from(in_idat), offset, payload.len() as u32),
            ] {
                body.extend(id.to_be_bytes());
                body.extend(method.to_be_bytes());
                body.extend([0, 0, 0, 1]);
                body.extend(at.to_be_bytes());
                body.extend(length.to_be_bytes());
            }
            boxed(b"iloc", &body)
        };
        let build = |offset| {
            let mut meta = vec![0, 0, 0, 0];
            meta.extend(boxed(b"iinf", &iinf));
            meta.extend(iloc(offset));
            if in_idat {
                meta.extend(boxed(b"idat", &payload));
            }
            let mut file = boxed(b"ftyp", b"heic\0\0\0\0mif1heic");
            file.extend(boxed(b"meta", &meta));
            file
        };
        if in_idat {
            return build(0);
        }
        // The data follows, in its own box, whose header is 8 bytes.
        let start = build(0).len() as u32 + 8;
        let mut file = build(start);
        file.extend(boxed(b"mdat", &payload));
        file
    }

    #[test]
    fn exif_is_found_in_the_file_and_in_idat() {
        for in_idat in [false, true] {
            let file = heic(&camera(), in_idat);
            assert!(is_heif(&file));
            assert_eq!(exif(&file), Some(camera()), "in idat: {in_idat}");
        }
    }

    #[test]
    fn damaged_files_are_survived() {
        let file = heic(&camera(), false);
        for end in 0..file.len() {
            // Cut short anywhere: no data, or not all of it, but no crash.
            assert_ne!(exif(&file[..end]), Some(camera()));
        }
        for at in 0..file.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut wrong = file.clone();
                wrong[at] = value;
                let _ = exif(&wrong);
            }
        }
        assert!(!is_heif(b"\x89PNG\r\n\x1a\n"));
        assert!(!is_heif(&boxed(b"ftyp", b"isom")));
    }

    #[test]
    fn camera_details_reach_the_picture_without_place_or_turn() {
        let mut png = Vec::new();
        let mut rows = Buffer::new(3, 2, 3, vec![9; 18]);
        let none = encode::Extras {
            exif: None,
            icc: None,
        };
        encode::write(&mut rows, encode::Format::Png, 100, none, &mut png).unwrap();

        let carried = carry_exif(&heic(&camera(), false), png.clone());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        std::fs::write(&path, &carried).unwrap();
        let picture = decode::load(&path).unwrap();
        // Not turned: the system's decoder has done that already.
        assert_eq!((picture.rgb.width, picture.rgb.height), (3, 2));
        let read = exif::Reader::new().read_raw(picture.exif.unwrap()).unwrap();
        assert!(read.get_field(Tag::Make, In::PRIMARY).is_some());
        assert!(read.get_field(Tag::Orientation, In::PRIMARY).is_none());
        assert!(read.get_field(Tag::GPSLatitude, In::PRIMARY).is_none());
        // Nothing to carry leaves the picture as it was.
        assert_eq!(carry_exif(b"junk", png.clone()), png);
    }
}
