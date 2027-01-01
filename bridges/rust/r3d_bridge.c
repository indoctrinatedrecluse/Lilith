#include "r3d_bridge.h"

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void *(*fn_create)(uint32_t, uint32_t);
typedef void (*fn_destroy)(void *);
typedef int32_t (*fn_chalice)(void *, float, float, float, float, float, uint8_t *, size_t);
typedef int32_t (*fn_vampire)(void *, float, float, float, float, float, float, float, uint8_t *, size_t);
typedef int32_t (*fn_load_avatar)(void *, const char *);
typedef size_t (*fn_backend)(void *, uint8_t *, size_t);
typedef size_t (*fn_last_err)(uint8_t *, size_t);

typedef struct LilithR3dState {
    HMODULE     mod;
    void       *renderer;
    fn_destroy  p_destroy;
    fn_chalice  p_chalice;
    fn_vampire  p_vampire;
    fn_load_avatar p_load_avatar;
    fn_backend  p_backend;
    fn_last_err p_last_err;
} LilithR3dState;

static HMODULE load_r3d_dll(void) {
    HMODULE m = LoadLibraryA("lilith_r3d.dll");
    if (m) return m;
    // Try beside the executable
    char exe_path[MAX_PATH];
    DWORD n = GetModuleFileNameA(NULL, exe_path, MAX_PATH);
    if (n > 0 && n < MAX_PATH) {
        char *slash = NULL;
        for (DWORD i = 0; i < n; i++) {
            if (exe_path[i] == '\\' || exe_path[i] == '/') slash = &exe_path[i];
        }
        if (slash) {
            size_t dir_len = (size_t)(slash - exe_path + 1);
            const char *dll = "lilith_r3d.dll";
            if (dir_len + 16 < MAX_PATH) {
                char full[MAX_PATH];
                memcpy(full, exe_path, dir_len);
                memcpy(full + dir_len, dll, 15);
                m = LoadLibraryA(full);
                if (m) return m;
            }
        }
    }
    return NULL;
}

uint64_t lilith_r3d_open(uint32_t width, uint32_t height) {
    HMODULE mod = load_r3d_dll();
    if (!mod) return 0u;
    fn_create p_create = (fn_create)GetProcAddress(mod, "lilith_r3d_create");
    fn_destroy p_destroy = (fn_destroy)GetProcAddress(mod, "lilith_r3d_destroy");
    fn_chalice p_chalice = (fn_chalice)GetProcAddress(mod, "lilith_r3d_render_chalice");
    fn_vampire p_vampire = (fn_vampire)GetProcAddress(mod, "lilith_r3d_render_vampire");
    fn_load_avatar p_load_avatar = (fn_load_avatar)GetProcAddress(mod, "lilith_r3d_load_avatar");
    fn_backend p_backend = (fn_backend)GetProcAddress(mod, "lilith_r3d_backend_name");
    fn_last_err p_last_err = (fn_last_err)GetProcAddress(mod, "lilith_r3d_last_error");
    if (!p_create || !p_destroy || !p_chalice || !p_vampire || !p_load_avatar) {
        FreeLibrary(mod);
        return 0u;
    }
    void *renderer = p_create(width, height);
    if (!renderer) {
        FreeLibrary(mod);
        return 0u;
    }
    LilithR3dState *st = (LilithR3dState *)HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof(LilithR3dState));
    if (!st) {
        p_destroy(renderer);
        FreeLibrary(mod);
        return 0u;
    }
    st->mod = mod;
    st->renderer = renderer;
    st->p_destroy = p_destroy;
    st->p_chalice = p_chalice;
    st->p_vampire = p_vampire;
    st->p_load_avatar = p_load_avatar;
    st->p_backend = p_backend;
    st->p_last_err = p_last_err;
    return (uint64_t)(uintptr_t)st;
}

void lilith_r3d_close(uint64_t handle) {
    if (handle == 0u) return;
    LilithR3dState *st = (LilithR3dState *)(uintptr_t)handle;
    if (st->p_destroy && st->renderer) st->p_destroy(st->renderer);
    if (st->mod) FreeLibrary(st->mod);
    HeapFree(GetProcessHeap(), 0, st);
}

int32_t lilith_r3d_draw_chalice(
    uint64_t handle,
    float yaw,
    float fill,
    float agitation,
    float glow,
    float time_s,
    uint8_t *out_bgra,
    uint64_t out_len
) {
    if (handle == 0u || !out_bgra) return 0;
    LilithR3dState *st = (LilithR3dState *)(uintptr_t)handle;
    return st->p_chalice(st->renderer, yaw, fill, agitation, glow, time_s, out_bgra, (size_t)out_len);
}

int32_t lilith_r3d_draw_vampire(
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
) {
    if (handle == 0u || !out_bgra) return 0;
    LilithR3dState *st = (LilithR3dState *)(uintptr_t)handle;
    return st->p_vampire(st->renderer, awaken, breath, eyelid, head_pitch, eye_glow, sway, time_s, out_bgra, (size_t)out_len);
}

uint64_t lilith_r3d_get_backend(uint64_t handle, uint8_t *out_buf, uint64_t out_cap) {
    if (handle == 0u || !out_buf || out_cap == 0u) return 0u;
    LilithR3dState *st = (LilithR3dState *)(uintptr_t)handle;
    if (!st->p_backend) return 0u;
    return (uint64_t)st->p_backend(st->renderer, out_buf, (size_t)out_cap);
}

int32_t lilith_r3d_load_avatar(uint64_t handle, const char *path) {
    if (handle == 0u) return 0;
    LilithR3dState *st = (LilithR3dState *)(uintptr_t)handle;
    const char *env_path = getenv("LILITH_AVATAR");
    if (env_path && env_path[0] && st->p_load_avatar(st->renderer, env_path)) return 1;
    if (path && path[0] && st->p_load_avatar(st->renderer, path)) return 1;
    if (!path || !path[0]) return 0;
    if (path[0] == '\\' || path[0] == '/' || path[1] == ':') return 0;
    char exe_path[MAX_PATH];
    DWORD n = GetModuleFileNameA(NULL, exe_path, MAX_PATH);
    if (n == 0 || n >= MAX_PATH) return 0;
    char *slash = NULL;
    for (DWORD i = 0; i < n; i++) {
        if (exe_path[i] == '\\' || exe_path[i] == '/') slash = &exe_path[i];
    }
    if (!slash) return 0;
    size_t dir_len = (size_t)(slash - exe_path + 1);
    size_t asset_len = strlen(path);
    if (dir_len + asset_len + 1 > MAX_PATH) return 0;
    char full[MAX_PATH];
    memcpy(full, exe_path, dir_len);
    memcpy(full + dir_len, path, asset_len + 1);
    return st->p_load_avatar(st->renderer, full);
}

#else
uint64_t lilith_r3d_open(uint32_t width, uint32_t height) { (void)width; (void)height; return 0u; }
void lilith_r3d_close(uint64_t handle) { (void)handle; }
int32_t lilith_r3d_draw_chalice(uint64_t h, float a, float b, float c, float d, float e, uint8_t *p, uint64_t n) { (void)h;(void)a;(void)b;(void)c;(void)d;(void)e;(void)p;(void)n; return 0; }
int32_t lilith_r3d_draw_vampire(uint64_t h, float a, float b, float c, float d, float e, float f, float g, uint8_t *p, uint64_t n) { (void)h;(void)a;(void)b;(void)c;(void)d;(void)e;(void)f;(void)g;(void)p;(void)n; return 0; }
int32_t lilith_r3d_load_avatar(uint64_t h, const char *path) { (void)h; (void)path; return 0; }
uint64_t lilith_r3d_get_backend(uint64_t h, uint8_t *p, uint64_t n) { (void)h;(void)p;(void)n; return 0u; }
#endif
