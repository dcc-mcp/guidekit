//! C ABI bridge for GuideKit.
//!
//! Exposes every GuideKit JSON protocol entrypoint plus deterministic
//! `guidekit_render_frame_rgba` software rasterization so C++ DCC plugins
//! (Maya, Houdini, Unreal, 3ds Max, Nuke), C# apps, and Python `ctypes`
//! consumers can render Beer-Lambert wet ink, 4×4 MSAA chisel highlighters,
//! and 8-handle marching-ants marquees with zero native UI dependencies.

use guidekit::presentation::RenderFrame;
use guidekit::raster::{render_frame_at, PixelFormat, RasterBuffer};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::ptr;
use std::slice;

static VERSION_CSTR: &[u8] = b"0.1.0\0";

fn cstr_to_str<'a>(ptr: *const c_char) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err("null input pointer".into());
    }
    // SAFETY: caller passes a valid NUL-terminated UTF-8 string.
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|e| format!("invalid UTF-8: {e}"))
}

fn into_c_string(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(c) => c.into_raw(),
        Err(_) => CString::new(r#"{"error":"interior nul byte in response"}"#)
            .expect("static JSON has no interior nul")
            .into_raw(),
    }
}

fn result_to_c_json(res: Result<String, String>) -> *mut c_char {
    match res {
        Ok(json) => into_c_string(json),
        Err(msg) => {
            let err_json = serde_json::json!({ "error": msg }).to_string();
            into_c_string(err_json)
        }
    }
}

/// Returns a static NUL-terminated version string. Do NOT free this pointer.
#[no_mangle]
pub extern "C" fn guidekit_version() -> *const c_char {
    VERSION_CSTR.as_ptr().cast::<c_char>()
}

/// Free a string returned by any `guidekit_*` function (except `guidekit_version`).
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by this library.
#[no_mangle]
pub unsafe extern "C" fn guidekit_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

#[no_mangle]
pub extern "C" fn guidekit_capabilities() -> *mut c_char {
    into_c_string(guidekit::agent_capabilities_json())
}

#[no_mangle]
pub extern "C" fn guidekit_schema() -> *mut c_char {
    into_c_string(guidekit::agent_mark_request_schema().to_string())
}

#[no_mangle]
pub extern "C" fn guidekit_tools() -> *mut c_char {
    into_c_string(guidekit::agent_tools_json())
}

#[no_mangle]
pub extern "C" fn guidekit_evaluate(request_json: *const c_char) -> *mut c_char {
    result_to_c_json(cstr_to_str(request_json).and_then(guidekit::evaluate_json))
}

#[no_mangle]
pub extern "C" fn guidekit_mark(request_json: *const c_char) -> *mut c_char {
    result_to_c_json(cstr_to_str(request_json).and_then(guidekit::render_agent_mark_json))
}

#[no_mangle]
pub extern "C" fn guidekit_call(request_json: *const c_char) -> *mut c_char {
    result_to_c_json(cstr_to_str(request_json).and_then(guidekit::call_agent_tool_json))
}

/// Build a `guidekit-overlay` `bind_target` JSONL IPC message binding the
/// overlay to a target process (`pid > 0`) and/or native window (`hwnd != 0`)
/// for product onboarding (follow move/resize, auto-hide on minimize/cloak/
/// focus loss, natural Z-order above target, auto-clear on process exit).
/// Caller must free the returned string with `guidekit_free_string`.
#[no_mangle]
pub extern "C" fn guidekit_build_bind_target_json(
    pid: u32,
    hwnd: i64,
    follow_move: bool,
    follow_resize: bool,
    follow_visibility: bool,
    follow_z_order: bool,
    hide_when_unfocused: bool,
    auto_clear_on_exit: bool,
) -> *mut c_char {
    if pid == 0 && hwnd == 0 {
        return result_to_c_json(Err("bind_target requires non-zero pid or hwnd".into()));
    }
    let mut obj = serde_json::Map::new();
    obj.insert("op".into(), serde_json::json!("bind_target"));
    if pid > 0 {
        obj.insert("pid".into(), serde_json::json!(pid));
    }
    if hwnd != 0 {
        obj.insert("hwnd".into(), serde_json::json!(hwnd));
    }
    obj.insert(
        "options".into(),
        serde_json::json!({
            "follow_move": follow_move,
            "follow_resize": follow_resize,
            "follow_visibility": follow_visibility,
            "follow_z_order": follow_z_order,
            "hide_when_unfocused": hide_when_unfocused,
            "auto_clear_on_exit": auto_clear_on_exit,
        }),
    );
    into_c_string(serde_json::Value::Object(obj).to_string())
}

/// Build a `guidekit-overlay` `unbind_target` JSONL IPC message.
/// Caller must free the returned string with `guidekit_free_string`.
#[no_mangle]
pub extern "C" fn guidekit_build_unbind_target_json() -> *mut c_char {
    into_c_string(r#"{"op":"unbind_target"}"#.into())
}

/// Rasterize a compiled `RenderFrame` JSON at `elapsed_s` into a caller-owned
/// premultiplied pixel buffer (`width * height * 4` bytes).
///
/// - Set `bgra = true` for `DXGI_FORMAT_B8G8R8A8_UNORM` / Direct2D / Win32.
/// - Set `bgra = false` for `RGBA8` / OpenGL / Vulkan / PNG / StageCut.
///
/// Returns `0` on success, or a negative error code:
/// `-1` invalid pointer / UTF-8, `-2` invalid JSON, `-3` invalid dimensions or buffer too small.
///
/// # Safety
/// `frame_json` must be a valid NUL-terminated UTF-8 string and `out_buf` must
/// point to at least `out_len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn guidekit_render_frame_rgba(
    frame_json: *const c_char,
    width: u32,
    height: u32,
    elapsed_s: f64,
    dpr: f32,
    bgra: bool,
    out_buf: *mut u8,
    out_len: usize,
) -> i32 {
    if out_buf.is_null() || width == 0 || height == 0 || !dpr.is_finite() || dpr <= 0.0 {
        return -3;
    }
    let Some(needed) = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
    else {
        return -3;
    };
    if out_len < needed {
        return -3;
    }
    let Ok(raw) = cstr_to_str(frame_json) else {
        return -1;
    };
    let Ok(frame) = serde_json::from_str::<RenderFrame>(raw) else {
        return -2;
    };
    let format = if bgra {
        PixelFormat::Bgra8Premul
    } else {
        PixelFormat::Rgba8Premul
    };
    let mut buf = RasterBuffer::new(width, height, format);
    render_frame_at(&frame, elapsed_s.max(0.0), dpr, &mut buf);
    let dst = slice::from_raw_parts_mut(out_buf, needed);
    dst.copy_from_slice(buf.data());
    0
}

/// Helper to return null pointer safely when needed in FFI tests.
#[allow(dead_code)]
fn _null_ptr() -> *const c_char {
    ptr::null()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn ffi_mark_and_render_frame_rgba_roundtrip() {
        let req = json!({
            "protocol": guidekit::AGENT_MARK_PROTOCOL,
            "operation": "show",
            "guide_id": "ffi",
            "step_id": "s1",
            "surface": {
                "id": "main",
                "clip": {"x": 0, "y": 0, "width": 200, "height": 120},
                "scale": 1.0,
                "theme": "dark",
                "ink_style": "hand"
            },
            "marks": [
                {
                    "kind": "marquee",
                    "id": "sel",
                    "bounds": {"x": 20, "y": 20, "width": 140, "height": 80},
                    "label": "FFI"
                }
            ],
            "generation": 1
        })
        .to_string();
        let c_req = CString::new(req).unwrap();
        let c_out = guidekit_mark(c_req.as_ptr());
        assert!(!c_out.is_null());
        let out_str = unsafe { CStr::from_ptr(c_out) }
            .to_str()
            .unwrap()
            .to_string();
        unsafe { guidekit_free_string(c_out) };

        let parsed: Value = serde_json::from_str(&out_str).unwrap();
        assert_eq!(parsed["status"], "rendered");

        let c_frame = CString::new(out_str).unwrap();
        let mut pixels = vec![0u8; 200 * 120 * 4];
        let rc = unsafe {
            guidekit_render_frame_rgba(
                c_frame.as_ptr(),
                200,
                120,
                0.75,
                1.0,
                false,
                pixels.as_mut_ptr(),
                pixels.len(),
            )
        };
        assert_eq!(rc, 0);
        assert!(pixels.iter().skip(3).step_by(4).any(|&a| a > 128));

        // Null pointer rejected cleanly.
        let rc_null = unsafe {
            guidekit_render_frame_rgba(
                ptr::null(),
                10,
                10,
                0.0,
                1.0,
                false,
                pixels.as_mut_ptr(),
                pixels.len(),
            )
        };
        assert_eq!(rc_null, -1);

        // Bind/unbind target IPC JSON builders.
        let c_bind = guidekit_build_bind_target_json(4242, 0, true, true, true, true, false, true);
        let bind_str = unsafe { CStr::from_ptr(c_bind) }
            .to_str()
            .unwrap()
            .to_string();
        unsafe { guidekit_free_string(c_bind) };
        let bind_val: Value = serde_json::from_str(&bind_str).unwrap();
        assert_eq!(bind_val["op"], "bind_target");
        assert_eq!(bind_val["pid"], 4242);
        assert_eq!(bind_val["options"]["follow_visibility"], true);

        let c_unbind = guidekit_build_unbind_target_json();
        let unbind_str = unsafe { CStr::from_ptr(c_unbind) }
            .to_str()
            .unwrap()
            .to_string();
        unsafe { guidekit_free_string(c_unbind) };
        assert_eq!(
            serde_json::from_str::<Value>(&unbind_str).unwrap()["op"],
            "unbind_target"
        );
    }
}
