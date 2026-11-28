// Minimal C ABI over ncnn: load a Real-ESRGAN model and run one RGB tile.
#include <cstdint>

#include "gpu.h"
#include "net.h"

struct ErModel {
    ncnn::Net net;
};

extern "C" {

int er_gpu_count() { return ncnn::get_gpu_count(); }

const char* er_gpu_name(int i) { return ncnn::get_gpu_info(i).device_name(); }

// Free memory the driver reports for this device, in MiB.
uint32_t er_gpu_heap_budget(int i) { return ncnn::get_gpu_device(i)->get_heap_budget(); }

// gpu < 0 selects the CPU.
ErModel* er_load(const char* param, const char* bin, int gpu, int threads) {
    ErModel* m = new ErModel;
    m->net.opt.num_threads = threads;
    m->net.opt.use_vulkan_compute = gpu >= 0;
    if (gpu >= 0) {
        // The same precision settings as upstream realesrgan-ncnn-vulkan.
        m->net.opt.use_fp16_packed = true;
        m->net.opt.use_fp16_storage = true;
        m->net.opt.use_fp16_arithmetic = false;
        m->net.set_vulkan_device(gpu);
    }
    if (m->net.load_param(param) != 0 || m->net.load_model(bin) != 0) {
        delete m;
        return nullptr;
    }
    return m;
}

// `out` must hold (w * scale) * (h * scale) * 3 bytes.
int er_run(ErModel* m, const uint8_t* rgb, int w, int h, int scale, uint8_t* out) {
    ncnn::Mat in = ncnn::Mat::from_pixels(rgb, ncnn::Mat::PIXEL_RGB, w, h);
    const float to_unit[3] = {1 / 255.f, 1 / 255.f, 1 / 255.f};
    in.substract_mean_normalize(0, to_unit);

    ncnn::Extractor ex = m->net.create_extractor();
    if (ex.input("data", in) != 0) return 1;
    ncnn::Mat result;
    if (ex.extract("output", result) != 0) return 2;
    if (result.w != w * scale || result.h != h * scale || result.c != 3) return 3;

    // x * 255 + 0.5, so that the conversion back to bytes rounds.
    const float mean[3] = {-0.5f / 255, -0.5f / 255, -0.5f / 255};
    const float to_byte[3] = {255.f, 255.f, 255.f};
    result.substract_mean_normalize(mean, to_byte);
    result.to_pixels(out, ncnn::Mat::PIXEL_RGB);
    return 0;
}

void er_free(ErModel* m) { delete m; }

void er_shutdown() { ncnn::destroy_gpu_instance(); }

}  // extern "C"
