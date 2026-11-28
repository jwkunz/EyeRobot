//! Reading pictures (requirements IO-1, IO-4, IO-5).
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader, Limits};

use crate::{
    edit::{self, Edits},
    encode::Format,
    rows::{self, Buffer, Rows, Tap, Thumbnail},
    Error, Result, Rgb,
};

/// The largest input accepted, in pixels. At 4× this is already 1.6 gigapixels.
pub const MAX_PIXELS: u64 = 100_000_000;

/// A picture as read from a file, already turned the right way up.
pub struct Picture {
    pub rgb: Rgb,
    /// One byte per pixel; absent if the picture is opaque.
    pub alpha: Option<Vec<u8>>,
    /// Raw EXIF as found, which may include location. Pass it through
    /// [`crate::metadata::clean_exif`] before writing it anywhere.
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
    pub format: Format,
}

impl Picture {
    /// RGB, or RGBA if the picture has transparency.
    fn rows(&self) -> Result<Box<dyn Rows + '_>> {
        let (w, h) = (self.rgb.width, self.rgb.height);
        let channels = if self.alpha.is_some() { 4 } else { 3 };
        let mut data = Vec::with_capacity(w * h * channels);
        match &self.alpha {
            None => data.extend_from_slice(&self.rgb.data),
            Some(alpha) => {
                for (rgb, a) in self.rgb.data.as_chunks::<3>().0.iter().zip(alpha) {
                    data.extend_from_slice(rgb);
                    data.push(*a);
                }
            }
        }
        Ok(Box::new(Buffer::new(w, h, channels, data)))
    }

    /// Applies `edits` to the pixels.
    pub fn edit(&mut self, edits: &Edits) -> Result<()> {
        let mut rows = edit::apply(self.rows()?, edits)?;
        let (width, height, channels) = (rows.width(), rows.height(), rows.channels());
        let data = rows::collect(&mut rows)?;
        drop(rows);
        if channels == 4 {
            self.alpha = Some(data.iter().skip(3).step_by(4).copied().collect());
            self.rgb.data = data
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
        } else {
            self.rgb.data = data;
        }
        (self.rgb.width, self.rgb.height) = (width, height);
        Ok(())
    }

    /// Keeps only a `width` × `height` rectangle whose top left corner is at
    /// (`left`, `top`). It must lie inside the picture.
    pub fn cut(&mut self, left: usize, top: usize, width: usize, height: usize) {
        let full = self.rgb.width;
        assert!(left + width <= full && top + height <= self.rgb.height);
        let keep = |data: &[u8], channels: usize| -> Vec<u8> {
            data.chunks_exact(full * channels)
                .skip(top)
                .take(height)
                .flat_map(|row| &row[left * channels..(left + width) * channels])
                .copied()
                .collect()
        };
        self.rgb.data = keep(&self.rgb.data, 3);
        self.alpha = self.alpha.as_deref().map(|alpha| keep(alpha, 1));
        (self.rgb.width, self.rgb.height) = (width, height);
    }

    /// A copy no longer than `limit` on either side, for the screen.
    pub fn thumbnail(&self, limit: usize) -> Result<Thumbnail> {
        let mut small = Thumbnail::default();
        rows::collect(&mut Tap::new(self.rows()?, limit, &mut small))?;
        Ok(small)
    }
}

pub fn load(path: &Path) -> Result<Picture> {
    let failed = |e: &dyn std::fmt::Display| Error::Read(format!("{}: {e}", path.display()));
    let mut reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|e| failed(&e))?;
    // Judge the format by the contents, not the file name.
    let format = reader
        .format()
        .and_then(Format::from_image_format)
        .ok_or_else(|| failed(&"it is not a PNG, JPEG or WebP picture"))?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 8);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| failed(&e))?;

    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Error::TooLarge(format!(
            "{} is {w}×{h}; the largest picture EyeRobot takes is {} megapixels",
            path.display(),
            MAX_PIXELS / 1_000_000
        )));
    }
    // Damaged metadata is no reason to refuse a picture.
    let orientation = decoder.orientation().ok();
    let exif = decoder.exif_metadata().ok().flatten();
    let icc = decoder.icc_profile().ok().flatten();
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| failed(&e))?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }

    let (width, height) = (image.width() as usize, image.height() as usize);
    let (data, alpha) = if image.color().has_alpha() {
        let rgba = image.into_rgba8().into_raw();
        let alpha: Vec<u8> = rgba.iter().skip(3).step_by(4).copied().collect();
        let mut data = Vec::with_capacity(width * height * 3);
        rgba.as_chunks::<4>()
            .0
            .iter()
            .for_each(|p| data.extend_from_slice(&p[..3]));
        (data, alpha.iter().any(|&a| a != 255).then_some(alpha))
    } else {
        (image.into_rgb8().into_raw(), None)
    };

    Ok(Picture {
        rgb: Rgb {
            width,
            height,
            data,
        },
        alpha,
        exif,
        icc,
        format,
    })
}
