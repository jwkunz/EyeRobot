//! Writing results (requirements IO-2, IO-5, IO-8). PNG and JPEG are written as
//! rows arrive; WebP needs the whole picture in memory.
use std::{
    borrow::Cow,
    cell::RefCell,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Seek, Write},
    path::Path,
};

use crate::{
    edit::{self, Edits},
    metadata,
    rows::{OnWhite, Rows},
    Error, Result,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Webp,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpeg => "jpg",
            Format::Webp => "webp",
        }
    }

    /// From a file extension or a format name, in any case.
    pub fn from_extension(text: &str) -> Option<Format> {
        match text.to_ascii_lowercase().as_str() {
            "png" => Some(Format::Png),
            "jpg" | "jpeg" => Some(Format::Jpeg),
            "webp" => Some(Format::Webp),
            _ => None,
        }
    }

    pub fn from_path(path: &Path) -> Option<Format> {
        Format::from_extension(path.extension()?.to_str()?)
    }

    pub(crate) fn from_image_format(format: image::ImageFormat) -> Option<Format> {
        match format {
            image::ImageFormat::Png => Some(Format::Png),
            image::ImageFormat::Jpeg => Some(Format::Jpeg),
            image::ImageFormat::WebP => Some(Format::Webp),
            _ => None,
        }
    }

    /// The longest side the format can hold.
    pub fn max_side(self) -> usize {
        match self {
            Format::Png => i32::MAX as usize,
            Format::Jpeg => 65_535,
            Format::Webp => 16_383,
        }
    }

    pub fn has_transparency(self) -> bool {
        self != Format::Jpeg
    }
}

/// The rows of a PNG this module wrote, read back one at a time.
struct PngRows<R: BufRead + Seek> {
    reader: png::Reader<R>,
    row: Vec<u8>,
}

impl<R: BufRead + Seek> Rows for PngRows<R> {
    fn width(&self) -> usize {
        self.reader.info().width as usize
    }
    fn height(&self) -> usize {
        self.reader.info().height as usize
    }
    fn channels(&self) -> usize {
        self.reader.info().color_type.samples()
    }
    fn next_row(&mut self) -> Result<&[u8]> {
        let row = self
            .reader
            .next_row()
            .map_err(|e| Error::Read(e.to_string()))?
            .ok_or_else(|| Error::Read("the picture ends too soon".into()))?;
        self.row.clear();
        self.row.extend_from_slice(row.data());
        Ok(&self.row)
    }
}

/// A result this module saved as PNG: its rows, and the metadata it carries.
pub struct Saved {
    pub rows: Box<dyn Rows>,
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
}

/// Opens such a result to be read row by row.
pub fn reopen(png_result: &Path) -> Result<Saved> {
    let failed = |e: &dyn std::fmt::Display| Error::Read(format!("{}: {e}", png_result.display()));
    let file = File::open(png_result).map_err(|e| failed(&e))?;
    let reader = png::Decoder::new(BufReader::new(file))
        .read_info()
        .map_err(|e| failed(&e))?;
    let info = reader.info();
    let rgb = matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba);
    if !rgb || info.bit_depth != png::BitDepth::Eight || info.interlaced {
        return Err(failed(&"not a picture EyeRobot saved"));
    }
    let exif = info.exif_metadata.as_deref().map(<[u8]>::to_vec);
    let icc = info.icc_profile.as_deref().map(<[u8]>::to_vec);
    let rows = Box::new(PngRows {
        reader,
        row: Vec::new(),
    });
    Ok(Saved { rows, exif, icc })
}

/// Saves a result that was kept as PNG in another format, with `edits` applied
/// and its metadata, without holding the whole picture in memory (except for
/// WebP, or to turn it). Steps in between stay lossless, so quality is lost only
/// once, here.
pub fn convert(
    png_result: &Path,
    edits: &Edits,
    format: Format,
    quality: u8,
    out: &mut dyn Write,
) -> Result<()> {
    let saved = reopen(png_result)?;
    let mut rows = edit::apply(saved.rows, edits)?;
    // The size may have changed since the metadata was written.
    let exif = saved
        .exif
        .and_then(|raw| metadata::clean_exif(&raw, rows.width() as u32, rows.height() as u32));
    let extras = Extras {
        exif: exif.as_deref(),
        icc: saved.icc.as_deref(),
    };
    if rows.channels() == 4 && !format.has_transparency() {
        write(&mut OnWhite::new(rows), format, quality, extras, out)
    } else {
        write(&mut *rows, format, quality, extras, out)
    }
}

/// Used by the lossy formats; PNG ignores it.
pub fn default_quality(format: Format) -> u8 {
    match format {
        Format::Webp => 90,
        _ => 92,
    }
}

pub struct Extras<'a> {
    /// EXIF already cleaned by [`crate::metadata::clean_exif`].
    pub exif: Option<&'a [u8]>,
    pub icc: Option<&'a [u8]>,
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Write(error.to_string())
}

/// Encodes all of `source` into `out`. Rows must be RGB or RGBA, and JPEG takes
/// RGB only.
pub fn write(
    source: &mut dyn Rows,
    format: Format,
    quality: u8,
    extras: Extras,
    out: &mut dyn Write,
) -> Result<()> {
    let mut out = BufWriter::new(out);
    match format {
        Format::Png => png(source, extras, &mut out)?,
        Format::Jpeg => jpeg(source, quality, extras, &mut out)?,
        Format::Webp => webp(source, quality, extras, &mut out)?,
    }
    out.flush().map_err(failed)
}

fn png(source: &mut dyn Rows, extras: Extras, out: &mut dyn Write) -> Result<()> {
    let mut info = png::Info::with_size(source.width() as u32, source.height() as u32);
    info.color_type = match source.channels() {
        4 => png::ColorType::Rgba,
        _ => png::ColorType::Rgb,
    };
    info.bit_depth = png::BitDepth::Eight;
    info.exif_metadata = extras.exif.map(|b| Cow::Owned(b.to_vec()));
    info.icc_profile = extras.icc.map(|b| Cow::Owned(b.to_vec()));
    let mut encoder = png::Encoder::with_info(out, info).map_err(failed)?;
    // Results are huge, so favour speed over the last few percent of size.
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(failed)?;
    let mut stream = writer.stream_writer().map_err(failed)?;
    for _ in 0..source.height() {
        stream.write_all(source.next_row()?).map_err(failed)?;
    }
    stream.finish().map_err(failed)?;
    writer.finish().map_err(failed)
}

/// Feeds the JPEG encoder, which asks for rows by number, from the top down,
/// repeating the last one to fill its final block.
struct JpegRows<'a> {
    width: u16,
    height: u16,
    state: RefCell<JpegState<'a>>,
}

struct JpegState<'a> {
    source: &'a mut dyn Rows,
    read: usize,
    row: Vec<u8>,
    /// The encoder cannot be interrupted, so a failure is kept for afterwards.
    error: Option<Error>,
}

impl jpeg_encoder::ImageBuffer for &JpegRows<'_> {
    fn get_jpeg_color_type(&self) -> jpeg_encoder::JpegColorType {
        jpeg_encoder::JpegColorType::Ycbcr
    }
    fn width(&self) -> u16 {
        self.width
    }
    fn height(&self) -> u16 {
        self.height
    }
    fn fill_buffers(&self, y: u16, buffers: &mut [Vec<u8>; 4]) {
        let mut state = self.state.borrow_mut();
        while state.error.is_none() && state.read <= usize::from(y) {
            let JpegState {
                source, row, error, ..
            } = &mut *state;
            match source.next_row() {
                Ok(next) => row.copy_from_slice(next),
                Err(why) => *error = Some(why),
            }
            state.read += 1;
        }
        for pixel in state.row.as_chunks::<3>().0 {
            let (y, cb, cr) = jpeg_encoder::rgb_to_ycbcr(pixel[0], pixel[1], pixel[2]);
            buffers[0].push(y);
            buffers[1].push(cb);
            buffers[2].push(cr);
        }
    }
}

fn jpeg(source: &mut dyn Rows, quality: u8, extras: Extras, out: &mut dyn Write) -> Result<()> {
    assert_eq!(source.channels(), 3, "JPEG has no transparency");
    let mut encoder = jpeg_encoder::Encoder::new(out, quality);
    if let Some(exif) = extras.exif {
        encoder.add_exif_metadata(exif).map_err(failed)?;
    }
    if let Some(icc) = extras.icc {
        encoder.add_icc_profile(icc).map_err(failed)?;
    }
    let too_big = |_| Error::TooLarge("the result is too large for JPEG".into());
    let rows = JpegRows {
        width: u16::try_from(source.width()).map_err(too_big)?,
        height: u16::try_from(source.height()).map_err(too_big)?,
        state: RefCell::new(JpegState {
            row: vec![0; source.width() * 3],
            source,
            read: 0,
            error: None,
        }),
    };
    let encoded = encoder.encode_image(&rows);
    if let Some(error) = rows.state.into_inner().error {
        return Err(error);
    }
    encoded.map_err(failed)
}

fn webp(source: &mut dyn Rows, quality: u8, extras: Extras, out: &mut dyn Write) -> Result<()> {
    let (w, h, channels) = (source.width(), source.height(), source.channels());
    let mut pixels = Vec::with_capacity(w * h * channels);
    for _ in 0..h {
        pixels.extend_from_slice(source.next_row()?);
    }
    let encoder = match channels {
        4 => webp::Encoder::from_rgba(&pixels, w as u32, h as u32),
        _ => webp::Encoder::from_rgb(&pixels, w as u32, h as u32),
    };
    let encoded = encoder
        .encode_simple(false, f32::from(quality))
        .map_err(|e| Error::Write(format!("WebP: {e:?}")))?;
    let file = with_webp_metadata(&encoded, w as u32, h as u32, channels == 4, extras)?;
    out.write_all(&file).map_err(failed)
}

/// Rewraps an encoded WebP in the extended container, which has room for a color
/// profile and EXIF. See the WebP RIFF container specification.
fn with_webp_metadata(
    file: &[u8],
    width: u32,
    height: u32,
    alpha: bool,
    extras: Extras,
) -> Result<Vec<u8>> {
    if extras.exif.is_none() && extras.icc.is_none() {
        return Ok(file.to_vec());
    }
    let bad = || Error::Write("the WebP encoder produced an unexpected file".into());
    if file.len() < 12 || &file[..4] != b"RIFF" || &file[8..12] != b"WEBP" {
        return Err(bad());
    }
    // The image chunks, without any extended header the encoder wrote itself.
    let mut images = Vec::new();
    let mut at = 12;
    while at + 8 <= file.len() {
        let size = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
        let end = at + 8 + size + (size & 1);
        let chunk = file.get(at..end.min(file.len())).ok_or_else(bad)?;
        if &chunk[..4] != b"VP8X" {
            images.extend_from_slice(chunk);
        }
        at = end;
    }

    fn chunk(body: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
        body.extend_from_slice(name);
        body.extend_from_slice(&(data.len() as u32).to_le_bytes());
        body.extend_from_slice(data);
        if data.len() % 2 == 1 {
            body.push(0);
        }
    }

    let mut header = [0u8; 10];
    header[0] = u8::from(extras.icc.is_some()) << 5
        | u8::from(alpha) << 4
        | u8::from(extras.exif.is_some()) << 3;
    header[4..7].copy_from_slice(&(width - 1).to_le_bytes()[..3]);
    header[7..10].copy_from_slice(&(height - 1).to_le_bytes()[..3]);

    let mut body = b"WEBP".to_vec();
    chunk(&mut body, b"VP8X", &header);
    if let Some(icc) = extras.icc {
        chunk(&mut body, b"ICCP", icc);
    }
    body.extend_from_slice(&images);
    if let Some(exif) = extras.exif {
        chunk(&mut body, b"EXIF", exif);
    }
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}
