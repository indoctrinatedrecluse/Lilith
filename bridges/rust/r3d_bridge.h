#pragma once
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// Dynamic loader bridge for Rust/wgpu offscreen 3D renderer (`lilith_r3d.dll`).
// Keeps Blood link clean with zero hardcoded .lib paths and graceful fallback.
uint64_t lilith_r3d_open(uint32_t width, uint32_t height);
void     lilith_r3d_close(uint64_t handle);
int32_t  lilith_r3d_load_avatar(uint64_t handle, const char *path);
int32_t  lilith_r3d_draw_chalice(
    uint64_t handle,
    float yaw,
    float fill,
    float agitation,
    float glow,
    float time_s,
    uint8_t *out_bgra,
    uint64_t out_len
);
int32_t  lilith_r3d_draw_vampire(
    uint64_t handle,
    float awaken,
    float breath,
    float eyelid,
    float head_pitch,
    float eye_glow,
    float sway,
    float time_s,
    uint8_t *out_bgra,
    uint64_t out_len
);
uint64_t lilith_r3d_get_backend(uint64_t handle, uint8_t *out_buf, uint64_t out_cap);

#ifdef __cplusplus
}
#endif
