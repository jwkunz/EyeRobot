//! Safe Rust over the C++ shim in `shim.cpp`. It runs one tile at a time;
//! everything about whole images lives in `eyerobot-engine`.
use std::{
    ffi::{c_char, c_int, CStr, CString},
    fmt,
    ptr::NonNull,
    sync::OnceLock,
};

#[repr(C)]
struct ErModel {
    _private: [u8; 0],
}

extern "C" {
    fn er_gpu_count() -> c_int;
    fn er_gpu_name(i: c_int) -> *const c_char;
    fn er_gpu_type(i: c_int) -> c_int;
    fn er_default_gpu() -> c_int;
    fn er_gpu_heap_budget(i: c_int) -> u32;
    fn er_cpu_threads() -> c_int;
    fn er_load(
        param: *const c_char,
        weights: *const u8,
        len: usize,
        gpu: c_int,
        threads: c_int,
    ) -> *mut ErModel;
    fn er_run(
        m: *mut ErModel,
        rgb: *const u8,
        w: c_int,
        h: c_int,
        scale: c_int,
        out: *mut u8,
    ) -> c_int;
    fn er_free(m: *mut ErModel);
}

/// Runs `job` on the one thread that is allowed to call into ncnn, and waits.
///
/// On Android, ncnn's OpenMP library aborts or hangs once a second thread has
/// started parallel work. Every call that loads, runs or frees a model must go
/// through here. The thread lives as long as the program.
fn on_inference_thread<R: Send>(job: impl FnOnce() -> R + Send) -> R {
    static THREAD: OnceLock<rayon::ThreadPool> = OnceLock::new();
    THREAD
        .get_or_init(|| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .thread_name(|_| "inference".into())
                .build()
                .expect("start the inference thread")
        })
        .install(job)
}

/// Largest side of a tile accepted by [`Model::run`].
const MAX_SIDE: usize = 4096;

#[derive(Debug, Clone, PartialEq)]
pub struct Gpu {
    pub index: i32,
    pub name: String,
    /// The driver ncnn would pick on its own.
    pub is_default: bool,
}

/// Memory, in MiB, that the driver says this device has free.
pub fn gpu_memory_mib(index: i32) -> Option<u32> {
    gpus().iter().find(|g| g.index == index)?;
    // SAFETY: the index belongs to an existing device.
    Some(on_inference_thread(|| unsafe { er_gpu_heap_budget(index) }))
}

/// Hardware Vulkan devices. Software renderers such as llvmpipe are left out:
/// running them is slower than running on the CPU directly.
pub fn gpus() -> Vec<Gpu> {
    // SAFETY: plain queries; indices are within the reported count.
    on_inference_thread(|| unsafe {
        let preferred = er_default_gpu();
        (0..er_gpu_count())
            .filter(|&i| er_gpu_type(i) != 3)
            .map(|i| Gpu {
                index: i,
                name: CStr::from_ptr(er_gpu_name(i))
                    .to_string_lossy()
                    .into_owned(),
                is_default: i == preferred,
            })
            .collect()
    })
}

/// The default CPU thread count: physical (on phones, fast) cores.
pub fn cpu_threads() -> usize {
    // SAFETY: plain query.
    on_inference_thread(|| unsafe { er_cpu_threads() }).max(1) as usize
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Cpu,
    Gpu(i32),
}

#[derive(Debug)]
pub enum Error {
    NoSuchGpu(i32),
    Load,
    BadTile,
    Inference(i32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoSuchGpu(i) => write!(f, "there is no GPU number {i}"),
            Error::Load => write!(f, "the model did not load"),
            Error::BadTile => write!(f, "the tile has an impossible size"),
            Error::Inference(code) => write!(f, "inference failed (code {code})"),
        }
    }
}

impl std::error::Error for Error {}

/// A model loaded on one device.
pub struct Model {
    raw: NonNull<ErModel>,
    scale: usize,
}

// SAFETY: the model has no thread affinity. It is not `Sync`, so only one
// thread runs it at a time.
unsafe impl Send for Model {}

impl Model {
    /// `param` is the ncnn graph text and `weights` the matching `.bin` file.
    pub fn load(
        param: &str,
        weights: &[u8],
        scale: usize,
        device: Device,
        threads: usize,
    ) -> Result<Self, Error> {
        let gpu = match device {
            Device::Cpu => -1,
            Device::Gpu(i) if gpus().iter().any(|g| g.index == i) => i,
            Device::Gpu(i) => return Err(Error::NoSuchGpu(i)),
        };
        let param = CString::new(param).map_err(|_| Error::Load)?;
        on_inference_thread(|| {
            // SAFETY: both buffers outlive the call; the shim copies the weights.
            let raw = unsafe {
                er_load(
                    param.as_ptr(),
                    weights.as_ptr(),
                    weights.len(),
                    gpu,
                    threads.max(1) as c_int,
                )
            };
            NonNull::new(raw)
                .map(|raw| Model { raw, scale })
                .ok_or(Error::Load)
        })
    }

    pub fn scale(&self) -> usize {
        self.scale
    }

    /// Upscales packed RGB pixels, `width * height * 3` bytes long.
    pub fn run(&mut self, rgb: &[u8], width: usize, height: usize) -> Result<Vec<u8>, Error> {
        let sides = 1..=MAX_SIDE;
        if !sides.contains(&width) || !sides.contains(&height) || rgb.len() != width * height * 3 {
            return Err(Error::BadTile);
        }
        let mut out = vec![0u8; width * self.scale * height * self.scale * 3];
        // Borrow the whole model, which may cross threads; its raw pointer may not.
        let model = &mut *self;
        let output = out.as_mut_slice();
        let code = on_inference_thread(move || {
            // SAFETY: lengths were checked above, and the shim verifies that the
            // network's output matches the size `out` was allocated for. `out`
            // is untouched until this call returns.
            unsafe {
                er_run(
                    model.raw.as_ptr(),
                    rgb.as_ptr(),
                    width as c_int,
                    height as c_int,
                    model.scale as c_int,
                    output.as_mut_ptr(),
                )
            }
        });
        if code == 0 {
            Ok(out)
        } else {
            Err(Error::Inference(code))
        }
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        let model = &mut *self;
        // SAFETY: `raw` came from `er_load` and is freed once.
        on_inference_thread(move || unsafe { er_free(model.raw.as_ptr()) })
    }
}
