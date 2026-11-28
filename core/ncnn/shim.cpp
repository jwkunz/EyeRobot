// Minimal C ABI over ncnn: load a super-resolution model and run one RGB tile.
#include <cstdint>
#include <cstring>
#include <vector>

#include "cpu.h"
#include "gpu.h"
#include "net.h"

struct ErModel {
    // ncnn refers to the weights where they lie, so the model owns them,
    // 4-byte aligned. Declared first, so destroyed after the net.
    std::vector<uint32_t> weights;
    ncnn::Net net;
};

extern "C" {

int er_gpu_count() { return ncnn::get_gpu_count(); }

const char* er_gpu_name(int i) { return ncnn::get_gpu_info(i).device_name(); }

// 0 discrete, 1 integrated, 2 virtual, 3 software (CPU).
int er_gpu_type(int i) { return ncnn::get_gpu_info(i).type(); }

int er_default_gpu() { return ncnn::get_default_gpu_index(); }

// Free memory the driver reports for this device, in MiB.
uint32_t er_gpu_heap_budget(int i) { return ncnn::get_gpu_device(i)->get_heap_budget(); }

// Physical cores, counting only the fast ones on big.LITTLE processors.
int er_cpu_threads() { return ncnn::get_physical_big_cpu_count(); }

// gpu < 0 selects the CPU. Returns null if the model does not load.
ErModel* er_load(const char* param, const uint8_t* weights, size_t len, int gpu, int threads) {
    ErModel* m = new ErModel;
    m->weights.resize((len + 3) / 4);
    std::memcpy(m->weights.data(), weights, len);

    m->net.opt.num_threads = threads;
    m->net.opt.use_vulkan_compute = gpu >= 0;
    if (gpu >= 0) {
        // The same precision settings as upstream realesrgan-ncnn-vulkan.
        m->net.opt.use_fp16_packed = true;
        m->net.opt.use_fp16_storage = true;
        m->net.opt.use_fp16_arithmetic = false;
        m->net.set_vulkan_device(gpu);
    }
    const unsigned char* data = reinterpret_cast<const unsigned char*>(m->weights.data());
    if (m->net.load_param_mem(param) != 0 || m->net.load_model(data) != len) {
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

}  // extern "C"
