//! Feasibility spike: Real-ESRGAN through ncnn, driven from Rust.
//!
//! Tiling lives here; `shim.cpp` only runs a single tile.
use std::{
    ffi::{c_char, c_int, CStr, CString},
    time::Instant,
};

#[repr(C)]
struct ErModel {
    _private: [u8; 0],
}

extern "C" {
    fn er_gpu_count() -> c_int;
    fn er_gpu_name(i: c_int) -> *const c_char;
    fn er_gpu_heap_budget(i: c_int) -> u32;
    fn er_load(param: *const c_char, bin: *const c_char, gpu: c_int, threads: c_int) -> *mut ErModel;
    fn er_run(m: *mut ErModel, rgb: *const u8, w: c_int, h: c_int, scale: c_int, out: *mut u8) -> c_int;
    fn er_free(m: *mut ErModel);
    fn er_shutdown();
}

/// Context pixels added around each tile and cropped from its output.
const PAD: usize = 10;

/// Reflects an out-of-range coordinate back into `0..len` without repeating the
/// edge pixel, as upstream's preprocessing shader does. The clamp covers images
/// smaller than the padding.
fn mirror(i: isize, len: usize) -> usize {
    let last = len as isize - 1;
    (last - (i.abs() - last).abs()).clamp(0, last) as usize
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--list-gpus") {
        unsafe {
            for i in 0..er_gpu_count() {
                let name = CStr::from_ptr(er_gpu_name(i)).to_string_lossy().into_owned();
                println!("{i}: {name} ({} MiB budget)", er_gpu_heap_budget(i));
            }
            er_shutdown();
        }
        return;
    }
    if args.len() != 7 {
        eprintln!("usage: eyerobot-spike --list-gpus");
        eprintln!("       eyerobot-spike MODEL_BASE SCALE GPU|-1 TILE THREADS IN OUT");
        std::process::exit(2);
    }
    let base = &args[0];
    let scale: usize = args[1].parse().expect("SCALE");
    let gpu: i32 = args[2].parse().expect("GPU");
    let tile: usize = args[3].parse().expect("TILE");
    let threads: i32 = args[4].parse().expect("THREADS");
    assert!(tile > 0, "TILE must be positive");

    let input = image::open(&args[5]).expect("open input").to_rgb8();
    let (w, h) = (input.width() as usize, input.height() as usize);
    let src = input.as_raw();

    let param = CString::new(format!("{base}.param")).unwrap();
    let bin = CString::new(format!("{base}.bin")).unwrap();
    let started = Instant::now();
    let model = unsafe { er_load(param.as_ptr(), bin.as_ptr(), gpu, threads) };
    assert!(!model.is_null(), "failed to load {base}");
    let load_s = started.elapsed().as_secs_f64();

    let mut out = vec![0u8; w * scale * h * scale * 3];
    let tiles = w.div_ceil(tile) * h.div_ceil(tile);
    let started = Instant::now();
    for y0 in (0..h).step_by(tile) {
        for x0 in (0..w).step_by(tile) {
            let (cw, ch) = (tile.min(w - x0), tile.min(h - y0));
            let (tw, th) = (cw + 2 * PAD, ch + 2 * PAD);

            // Copy the tile plus its padding, mirroring pixels at the image borders.
            let mut buf = Vec::with_capacity(tw * th * 3);
            for ty in 0..th {
                let sy = mirror((y0 + ty) as isize - PAD as isize, h);
                for tx in 0..tw {
                    let sx = mirror((x0 + tx) as isize - PAD as isize, w);
                    buf.extend_from_slice(&src[(sy * w + sx) * 3..][..3]);
                }
            }

            let mut result = vec![0u8; tw * scale * th * scale * 3];
            let code = unsafe {
                er_run(model, buf.as_ptr(), tw as c_int, th as c_int, scale as c_int, result.as_mut_ptr())
            };
            assert_eq!(code, 0, "inference failed on tile at {x0},{y0}");

            let row = cw * scale * 3;
            for oy in 0..ch * scale {
                let from = ((oy + PAD * scale) * tw * scale + PAD * scale) * 3;
                let to = ((y0 * scale + oy) * w * scale + x0 * scale) * 3;
                out[to..to + row].copy_from_slice(&result[from..from + row]);
            }
        }
    }
    let run_s = started.elapsed().as_secs_f64();

    unsafe {
        er_free(model);
        if gpu >= 0 {
            er_shutdown();
        }
    }
    image::RgbImage::from_raw((w * scale) as u32, (h * scale) as u32, out)
        .unwrap()
        .save(&args[6])
        .expect("save output");

    let peak_mib = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))?
                .split_whitespace()
                .nth(1)?
                .parse::<u64>()
                .ok()
        })
        .map_or(0, |kib| kib / 1024);
    println!(
        "RESULT in={w}x{h} gpu={gpu} tile={tile} tiles={tiles} load_s={load_s:.2} run_s={run_s:.2} \
         mpix_per_s={:.4} peak_rss_mib={peak_mib}",
        (w * h) as f64 / 1e6 / run_s
    );
}
