//! Whole jobs, file to file: what the requirements promise about the results.
//! Everything runs on the CPU.
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use exif::{experimental::Writer, Field, In, Rational, Tag, Value};
use eyerobot_engine::{
    bench,
    device::{Preference, State},
    edit::{Crop, Edits, Filter},
    encode::{self, Extras, Format},
    job::{self, Event, Outcome, Settings},
    rows::Buffer,
    Error, Result,
};
use image::{ImageDecoder, ImageReader};

const FORMATS: [Format; 3] = [Format::Png, Format::Jpeg, Format::Webp];
/// A recognisable number to search for: it stands for a latitude.
const SECRET: u32 = 0x4C41_5421;

/// EXIF as a phone would write it: camera, rotation and where it was taken.
fn exif_bytes(orientation: u16) -> Vec<u8> {
    let field = |tag, value| Field {
        tag,
        ifd_num: In::PRIMARY,
        value,
    };
    let text = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
    let place = || {
        Value::Rational(vec![Rational {
            num: SECRET,
            denom: 1,
        }])
    };
    let fields = [
        field(Tag::Make, text("TestMake")),
        field(Tag::Orientation, Value::Short(vec![orientation])),
        field(Tag::DateTimeOriginal, text("2026:11:28 12:00:00")),
        field(Tag::PixelXDimension, Value::Long(vec![1])),
        field(
            Tag::MakerNote,
            Value::Undefined(SECRET.to_be_bytes().repeat(4), 0),
        ),
        field(Tag::GPSLatitudeRef, text("N")),
        field(Tag::GPSLatitude, place()),
        field(Tag::GPSLongitude, place()),
    ];
    let mut writer = Writer::new();
    fields.iter().for_each(|f| writer.push_field(f));
    let mut out = Cursor::new(Vec::new());
    writer.write(&mut out, false).unwrap();
    out.into_inner()
}

fn profile() -> Vec<u8> {
    let mut icc = vec![7u8; 200];
    icc[16..20].copy_from_slice(b"RGB ");
    icc
}

/// Writes a test input. `alpha` makes the left half transparent.
fn input(
    path: &Path,
    format: Format,
    (width, height): (usize, usize),
    alpha: bool,
    exif: Option<&[u8]>,
    icc: Option<&[u8]>,
) {
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            data.extend([(x * 7) as u8, (y * 11) as u8, 128]);
            if alpha {
                data.push(if x < width / 2 { 0 } else { 255 });
            }
        }
    }
    let channels = if alpha { 4 } else { 3 };
    let mut rows = Buffer::new(width, height, channels, data);
    let mut file = fs::File::create(path).unwrap();
    encode::write(&mut rows, format, 95, Extras { exif, icc }, &mut file).unwrap();
}

fn settings(out: &Path) -> Settings {
    Settings {
        device: Preference::Cpu,
        out_dir: Some(out.to_owned()),
        ..Settings::default()
    }
}

fn run(path: &Path, settings: &Settings) -> Result<Outcome> {
    job::enhance_file(
        path,
        settings,
        &mut State::in_memory(),
        &AtomicBool::new(false),
        &mut |_| {},
    )
}

struct Read {
    size: (u32, u32),
    exif: Option<Vec<u8>>,
    icc: Option<Vec<u8>>,
    pixels: image::DynamicImage,
}

fn read(path: &Path) -> Read {
    let mut decoder = ImageReader::open(path)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap();
    Read {
        size: decoder.dimensions(),
        exif: decoder.exif_metadata().unwrap(),
        icc: decoder.icc_profile().unwrap(),
        pixels: image::DynamicImage::from_decoder(decoder).unwrap(),
    }
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// IO-4, IO-5 and IO-10, for every pair of input and output format.
#[test]
fn camera_details_and_profile_survive_but_location_never_does() {
    let dir = tempfile::tempdir().unwrap();
    for from in FORMATS {
        let source = dir.path().join(format!("in.{}", from.extension()));
        input(
            &source,
            from,
            (24, 16),
            false,
            Some(&exif_bytes(6)),
            Some(&profile()),
        );
        assert!(contains(&fs::read(&source).unwrap(), &SECRET.to_be_bytes()));

        for to in FORMATS {
            let out = tempfile::tempdir().unwrap();
            let mut chosen = settings(out.path());
            chosen.format = Some(to);
            let result = run(&source, &chosen).unwrap();
            let got = read(&result.output);
            let pair = format!("{from:?} to {to:?}");

            // Orientation 6 turns the picture a quarter, so the sides swap...
            assert_eq!(got.size, (64, 96), "{pair}");
            let raw = got.exif.expect(&pair);
            let exif = exif::Reader::new().read_raw(raw).expect(&pair);
            // ...and must not be turned again by whoever opens the result.
            assert!(
                exif.get_field(Tag::Orientation, In::PRIMARY).is_none(),
                "{pair}"
            );
            let shown = |tag| {
                exif.get_field(tag, In::PRIMARY)
                    .map(|f| f.display_value().to_string())
            };
            assert_eq!(shown(Tag::Make).as_deref(), Some("\"TestMake\""), "{pair}");
            assert!(shown(Tag::DateTimeOriginal).is_some(), "{pair}");
            assert_eq!(shown(Tag::PixelXDimension).as_deref(), Some("64"), "{pair}");
            for tag in [
                Tag::GPSLatitude,
                Tag::GPSLongitude,
                Tag::GPSLatitudeRef,
                Tag::MakerNote,
            ] {
                assert!(shown(tag).is_none(), "{pair}: {tag} survived");
            }
            assert!(
                !contains(&fs::read(&result.output).unwrap(), &SECRET.to_be_bytes()),
                "{pair}: location bytes are still in the file"
            );
            assert_eq!(got.icc, Some(profile()), "{pair}");
        }
    }
}

#[test]
fn unreadable_metadata_is_dropped_rather_than_copied() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("in.png");
    input(
        &source,
        Format::Png,
        (8, 8),
        false,
        Some(b"not exif at all"),
        Some(b"short"),
    );
    let got = read(&run(&source, &settings(dir.path())).unwrap().output);
    assert_eq!((got.exif, got.icc), (None, None));
}

/// IO-7.
#[test]
fn nothing_is_ever_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("cat.png");
    input(&source, Format::Png, (8, 8), false, None, None);
    let original = fs::read(&source).unwrap();
    fs::write(dir.path().join("cat-eyerobot-4x.png"), b"precious").unwrap();

    let names: Vec<PathBuf> = (0..2)
        .map(|_| run(&source, &settings(dir.path())).unwrap().output)
        .collect();
    assert_eq!(names[0], dir.path().join("cat-eyerobot-4x-2.png"));
    assert_eq!(names[1], dir.path().join("cat-eyerobot-4x-3.png"));
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(
        fs::read(dir.path().join("cat-eyerobot-4x.png")).unwrap(),
        b"precious"
    );
    // And no unfinished files remain.
    assert_eq!(files_in(dir.path()).len(), 4);
}

/// E-7.
#[test]
fn cancelling_stops_before_the_next_tile_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("in.png");
    input(&source, Format::Png, (96, 96), false, None, None);
    for format in FORMATS {
        let cancel = AtomicBool::new(false);
        let mut finished = 0;
        let mut chosen = settings(dir.path());
        chosen.format = Some(format);
        chosen.tile = Some(32);
        let result = job::enhance_file(
            &source,
            &chosen,
            &mut State::in_memory(),
            &cancel,
            &mut |event| {
                if let Event::Progress { done, total } = event {
                    assert_eq!(total, 9);
                    finished = done;
                    cancel.store(done == 2, Ordering::Relaxed);
                }
            },
        );
        assert!(
            matches!(result, Err(Error::Cancelled)),
            "{format:?}: {result:?}"
        );
        assert_eq!(finished, 2, "{format:?}");
        assert_eq!(files_in(dir.path()), ["in.png"], "{format:?}");
    }
}

/// IO-6.
#[test]
fn transparency_survives_where_the_format_allows() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("in.png");
    input(&source, Format::Png, (16, 12), true, None, None);
    for format in FORMATS {
        let mut chosen = settings(dir.path());
        chosen.format = Some(format);
        let mut notes = Vec::new();
        let result = job::enhance_file(
            &source,
            &chosen,
            &mut State::in_memory(),
            &AtomicBool::new(false),
            &mut |event| {
                if let Event::Warning(text) = event {
                    notes.push(text.to_owned());
                }
            },
        )
        .unwrap();
        let got = read(&result.output).pixels.into_rgba8();
        let (clear, solid) = (got.get_pixel(4, 24), got.get_pixel(60, 24));
        assert_eq!(solid[3], 255, "{format:?}");
        if format.has_transparency() {
            assert_eq!(clear[3], 0, "{format:?}");
            assert!(notes.is_empty(), "{notes:?}");
        } else {
            assert!(clear.0[..3].iter().all(|&c| c > 245), "{clear:?}");
            assert!(notes.iter().any(|n| n.contains("white")), "{notes:?}");
        }
    }
}

/// IO-3: every scale of every kind of model gives the right size and a picture
/// that still looks like the input.
#[test]
fn scales_that_need_resampling_have_the_right_size() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("in.png");
    let sample = bench::sample(40);
    image::RgbImage::from_raw(40, 40, sample.data)
        .unwrap()
        .save(&source)
        .unwrap();
    for scale in 2..=4 {
        let mut chosen = settings(dir.path());
        chosen.scale = scale;
        let result = run(&source, &chosen).unwrap();
        let got = read(&result.output);
        assert_eq!(got.size, (40 * scale as u32, 40 * scale as u32));
        let small = image::imageops::resize(
            &got.pixels.into_rgb8(),
            40,
            40,
            image::imageops::FilterType::Triangle,
        );
        let small = eyerobot_engine::Rgb {
            width: 40,
            height: 40,
            data: small.into_raw(),
        };
        let likeness = bench::psnr(&small, &bench::sample(40)).unwrap();
        assert!(likeness > 20.0, "{scale}×: {likeness:.1} dB");
    }
}

/// IO-8.
#[test]
fn a_result_too_big_for_webp_becomes_png_or_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("wide.webp");
    input(&source, Format::Webp, (4100, 2), false, None, None);

    let mut notes = Vec::new();
    let result = job::enhance_file(
        &source,
        &settings(dir.path()),
        &mut State::in_memory(),
        &AtomicBool::new(false),
        &mut |event| {
            if let Event::Warning(text) = event {
                notes.push(text.to_owned());
            }
        },
    )
    .unwrap();
    assert_eq!(result.output.extension().unwrap(), "png");
    assert!(notes.iter().any(|n| n.contains("PNG")), "{notes:?}");

    // Asked for by name, it is refused before any work.
    let mut chosen = settings(dir.path());
    chosen.format = Some(Format::Webp);
    assert!(matches!(run(&source, &chosen), Err(Error::TooLarge(_))));
}

#[test]
fn grey_and_sixteen_bit_pictures_work() {
    let dir = tempfile::tempdir().unwrap();
    let grey = dir.path().join("grey.png");
    image::GrayImage::from_pixel(8, 8, image::Luma([90]))
        .save(&grey)
        .unwrap();
    let deep = dir.path().join("deep.png");
    image::ImageBuffer::from_pixel(8, 8, image::Rgb([9000u16, 30000, 60000]))
        .save(&deep)
        .unwrap();
    for source in [grey, deep] {
        let got = read(&run(&source, &settings(dir.path())).unwrap().output);
        assert_eq!(got.size, (32, 32));
    }
}

#[test]
fn bad_input_and_bad_settings_are_errors() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("broken.png");
    fs::write(&source, b"nonsense").unwrap();
    assert!(matches!(
        run(&source, &settings(dir.path())),
        Err(Error::Read(_))
    ));
    assert!(matches!(
        run(&dir.path().join("missing.png"), &settings(dir.path())),
        Err(Error::Read(_))
    ));
    for broken in [
        Settings {
            scale: 5,
            ..Settings::default()
        },
        Settings {
            denoise: 1.5,
            ..Settings::default()
        },
        Settings {
            quality: Some(0),
            ..Settings::default()
        },
        Settings {
            tile: Some(8),
            ..Settings::default()
        },
    ] {
        assert!(matches!(run(&source, &broken), Err(Error::Invalid(_))));
    }
    assert_eq!(files_in(dir.path()), ["broken.png"]);
}

/// Repeating and shrinking work on lossless copies; converting at the end keeps
/// the metadata and is the only step that may lose anything.
#[test]
fn a_chain_of_steps_stays_lossless_until_converted() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("in.jpg");
    input(
        &source,
        Format::Jpeg,
        (24, 16),
        false,
        Some(&exif_bytes(1)),
        Some(&profile()),
    );
    let mut chosen = settings(dir.path());
    chosen.format = Some(Format::Png);
    chosen.scale = 2;

    let first = run(&source, &chosen).unwrap();
    let again = run(&first.output, &chosen).unwrap();
    assert_eq!((again.width, again.height), (96, 64));
    let small = job::shrink_file(&again.output, 2, dir.path(), Some(1000)).unwrap();
    assert_eq!((small.width, small.height), (48, 32));
    assert_eq!(
        small.preview.unwrap().data,
        read(&small.output).pixels.into_rgb8().into_raw()
    );

    for format in FORMATS {
        let path = dir.path().join(format!("final.{}", format.extension()));
        let mut file = fs::File::create(&path).unwrap();
        encode::convert(&small.output, &Edits::default(), format, 95, &mut file).unwrap();
        let got = read(&path);
        assert_eq!(got.size, (48, 32), "{format:?}");
        assert_eq!(got.icc, Some(profile()), "{format:?}");
        let exif = exif::Reader::new().read_raw(got.exif.unwrap()).unwrap();
        assert!(
            exif.get_field(Tag::Make, In::PRIMARY).is_some(),
            "{format:?}"
        );
        assert!(
            exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_none(),
            "{format:?}"
        );
        if format == Format::Png {
            assert_eq!(got.pixels, read(&small.output).pixels);
        }
    }
}

#[test]
fn a_picture_too_small_to_shrink_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("in.png");
    input(&source, Format::Png, (1, 8), false, None, None);
    assert!(matches!(
        job::shrink_file(&source, 2, dir.path(), None),
        Err(Error::Invalid(_))
    ));
}

/// Edits made before enhancing change what is enhanced; edits made afterwards
/// apply when saving or when made permanent.
#[test]
fn edits_work_before_and_after_enhancing() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("in.jpg");
    input(
        &source,
        Format::Jpeg,
        (40, 24),
        false,
        Some(&exif_bytes(1)),
        None,
    );
    let mut chosen = settings(dir.path());
    chosen.format = Some(Format::Png);
    chosen.scale = 2;
    chosen.edits = Edits {
        rotate: 1,
        crop: Some(Crop {
            x: 0.0,
            y: 0.0,
            width: 0.5,
            height: 0.5,
        }),
        ..Edits::default()
    };
    // 40×24 turned is 24×40; a quarter of it is 12×20; enhanced, 24×40.
    let enhanced = run(&source, &chosen).unwrap();
    assert_eq!((enhanced.width, enhanced.height), (24, 40));

    let after = Edits {
        rotate: 3,
        filter: Filter::Mono,
        sharpen: 0.5,
        ..Edits::default()
    };
    let applied = job::apply_file(&enhanced.output, &after, dir.path(), Some(500)).unwrap();
    assert_eq!((applied.width, applied.height), (40, 24));
    let saved = dir.path().join("final.jpg");
    let mut file = fs::File::create(&saved).unwrap();
    encode::convert(&enhanced.output, &after, Format::Jpeg, 95, &mut file).unwrap();
    for path in [applied.output, saved] {
        let got = read(&path);
        assert_eq!(got.size, (40, 24), "{path:?}");
        let pixel = got.pixels.into_rgb8().get_pixel(10, 10).0;
        assert!(pixel[0].abs_diff(pixel[2]) <= 2, "not grey: {pixel:?}");
        let exif = exif::Reader::new().read_raw(got.exif.unwrap()).unwrap();
        let width = exif.get_field(Tag::PixelXDimension, In::PRIMARY).unwrap();
        assert_eq!(width.display_value().to_string(), "40");
    }
}

/// Names must not grow with each step until the file system refuses them.
#[test]
fn many_steps_and_long_names_still_save() {
    let dir = tempfile::tempdir().unwrap();
    // Close to the 255-byte limit, with characters of more than one byte.
    let long = format!("{}.png", "é".repeat(120));
    let source = dir.path().join(long);
    input(&source, Format::Png, (16, 16), false, None, None);
    let mut chosen = settings(dir.path());
    chosen.format = Some(Format::Png);
    chosen.scale = 2;
    let mut latest = run(&source, &chosen).unwrap().output;
    for _ in 0..20 {
        let bigger = run(&latest, &chosen).unwrap().output;
        latest = job::shrink_file(&bigger, 2, dir.path(), None)
            .unwrap()
            .output;
        let name = latest.file_name().unwrap().to_str().unwrap();
        assert!(name.len() < 150, "{name}");
        assert_eq!(name.matches(job::NAME_MARK).count(), 1, "{name}");
    }
}

/// A result too large to enhance again can still be shrunk.
#[test]
fn a_huge_result_can_be_shrunk_but_not_enhanced_past_the_limit() {
    /// A flat picture of any size, without holding it.
    struct Flat(usize, usize, Vec<u8>);
    impl eyerobot_engine::rows::Rows for Flat {
        fn width(&self) -> usize {
            self.0
        }
        fn height(&self) -> usize {
            self.1
        }
        fn channels(&self) -> usize {
            3
        }
        fn next_row(&mut self) -> Result<&[u8]> {
            Ok(&self.2)
        }
    }
    let dir = tempfile::tempdir().unwrap();
    // Just over the largest picture that can be read whole.
    let (w, h) = (10_100, 10_000);
    let huge = dir.path().join("huge.png");
    let mut file = fs::File::create(&huge).unwrap();
    let extras = Extras {
        exif: None,
        icc: None,
    };
    encode::write(
        &mut Flat(w, h, vec![80; w * 3]),
        Format::Png,
        100,
        extras,
        &mut file,
    )
    .unwrap();
    assert!(matches!(
        run(&huge, &settings(dir.path())),
        Err(Error::TooLarge(_))
    ));
    let half = job::shrink_file(&huge, 2, dir.path(), Some(256)).unwrap();
    assert_eq!((half.width, half.height), (w / 2, h / 2));
    assert!(half.preview.unwrap().data.iter().all(|&v| v == 80));

    let small = dir.path().join("small.png");
    input(&small, Format::Png, (100, 100), false, None, None);
    let mut chosen = settings(dir.path());
    chosen.max_result_pixels = Some(100_000);
    assert!(matches!(run(&small, &chosen), Err(Error::TooLarge(_))));
}

/// F-3: a sample enhances only the part around the point asked for.
#[test]
fn a_sample_enhances_one_part_of_the_picture() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("wide.png");
    input(&source, Format::Png, (400, 100), true, None, None);
    let out = dir.path().join("sample");
    let mut chosen = settings(&out);
    chosen.preview = Some(4096);
    let whole = image::open(&source).unwrap().into_rgba8();

    // The point is at the far right, so the part ends at the picture's edge.
    let sample = job::sample(
        &source,
        &chosen,
        (1.0, 0.5),
        &mut State::in_memory(),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    let side = job::SAMPLE_SIDE;
    assert_eq!((sample.before.width, sample.before.height), (side, 100));
    assert_eq!(
        (sample.outcome.width, sample.outcome.height),
        (side * 4, 400)
    );
    let want = image::imageops::crop_imm(&whole, 400 - side as u32, 0, side as u32, 100).to_image();
    assert_eq!(sample.before.data, want.into_raw());
    let after = sample.outcome.preview.unwrap();
    assert_eq!((after.width, after.height), (side * 4, 400));

    // Edits come first: the point is in the picture as turned.
    chosen.edits = Edits {
        rotate: 1,
        ..Edits::default()
    };
    let turned = job::sample(
        &source,
        &chosen,
        (0.5, 0.0),
        &mut State::in_memory(),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!((turned.before.width, turned.before.height), (100, side));
}
