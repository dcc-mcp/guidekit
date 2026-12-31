#ifndef GUIDEKIT_H
#define GUIDEKIT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Returns a static NUL-terminated version string. Do not free. */
const char *guidekit_version(void);

/* Free any heap string returned by guidekit_* functions. */
void guidekit_free_string(char *ptr);

/* Discovery APIs returning heap-allocated JSON strings. */
char *guidekit_capabilities(void);
char *guidekit_schema(void);
char *guidekit_tools(void);

/* Core JSON protocol entrypoints. Caller must free returned string. */
char *guidekit_evaluate(const char *request_json);
char *guidekit_mark(const char *request_json);
char *guidekit_call(const char *request_json);

/* Product-onboarding PID/HWND follow-move & auto-hide IPC message builders. */
char *guidekit_build_bind_target_json(
    uint32_t pid,
    int64_t hwnd,
    bool follow_move,
    bool follow_resize,
    bool follow_visibility,
    bool follow_z_order,
    bool hide_when_unfocused,
    bool auto_clear_on_exit
);
char *guidekit_build_unbind_target_json(void);

/*
 * Deterministically rasterize a compiled RenderFrame JSON at `elapsed_s` into
 * a caller-owned premultiplied pixel buffer (`width * height * 4` bytes).
 *
 * bgra == true  -> DXGI_FORMAT_B8G8R8A8_UNORM (Direct2D / Win32)
 * bgra == false -> RGBA8 premultiplied (OpenGL / Vulkan / PNG / StageCut)
 *
 * Returns 0 on success, negative error code on failure.
 */
int32_t guidekit_render_frame_rgba(
    const char *frame_json,
    uint32_t width,
    uint32_t height,
    double elapsed_s,
    float dpr,
    bool bgra,
    uint8_t *out_buf,
    size_t out_len
);

/* In-process 60fps DirectComposition GPU overlay C ABI. */
typedef struct GuideKitOverlayHandle GuideKitOverlayHandle;

/*
 * Start an in-process 60fps D3D11/D2D1/DirectComposition GPU overlay.
 * `config_json` may be NULL/empty for defaults. Returns NULL on failure.
 * Free `*out_info_json` and `*out_error_json` with `guidekit_free_string`.
 * Stop and free the returned handle with `guidekit_overlay_stop_v1`.
 */
GuideKitOverlayHandle *guidekit_overlay_start_v1(
    const char *config_json,
    char **out_info_json,
    char **out_error_json
);

/* Return the native overlay window handle (HWND on Windows), or 0 if null. */
int64_t guidekit_overlay_hwnd_v1(const GuideKitOverlayHandle *handle);

/* Submit a WireMessage JSON payload to the overlay thread. Returns 0 on success. */
int32_t guidekit_overlay_send_json_v1(
    const GuideKitOverlayHandle *handle,
    const char *message_json,
    char **out_error_json
);

/* Clear all active marks on the live overlay. Returns 0 on success. */
int32_t guidekit_overlay_clear_v1(const GuideKitOverlayHandle *handle);

/* Stop the overlay thread and free `handle`. */
void guidekit_overlay_stop_v1(GuideKitOverlayHandle *handle);

#ifdef __cplusplus
}
#endif

#endif /* GUIDEKIT_H */
