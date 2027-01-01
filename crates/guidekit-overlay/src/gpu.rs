//! Native Windows Direct3D11 + Direct2D1 + DirectComposition + DirectWrite GPU
//! overlay host — 60–120 FPS hardware-accelerated composition bridge.
//!
//! Architecture:
//! - Beer-Lambert wet ink, 4×4 MSAA chisel highlighters, and whiteboard erasers
//!   advance incrementally via `IncrementalSceneInk` and upload ONLY the tiny
//!   damaged tip rectangle (`< 1%` of canvas) via `ID2D1Bitmap1::CopyFromMemory`.
//! - All vector & UI chrome (`Spotlight`, `Whiteboard` + dot-grid, animated
//!   two-pass `[4, 4]` `Marquee` + 8 handles + `W×H` pill, `Platter`, progressive
//!   `Reply`, sticky `Note`, numbered `Callout`, `Pointer`, `Ripple`, `Arc`,
//!   `Line`, `Rect`, `Gesture`, `Text`) renders 100% natively on the GPU via
//!   Direct2D1 + DirectWrite (`< 1.5 ms` per frame on hardware GPU).

#[cfg(windows)]
mod win {
    use guidekit::agent::CaptureHint;
    use guidekit::ink::selection_handle_rects;
    use guidekit::physics::{
        critically_damped_ease, spring_pop_scale, SKYDIVE_SPRING_ALPHA, SKYDIVE_SPRING_OMEGA_D,
    };
    use guidekit::presentation::{
        Bounds, NoteAppearance, Placement, Point, PointerState, PointerTreatment, RenderFrame,
        RenderedMark, StatusPillVariant, TextAlign, TextFont, WhiteboardPaper,
    };
    use guidekit::raster::{
        callout_pill_layout, ActiveEraserTip, DirtyRect, PixelFormat, RasterBuffer, Rgba,
    };
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::f64::consts::TAU;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::path::Path;
    use std::sync::{mpsc, Mutex, Once, OnceLock};
    use windows::core::{w, Interface, BOOL, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, COLORREF, GENERIC_READ, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
        D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
        D2D_RECT_F, D2D_RECT_U, D2D_SIZE_U,
    };
    use windows::Win32::Graphics::Direct2D::{
        D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
        ID2D1Geometry, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
        D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_ROUND, D2D1_COMBINE_MODE_EXCLUDE,
        D2D1_DASH_STYLE_CUSTOM, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_NONE,
        D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_LINEAR,
        D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES1,
        D2D1_STROKE_TRANSFORM_TYPE_NORMAL, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
        D2D1_UNIT_MODE_PIXELS,
    };
    use windows::Win32::Graphics::Direct3D::{
        D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_11_1,
    };
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
        D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
        D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::DirectComposition::{
        DCompositionCreateDevice, IDCompositionDevice, IDCompositionEffectGroup,
        IDCompositionTarget, IDCompositionVisual,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
        DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
        DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
        DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
        DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_TEXT_ALIGNMENT_TRAILING,
    };
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
    };
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory2, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISurface,
        IDXGISwapChain1, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH,
        DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        DXGI_USAGE_RENDER_TARGET_OUTPUT,
    };
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, CombineRgn, CreateCompatibleDC, CreateDIBSection, CreateRectRgn,
        CreateRoundRectRgn, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, GetMonitorInfoW,
        ReleaseDC, SelectObject, SetWindowRgn, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, HBITMAP, HDC, HMONITOR, MONITORINFO, RGN_DIFF,
    };
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows::Win32::System::Com::{
        CoCreateInstance, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::LibraryLoader::{
        GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, SetThreadDpiAwarenessContext,
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows,
        GetClientRect, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
        GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PeekMessageW,
        RegisterClassW, SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowPos,
        ShowWindow, TranslateMessage, GWL_EXSTYLE, GW_HWNDNEXT, GW_HWNDPREV, GW_OWNER,
        HTTRANSPARENT, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, LWA_ALPHA, MONITORINFOF_PRIMARY,
        MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW,
        SW_HIDE, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows_numerics::Vector2;

    const OVERLAY_CLASS: PCWSTR = w!("GuideKitDCompOverlayClass");
    const CLOSE_CHIP_CLASS: PCWSTR = w!("GuideKitCloseChipClass");
    const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
    type CloseChipDismissMap = HashMap<isize, (String, mpsc::Sender<String>)>;
    type ChipEntry = (HWND, (i32, i32, i32, i32));

    static REGISTER_CLASS: Once = Once::new();
    static CLOSE_CHIP_DISMISS_MAP: OnceLock<Mutex<CloseChipDismissMap>> = OnceLock::new();

    fn overlay_module_handle() -> Result<windows::Win32::Foundation::HMODULE, String> {
        let mut hinst = windows::Win32::Foundation::HMODULE::default();
        unsafe {
            // Pin the module containing `overlay_wnd_proc` so host DLL unload/reload
            // cannot leave registered window classes pointing at unmapped code.
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
                PCWSTR(overlay_wnd_proc as *const () as *const u16),
                &mut hinst,
            )
            .map_err(|e| format!("GetModuleHandleExW: {e}"))?;
        }
        Ok(hinst)
    }

    fn close_chip_map() -> &'static Mutex<CloseChipDismissMap> {
        CLOSE_CHIP_DISMISS_MAP.get_or_init(|| Mutex::new(HashMap::new()))
    }

    #[inline]
    fn contains_cjk(s: &str) -> bool {
        s.chars().any(|c| {
            matches!(
                c as u32,
                0x3000..=0x303F
                    | 0x3400..=0x4DBF
                    | 0x4E00..=0x9FFF
                    | 0xF900..=0xFAFF
                    | 0xFF00..=0xFFEF
            )
        })
    }

    #[inline]
    fn circled_badge_str(n: u32) -> String {
        match n {
            1..=20 => char::from_u32(0x2460 + (n - 1))
                .map(|c| c.to_string())
                .unwrap_or_else(|| format!("({n})")),
            21..=35 => char::from_u32(0x3251 + (n - 21))
                .map(|c| c.to_string())
                .unwrap_or_else(|| format!("({n})")),
            _ => format!("({n})"),
        }
    }

    #[inline]
    fn v2(x: f32, y: f32) -> Vector2 {
        Vector2 { X: x, Y: y }
    }

    unsafe extern "system" fn overlay_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_NCHITTEST {
            return LRESULT(HTTRANSPARENT as isize);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    unsafe extern "system" fn close_chip_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_LBUTTONDOWN || msg == WM_LBUTTONUP {
            if msg == WM_LBUTTONUP {
                if let Ok(guard) = close_chip_map().lock() {
                    if let Some((mark_id, tx)) = guard.get(&(hwnd.0 as isize)) {
                        let _ = tx.send(mark_id.clone());
                    }
                }
            }
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    /// Physical display monitor geometry (`DisplayAnnotationBoards`).
    #[derive(Debug, Clone, serde::Serialize)]
    pub struct MonitorInfo {
        pub index: usize,
        pub surface_id: String,
        pub x: i32,
        pub y: i32,
        pub width: u32,
        pub height: u32,
        pub primary: bool,
    }

    unsafe extern "system" fn enum_monitors_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rc: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let out = &mut *(lparam.0 as *mut Vec<MonitorInfo>);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let r = mi.rcMonitor;
            let idx = out.len();
            out.push(MonitorInfo {
                index: idx,
                surface_id: format!("display.{}", idx + 1),
                x: r.left,
                y: r.top,
                width: (r.right - r.left).max(16) as u32,
                height: (r.bottom - r.top).max(16) as u32,
                primary: (mi.dwFlags & MONITORINFOF_PRIMARY) != 0,
            });
        }
        BOOL(1)
    }

    /// Enumerate all connected Windows display monitors (primary first).
    pub fn enumerate_monitors() -> Vec<MonitorInfo> {
        let mut list: Vec<MonitorInfo> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(enum_monitors_proc),
                LPARAM((&mut list as *mut Vec<MonitorInfo>) as isize),
            );
        }
        list.sort_by_key(|m| (!m.primary, m.x, m.y));
        for (i, m) in list.iter_mut().enumerate() {
            m.index = i;
            m.surface_id = if m.primary {
                "display.primary".into()
            } else {
                format!("display.{}", i + 1)
            };
        }
        list
    }

    /// Native interactive click-to-dismiss hit targets (`AnnotationCloseSurfaceWindows`):
    /// keeps the main DComp overlay 100% click-through (`WS_EX_TRANSPARENT`) while
    /// placing tiny `22×22` clickable windows directly on each `dismissible: true` mark's `×` button.
    pub struct CloseChipHost {
        chips: HashMap<String, ChipEntry>,
        tx: mpsc::Sender<String>,
        rx: mpsc::Receiver<String>,
    }

    impl CloseChipHost {
        pub fn new() -> Self {
            let (tx, rx) = mpsc::channel();
            Self {
                chips: HashMap::new(),
                tx,
                rx,
            }
        }

        pub fn poll_dismissed(&self) -> Vec<String> {
            let mut out = Vec::new();
            while let Ok(id) = self.rx.try_recv() {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
            out
        }

        pub fn hide_all(&mut self) {
            unsafe {
                for &(hwnd, _) in self.chips.values() {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
        }

        pub fn clear(&mut self) {
            unsafe {
                let mut map = close_chip_map().lock().unwrap();
                for (_, (hwnd, _)) in self.chips.drain() {
                    map.remove(&(hwnd.0 as isize));
                    let _ = DestroyWindow(hwnd);
                }
            }
        }

        /// Sync tiny clickable `×` hit windows for every `dismissible: true` mark in `frame`.
        pub fn sync_from_frame(
            &mut self,
            frame: Option<&RenderFrame>,
            overlay_x: i32,
            overlay_y: i32,
            dpr: f32,
            visible: bool,
            insert_above: HWND,
        ) {
            if !visible || frame.is_none() {
                self.hide_all();
                return;
            }
            let f = frame.unwrap();
            let mut desired: Vec<(String, (i32, i32, i32, i32))> = Vec::new();
            let chip_sz = (24.0 * f.scale * dpr).round().clamp(18.0, 36.0) as i32;
            let half = chip_sz / 2;
            for item in &f.items {
                match item {
                    RenderedMark::StatusPill {
                        id,
                        bounds,
                        dismissible: true,
                        ..
                    } => {
                        let cx =
                            overlay_x + ((bounds.x + bounds.width - 16.0 * f.scale) * dpr) as i32;
                        let cy = overlay_y + ((bounds.y + bounds.height * 0.5) * dpr) as i32;
                        desired.push((id.clone(), (cx - half, cy - half, chip_sz, chip_sz)));
                    }
                    RenderedMark::Whiteboard {
                        id,
                        bounds,
                        dismissible: true,
                        ..
                    } => {
                        let cx =
                            overlay_x + ((bounds.x + bounds.width - 18.0 * f.scale) * dpr) as i32;
                        let cy = overlay_y + ((bounds.y + 18.0 * f.scale) * dpr) as i32;
                        desired.push((id.clone(), (cx - half, cy - half, chip_sz, chip_sz)));
                    }
                    RenderedMark::Platter {
                        id,
                        bounds,
                        dismissible: true,
                        ..
                    } => {
                        let cx =
                            overlay_x + ((bounds.x + bounds.width - 16.0 * f.scale) * dpr) as i32;
                        let cy = overlay_y + ((bounds.y + 16.0 * f.scale) * dpr) as i32;
                        desired.push((id.clone(), (cx - half, cy - half, chip_sz, chip_sz)));
                    }
                    _ => {}
                }
            }

            // Destroy chips whose mark was removed or dismissed
            let desired_ids: Vec<&str> = desired.iter().map(|(id, _)| id.as_str()).collect();
            let stale: Vec<String> = self
                .chips
                .keys()
                .filter(|k| !desired_ids.contains(&k.as_str()))
                .cloned()
                .collect();
            unsafe {
                if !stale.is_empty() {
                    let mut map = close_chip_map().lock().unwrap();
                    for k in stale {
                        if let Some((h, _)) = self.chips.remove(&k) {
                            map.remove(&(h.0 as isize));
                            let _ = DestroyWindow(h);
                        }
                    }
                }
                let Ok(hinst) = overlay_module_handle() else {
                    return;
                };
                for (id, rect) in desired {
                    let (x, y, w, h) = rect;
                    if let Some((hwnd, old_rect)) = self.chips.get_mut(&id) {
                        if *old_rect != rect || !IsWindowVisible(*hwnd).as_bool() {
                            let _ = SetWindowPos(
                                *hwnd,
                                Some(insert_above),
                                x,
                                y,
                                w,
                                h,
                                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                            );
                            *old_rect = rect;
                        }
                    } else {
                        let title = HSTRING::from(format!("GuideKitClose:{id}"));
                        if let Ok(hwnd) = CreateWindowExW(
                            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                            CLOSE_CHIP_CLASS,
                            &title,
                            WS_POPUP,
                            x,
                            y,
                            w,
                            h,
                            None,
                            None,
                            Some(hinst.into()),
                            None,
                        ) {
                            // Alpha=1 is visually invisible while still receiving real mouse clicks!
                            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA);
                            let _ = SetWindowPos(
                                hwnd,
                                Some(insert_above),
                                x,
                                y,
                                w,
                                h,
                                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                            );
                            close_chip_map()
                                .lock()
                                .unwrap()
                                .insert(hwnd.0 as isize, (id.clone(), self.tx.clone()));
                            self.chips.insert(id, (hwnd, rect));
                        }
                    }
                }
            }
        }
    }

    impl Drop for CloseChipHost {
        fn drop(&mut self) {
            self.clear();
        }
    }

    pub fn init_dpi_and_com() {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
    }

    pub fn init_thread_dpi_and_com() {
        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
    }

    /// Client-area rectangle in physical screen coordinates for `target_hwnd`.
    pub fn window_client_screen_rect(target_hwnd: isize) -> Option<(i32, i32, u32, u32)> {
        let hwnd = HWND(target_hwnd as *mut c_void);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return None;
            }
            let mut rc = RECT::default();
            if GetClientRect(hwnd, &mut rc).is_err() {
                return None;
            }
            let mut tl = POINT {
                x: rc.left,
                y: rc.top,
            };
            if !ClientToScreen(hwnd, &mut tl).as_bool() {
                return None;
            }
            let w = (rc.right - rc.left).max(0) as u32;
            let h = (rc.bottom - rc.top).max(0) as u32;
            if w < 16 || h < 16 {
                return None;
            }
            Some((tl.x, tl.y, w, h))
        }
    }

    const STILL_ACTIVE_CODE: u32 = 259;

    /// Returns `true` if process `pid` is still running.
    pub fn process_is_alive(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        unsafe {
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(handle) => {
                    let mut code = 0u32;
                    let alive =
                        GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE_CODE;
                    let _ = CloseHandle(handle);
                    alive
                }
                Err(_) => false,
            }
        }
    }

    /// Owning process ID for a native window handle (`0` if invalid).
    pub fn window_pid(target_hwnd: isize) -> u32 {
        let hwnd = HWND(target_hwnd as *mut c_void);
        let mut pid = 0u32;
        unsafe {
            if IsWindow(Some(hwnd)).as_bool() {
                let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
        }
        pid
    }

    /// Returns `true` if DWM currently cloaks `hwnd` (e.g., on another Windows Virtual Desktop).
    fn is_window_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast::<c_void>(),
                size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked != 0
        }
    }

    fn is_tool_window(hwnd: HWND) -> bool {
        unsafe { (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0) != 0 }
    }

    fn is_owned_window(hwnd: HWND) -> bool {
        unsafe {
            GetWindow(hwnd, GW_OWNER)
                .map(|o| !o.is_invalid())
                .unwrap_or(false)
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum TargetStatus {
        /// Target window is visible on the active desktop with physical client bounds,
        /// plus any foreign screen rectangles partially overlapping it (for zero-bleed region clipping).
        Visible {
            hwnd: isize,
            x: i32,
            y: i32,
            width: u32,
            height: u32,
            occluders: Vec<(i32, i32, i32, i32)>,
        },
        /// Target is temporarily hidden (minimized, cloaked on another desktop,
        /// invisible, occluded by a foreign/topmost window, or unfocused).
        Hidden { reason: &'static str },
        /// Bound process exited or explicitly bound HWND was destroyed.
        Exited,
    }

    /// Inspect every top-level window strictly above `target_hwnd` in the Windows Z-order
    /// (including `WS_EX_TOPMOST` windows!). Returns `(heavily_occluded, foreign_overlap_rects)`.
    fn compute_target_occlusion(
        target_hwnd: isize,
        target_pid: u32,
        overlay_hwnd: isize,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> (bool, Vec<(i32, i32, i32, i32)>) {
        let tx0 = x;
        let ty0 = y;
        let tx1 = x.saturating_add(width as i32);
        let ty1 = y.saturating_add(height as i32);
        let cx = tx0 + (width as i32) / 2;
        let cy = ty0 + (height as i32) / 2;
        let mut rects: Vec<(i32, i32, i32, i32)> = Vec::new();
        let mut center_covered = false;
        let mut topmost_heavy = false;

        unsafe {
            let self_pid = GetCurrentProcessId();
            let mut cur = GetWindow(HWND(target_hwnd as *mut c_void), GW_HWNDPREV).ok();
            let mut guard_steps = 0usize;
            while let Some(h) = cur {
                guard_steps += 1;
                if guard_steps > 512 || h.is_invalid() {
                    break;
                }
                let next = GetWindow(h, GW_HWNDPREV).ok();
                let raw = h.0 as isize;
                if raw == overlay_hwnd {
                    cur = next;
                    continue;
                }
                let mut wpid = 0u32;
                let _ = GetWindowThreadProcessId(h, Some(&mut wpid));
                // Ignore our own overlay/close-chip helper windows and windows of the bound target app itself.
                if wpid == self_pid || (target_pid != 0 && wpid == target_pid) {
                    cur = next;
                    continue;
                }
                if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || is_window_cloaked(h) {
                    cur = next;
                    continue;
                }
                let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                // Ignore click-through transparent ambient overlays (e.g. NVIDIA GeForce Overlay,
                // Tauri/Electron companion pets, HUDs) that use WS_EX_TRANSPARENT + WS_EX_LAYERED/TOOLWINDOW.
                if (ex & WS_EX_TRANSPARENT.0) != 0
                    && ((ex & WS_EX_TOOLWINDOW.0) != 0 || (ex & WS_EX_LAYERED.0) != 0)
                {
                    cur = next;
                    continue;
                }
                let mut rc = RECT::default();
                if GetWindowRect(h, &mut rc).is_ok() {
                    let rw = rc.right - rc.left;
                    let rh = rc.bottom - rc.top;
                    if rw >= 12 && rh >= 12 {
                        let ix0 = rc.left.max(tx0);
                        let iy0 = rc.top.max(ty0);
                        let ix1 = rc.right.min(tx1);
                        let iy1 = rc.bottom.min(ty1);
                        if ix1 > ix0 && iy1 > iy0 {
                            if cx >= ix0 && cx < ix1 && cy >= iy0 && cy < iy1 {
                                center_covered = true;
                            }
                            let is_topmost = (ex & WS_EX_TOPMOST.0) != 0;
                            let overlap_area =
                                u64::from((ix1 - ix0) as u32) * u64::from((iy1 - iy0) as u32);
                            let total_area = (u64::from(width) * u64::from(height)).max(1);
                            if is_topmost && overlap_area * 100 >= total_area * 22 {
                                topmost_heavy = true;
                            }
                            rects.push((ix0, iy0, ix1, iy1));
                        }
                    }
                }
                cur = next;
            }
        }

        if rects.is_empty() {
            return (false, rects);
        }
        if center_covered || topmost_heavy {
            return (true, rects);
        }
        // Sample a fast 16×16 grid to compute exact union coverage ratio across multiple foreign windows.
        let mut covered_cells = 0u32;
        for gy in 0..16 {
            let py = ty0 + ((gy * 2 + 1) * height as i32) / 32;
            for gx in 0..16 {
                let px = tx0 + ((gx * 2 + 1) * width as i32) / 32;
                if rects
                    .iter()
                    .any(|&(x0, y0, x1, y1)| px >= x0 && px < x1 && py >= y0 && py < y1)
                {
                    covered_cells += 1;
                }
            }
        }
        let heavily_occluded = covered_cells >= 122; // >= ~48% area covered
        (heavily_occluded, rects)
    }

    #[allow(clippy::too_many_arguments)]
    fn finalize_visible_with_occlusion(
        hwnd: isize,
        pid: u32,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        options: guidekit_client::WindowFollowOptions,
        overlay_hwnd: isize,
    ) -> TargetStatus {
        if !options.hide_when_occluded {
            return TargetStatus::Visible {
                hwnd,
                x,
                y,
                width,
                height,
                occluders: Vec::new(),
            };
        }
        let (heavy, rects) = compute_target_occlusion(hwnd, pid, overlay_hwnd, x, y, width, height);
        if heavy {
            TargetStatus::Hidden { reason: "occluded" }
        } else {
            TargetStatus::Visible {
                hwnd,
                x,
                y,
                width,
                height,
                occluders: rects,
            }
        }
    }

    struct EnumPidState {
        pid: u32,
        exclude_hwnd: isize,
        best_primary: Option<(u64, isize, i32, i32, u32, u32)>,
        best_fallback: Option<(u64, isize, i32, i32, u32, u32)>,
        saw_minimized: bool,
        saw_cloaked: bool,
    }

    unsafe extern "system" fn enum_pid_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam.0 as *mut EnumPidState);
        let raw = hwnd.0 as isize;
        if raw == state.exclude_hwnd {
            return BOOL(1);
        }
        let mut wpid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut wpid));
        if wpid != state.pid {
            return BOOL(1);
        }
        if IsIconic(hwnd).as_bool() {
            state.saw_minimized = true;
            return BOOL(1);
        }
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        if is_window_cloaked(hwnd) {
            state.saw_cloaked = true;
            return BOOL(1);
        }
        if let Some((x, y, w, h)) = window_client_screen_rect(raw) {
            let area = u64::from(w) * u64::from(h);
            if !is_tool_window(hwnd) && !is_owned_window(hwnd) && w >= 64 && h >= 64 {
                if state.best_primary.map(|b| area > b.0).unwrap_or(true) {
                    state.best_primary = Some((area, raw, x, y, w, h));
                }
            } else if w >= 32 && h >= 32 && state.best_fallback.map(|b| area > b.0).unwrap_or(true)
            {
                state.best_fallback = Some((area, raw, x, y, w, h));
            }
        }
        BOOL(1)
    }

    /// Poll a bound target (`pid` and/or `preferred_hwnd`) for product-onboarding
    /// window tracking: follow move/resize, auto-hide on minimize/cloak/unfocus,
    /// multi-window PID resolution, and clean exit detection.
    pub fn poll_target(
        pid: Option<u32>,
        preferred_hwnd: Option<isize>,
        options: guidekit_client::WindowFollowOptions,
        overlay_hwnd: isize,
    ) -> TargetStatus {
        unsafe {
            if let Some(target_pid) = pid {
                if !process_is_alive(target_pid) {
                    return TargetStatus::Exited;
                }
                let fg = GetForegroundWindow();
                let fg_raw = fg.0 as isize;
                if options.hide_when_unfocused && !fg.is_invalid() && fg_raw != overlay_hwnd {
                    let mut fg_pid = 0u32;
                    let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                    if fg_pid != target_pid {
                        return TargetStatus::Hidden {
                            reason: "unfocused",
                        };
                    }
                }
                // 1. If the user focused a visible primary window of the bound PID, follow it!
                if !fg.is_invalid()
                    && fg_raw != overlay_hwnd
                    && !IsIconic(fg).as_bool()
                    && IsWindowVisible(fg).as_bool()
                    && !is_window_cloaked(fg)
                    && !is_tool_window(fg)
                {
                    let mut fg_pid = 0u32;
                    let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                    if fg_pid == target_pid {
                        if let Some((x, y, w, h)) = window_client_screen_rect(fg_raw) {
                            if w >= 120 && h >= 80 {
                                return finalize_visible_with_occlusion(
                                    fg_raw,
                                    target_pid,
                                    x,
                                    y,
                                    w,
                                    h,
                                    options,
                                    overlay_hwnd,
                                );
                            }
                        }
                    }
                }
                // 2. Reuse preferred HWND if still valid and visible on this desktop.
                if let Some(pref) = preferred_hwnd {
                    let ph = HWND(pref as *mut c_void);
                    if pref != overlay_hwnd && IsWindow(Some(ph)).as_bool() {
                        let mut ppid = 0u32;
                        let _ = GetWindowThreadProcessId(ph, Some(&mut ppid));
                        if ppid == target_pid
                            && !IsIconic(ph).as_bool()
                            && IsWindowVisible(ph).as_bool()
                            && !is_window_cloaked(ph)
                        {
                            if let Some((x, y, w, h)) = window_client_screen_rect(pref) {
                                if w >= 64 && h >= 64 {
                                    return finalize_visible_with_occlusion(
                                        pref,
                                        target_pid,
                                        x,
                                        y,
                                        w,
                                        h,
                                        options,
                                        overlay_hwnd,
                                    );
                                }
                            }
                        }
                    }
                }
                // 3. Dynamically enumerate top-level windows belonging to `target_pid`.
                let mut st = EnumPidState {
                    pid: target_pid,
                    exclude_hwnd: overlay_hwnd,
                    best_primary: None,
                    best_fallback: None,
                    saw_minimized: false,
                    saw_cloaked: false,
                };
                let _ = EnumWindows(
                    Some(enum_pid_windows_proc),
                    LPARAM((&mut st as *mut EnumPidState) as isize),
                );
                if let Some((_, hwnd, x, y, width, height)) = st.best_primary.or(st.best_fallback) {
                    return finalize_visible_with_occlusion(
                        hwnd,
                        target_pid,
                        x,
                        y,
                        width,
                        height,
                        options,
                        overlay_hwnd,
                    );
                }
                if !options.follow_visibility {
                    return TargetStatus::Hidden {
                        reason: "no_visible_window",
                    };
                }
                if st.saw_minimized {
                    return TargetStatus::Hidden {
                        reason: "minimized",
                    };
                }
                if st.saw_cloaked {
                    return TargetStatus::Hidden { reason: "cloaked" };
                }
                return TargetStatus::Hidden {
                    reason: "invisible",
                };
            }

            // Explicit HWND binding without PID.
            if let Some(raw_hwnd) = preferred_hwnd {
                let hwnd = HWND(raw_hwnd as *mut c_void);
                if !IsWindow(Some(hwnd)).as_bool() {
                    return TargetStatus::Exited;
                }
                if options.hide_when_unfocused {
                    let fg = GetForegroundWindow();
                    if !fg.is_invalid() && fg.0 as isize != overlay_hwnd {
                        let mut fg_pid = 0u32;
                        let mut tgt_pid = 0u32;
                        let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
                        let _ = GetWindowThreadProcessId(hwnd, Some(&mut tgt_pid));
                        if fg_pid != tgt_pid {
                            return TargetStatus::Hidden {
                                reason: "unfocused",
                            };
                        }
                    }
                }
                if options.follow_visibility {
                    if IsIconic(hwnd).as_bool() {
                        return TargetStatus::Hidden {
                            reason: "minimized",
                        };
                    }
                    if !IsWindowVisible(hwnd).as_bool() {
                        return TargetStatus::Hidden {
                            reason: "invisible",
                        };
                    }
                    if is_window_cloaked(hwnd) {
                        return TargetStatus::Hidden { reason: "cloaked" };
                    }
                }
                let mut tgt_pid = 0u32;
                let _ = GetWindowThreadProcessId(hwnd, Some(&mut tgt_pid));
                return match window_client_screen_rect(raw_hwnd) {
                    Some((x, y, width, height)) => finalize_visible_with_occlusion(
                        raw_hwnd,
                        tgt_pid,
                        x,
                        y,
                        width,
                        height,
                        options,
                        overlay_hwnd,
                    ),
                    None => TargetStatus::Hidden {
                        reason: "zero_size",
                    },
                };
            }

            TargetStatus::Hidden { reason: "unbound" }
        }
    }

    /// Occlusion-proof capture of a target window via `PrintWindow(PW_RENDERFULLCONTENT)`,
    /// cropped to its client area with even dimensions.
    pub fn capture_window_client_bgra(
        target_hwnd: isize,
        out_w: u32,
        out_h: u32,
        dst: &mut Vec<u8>,
    ) -> bool {
        let hwnd = HWND(target_hwnd as *mut c_void);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return false;
            }
            let mut win_rc = RECT::default();
            let mut cli_rc = RECT::default();
            if GetWindowRect(hwnd, &mut win_rc).is_err()
                || GetClientRect(hwnd, &mut cli_rc).is_err()
            {
                return false;
            }
            let mut cli_tl = POINT { x: 0, y: 0 };
            let _ = ClientToScreen(hwnd, &mut cli_tl);
            let win_w = (win_rc.right - win_rc.left).max(1);
            let win_h = (win_rc.bottom - win_rc.top).max(1);
            let off_x = (cli_tl.x - win_rc.left).max(0) as u32;
            let off_y = (cli_tl.y - win_rc.top).max(0) as u32;

            let screen_dc = GetDC(None);
            if screen_dc.is_invalid() {
                return false;
            }
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if mem_dc.is_invalid() {
                let _ = ReleaseDC(None, screen_dc);
                return false;
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: win_w,
                    biHeight: -win_h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let dib: HBITMAP =
                match CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                    Ok(h) => h,
                    Err(_) => {
                        let _ = DeleteDC(mem_dc);
                        let _ = ReleaseDC(None, screen_dc);
                        return false;
                    }
                };
            let old = SelectObject(mem_dc, dib.into());
            let ok = PrintWindow(hwnd, mem_dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
            let stride = (win_w as usize) * 4;
            let out_stride = (out_w as usize) * 4;
            dst.resize(out_stride * out_h as usize, 0);
            if ok && !bits.is_null() {
                let src_slice =
                    std::slice::from_raw_parts(bits as *const u8, stride * win_h as usize);
                for y in 0..out_h as usize {
                    let sy = (off_y as usize + y).min(win_h as usize - 1);
                    let sx_start = (off_x as usize).min(win_w as usize - 1);
                    let copy_px = (out_w as usize).min(win_w as usize - sx_start);
                    let src_off = sy * stride + sx_start * 4;
                    let dst_off = y * out_stride;
                    dst[dst_off..dst_off + copy_px * 4]
                        .copy_from_slice(&src_slice[src_off..src_off + copy_px * 4]);
                    for px in 0..copy_px {
                        dst[dst_off + px * 4 + 3] = 255;
                    }
                }
            }
            SelectObject(mem_dc, old);
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            ok
        }
    }

    pub struct DCompOverlay {
        hwnd: HWND,
        last_x: i32,
        last_y: i32,
        width: u32,
        height: u32,
        visible: bool,
        topmost: bool,
        last_occluders: Vec<(i32, i32, i32, i32)>,
        d3d_device: ID3D11Device,
        d3d_context: ID3D11DeviceContext,
        swap_chain: IDXGISwapChain1,
        d2d_factory: ID2D1Factory1,
        _d2d_device: ID2D1Device,
        d2d_ctx: ID2D1DeviceContext,
        target_bitmap: ID2D1Bitmap1,
        pre_ink_bitmap: ID2D1Bitmap1,
        board_ink_bitmap: ID2D1Bitmap1,
        staging_tex: Option<ID3D11Texture2D>,
        dcomp_device: IDCompositionDevice,
        _dcomp_target: IDCompositionTarget,
        _dcomp_visual: IDCompositionVisual,
        effect_group: IDCompositionEffectGroup,
        dwrite: IDWriteFactory,
        pointer_trails: HashMap<String, Vec<(f32, f32, f64)>>,
        sprite_cache: RefCell<HashMap<String, Option<ID2D1Bitmap1>>>,
        pub adapter_name: String,
        pub dirty_pixels_uploaded: u64,
        pub full_pixels_budget: u64,
    }

    impl DCompOverlay {
        pub fn create(
            x: i32,
            y: i32,
            width: u32,
            height: u32,
            visible: bool,
            topmost: bool,
        ) -> Result<Self, String> {
            init_thread_dpi_and_com();
            let width = width.max(16);
            let height = height.max(16);
            unsafe {
                let hinst = overlay_module_handle()?;
                REGISTER_CLASS.call_once(|| {
                    let wc = WNDCLASSW {
                        lpfnWndProc: Some(overlay_wnd_proc),
                        hInstance: hinst.into(),
                        lpszClassName: OVERLAY_CLASS,
                        ..Default::default()
                    };
                    let _ = RegisterClassW(&wc);
                    let wc_chip = WNDCLASSW {
                        lpfnWndProc: Some(close_chip_wnd_proc),
                        hInstance: hinst.into(),
                        lpszClassName: CLOSE_CHIP_CLASS,
                        ..Default::default()
                    };
                    let _ = RegisterClassW(&wc_chip);
                });

                let mut ex_style = WS_EX_LAYERED
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOREDIRECTIONBITMAP;
                if topmost {
                    ex_style |= WS_EX_TOPMOST;
                }
                let hwnd = CreateWindowExW(
                    ex_style,
                    OVERLAY_CLASS,
                    w!("GuideKit GPU Overlay"),
                    WS_POPUP,
                    x,
                    y,
                    width as i32,
                    height as i32,
                    None,
                    None,
                    Some(hinst.into()),
                    None,
                )
                .map_err(|e| format!("CreateWindowExW: {e}"))?;

                if visible {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }

                let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
                let mut d3d_device: Option<ID3D11Device> = None;
                let mut d3d_context: Option<ID3D11DeviceContext> = None;
                let mut hr = D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    windows::Win32::Foundation::HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut d3d_device),
                    None,
                    Some(&mut d3d_context),
                );
                if hr.is_err() {
                    hr = D3D11CreateDevice(
                        None,
                        D3D_DRIVER_TYPE_WARP,
                        windows::Win32::Foundation::HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        Some(&levels),
                        D3D11_SDK_VERSION,
                        Some(&mut d3d_device),
                        None,
                        Some(&mut d3d_context),
                    );
                }
                hr.map_err(|e| format!("D3D11CreateDevice: {e}"))?;
                let d3d_device = d3d_device.ok_or("missing ID3D11Device")?;
                let d3d_context = d3d_context.ok_or("missing ID3D11DeviceContext")?;
                let dxgi_device: IDXGIDevice = d3d_device
                    .cast()
                    .map_err(|e| format!("cast IDXGIDevice: {e}"))?;

                let adapter_name = dxgi_device
                    .GetAdapter()
                    .and_then(|a: IDXGIAdapter| a.GetDesc())
                    .map(|d| {
                        let len = d
                            .Description
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(d.Description.len());
                        String::from_utf16_lossy(&d.Description[..len])
                    })
                    .unwrap_or_else(|_| "Direct3D11".into());

                let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                    .map_err(|e| format!("CreateDXGIFactory2: {e}"))?;
                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: width,
                    Height: height,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    Stereo: false.into(),
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    Flags: 0,
                };
                let swap_chain = dxgi_factory
                    .CreateSwapChainForComposition(&dxgi_device, &desc, None)
                    .map_err(|e| format!("CreateSwapChainForComposition: {e}"))?;

                let d2d_factory: ID2D1Factory1 =
                    D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                        .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
                let d2d_device = d2d_factory
                    .CreateDevice(&dxgi_device)
                    .map_err(|e| format!("D2D1::CreateDevice: {e}"))?;
                let d2d_ctx = d2d_device
                    .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                    .map_err(|e| format!("CreateDeviceContext: {e}"))?;
                d2d_ctx.SetUnitMode(D2D1_UNIT_MODE_PIXELS);

                let (target_bitmap, pre_ink_bitmap, board_ink_bitmap) =
                    create_bitmaps(&swap_chain, &d2d_ctx, width, height)?;

                let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)
                    .map_err(|e| format!("DCompositionCreateDevice: {e}"))?;
                let dcomp_target = dcomp_device
                    .CreateTargetForHwnd(hwnd, true)
                    .map_err(|e| format!("CreateTargetForHwnd: {e}"))?;
                let dcomp_visual = dcomp_device
                    .CreateVisual()
                    .map_err(|e| format!("CreateVisual: {e}"))?;
                let effect_group = dcomp_device
                    .CreateEffectGroup()
                    .map_err(|e| format!("CreateEffectGroup: {e}"))?;
                effect_group
                    .SetOpacity2(1.0)
                    .map_err(|e| format!("SetOpacity2: {e}"))?;
                dcomp_visual
                    .SetEffect(&effect_group)
                    .map_err(|e| format!("SetEffect: {e}"))?;
                dcomp_visual
                    .SetContent(&swap_chain)
                    .map_err(|e| format!("SetContent: {e}"))?;
                dcomp_target
                    .SetRoot(&dcomp_visual)
                    .map_err(|e| format!("SetRoot: {e}"))?;
                dcomp_device
                    .Commit()
                    .map_err(|e| format!("DComp::Commit: {e}"))?;

                let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                    .map_err(|e| format!("DWriteCreateFactory: {e}"))?;

                // Configure crisp HiDPI grayscale antialiasing + enhanced contrast symmetric
                // hinting so CJK and Latin glyphs stay razor-sharp on transparent premul DComp.
                d2d_ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                if let Ok(params) = dwrite.CreateCustomRenderingParams(
                    1.8,
                    0.55,
                    0.0,
                    DWRITE_PIXEL_GEOMETRY_FLAT,
                    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                ) {
                    d2d_ctx.SetTextRenderingParams(&params);
                }

                Ok(Self {
                    hwnd,
                    last_x: x,
                    last_y: y,
                    width,
                    height,
                    visible,
                    topmost,
                    last_occluders: Vec::new(),
                    d3d_device,
                    d3d_context,
                    swap_chain,
                    d2d_factory,
                    _d2d_device: d2d_device,
                    d2d_ctx,
                    target_bitmap,
                    pre_ink_bitmap,
                    board_ink_bitmap,
                    staging_tex: None,
                    dcomp_device,
                    _dcomp_target: dcomp_target,
                    _dcomp_visual: dcomp_visual,
                    effect_group,
                    dwrite,
                    pointer_trails: HashMap::new(),
                    sprite_cache: RefCell::new(HashMap::new()),
                    adapter_name,
                    dirty_pixels_uploaded: 0,
                    full_pixels_budget: 0,
                })
            }
        }

        pub fn pump_messages(&self) {
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }

        pub fn set_capture_hint(&self, hint: CaptureHint) {
            unsafe {
                let affinity = match hint {
                    CaptureHint::Exclude => WDA_EXCLUDEFROMCAPTURE,
                    CaptureHint::Include => WDA_NONE,
                };
                let _ = SetWindowDisplayAffinity(self.hwnd, affinity);
            }
        }

        pub fn set_gpu_opacity(&self, opacity: f32) {
            unsafe {
                let _ = self.effect_group.SetOpacity2(opacity.clamp(0.0, 1.0));
                let _ = self.dcomp_device.Commit();
            }
        }

        pub fn overlay_hwnd(&self) -> isize {
            self.hwnd.0 as isize
        }

        pub fn hwnd(&self) -> HWND {
            self.hwnd
        }

        pub fn position(&self) -> (i32, i32) {
            (self.last_x, self.last_y)
        }

        /// Clip out every foreign screen rectangle partially overlapping our bound target
        /// using Win32 `CreateRectRgn` + `CombineRgn(RGN_DIFF)` + `SetWindowRgn`, so
        /// zero overlay pixels ever bleed onto another window sitting above the target!
        /// Returns `true` if the clip region actually changed.
        pub fn apply_occlusion_clip(
            &mut self,
            occluders: &[(i32, i32, i32, i32)],
            ox: i32,
            oy: i32,
        ) -> bool {
            let local: Vec<(i32, i32, i32, i32)> = occluders
                .iter()
                .map(|&(x0, y0, x1, y1)| {
                    (
                        (x0 - ox).clamp(0, self.width as i32),
                        (y0 - oy).clamp(0, self.height as i32),
                        (x1 - ox).clamp(0, self.width as i32),
                        (y1 - oy).clamp(0, self.height as i32),
                    )
                })
                .filter(|&(x0, y0, x1, y1)| x1 > x0 && y1 > y0)
                .collect();
            if local == self.last_occluders {
                return false;
            }
            self.last_occluders = local.clone();
            unsafe {
                if local.is_empty() {
                    let _ = SetWindowRgn(self.hwnd, None, true);
                } else {
                    let base = CreateRectRgn(0, 0, self.width as i32, self.height as i32);
                    if !base.is_invalid() {
                        for (x0, y0, x1, y1) in local {
                            let sub = CreateRectRgn(x0, y0, x1, y1);
                            if !sub.is_invalid() {
                                let _ = CombineRgn(Some(base), Some(base), Some(sub), RGN_DIFF);
                                let _ = DeleteObject(sub.into());
                            }
                        }
                        // SetWindowRgn takes ownership of `base` on success.
                        if SetWindowRgn(self.hwnd, Some(base), true) == 0 {
                            let _ = DeleteObject(base.into());
                        }
                    }
                }
            }
            true
        }

        #[allow(dead_code)]
        pub fn is_visible(&self) -> bool {
            self.visible
        }

        pub fn set_visible(&mut self, visible: bool) {
            if self.visible == visible {
                return;
            }
            self.visible = visible;
            unsafe {
                let _ = ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }

        #[allow(dead_code)]
        pub fn set_interactive_round_region(&self, rect: Option<(i32, i32, i32, i32, i32)>) {
            unsafe {
                match rect {
                    Some((x1, y1, x2, y2, r)) => {
                        let rgn = CreateRoundRectRgn(x1, y1, x2, y2, r, r);
                        if !rgn.is_invalid() {
                            let _ = SetWindowRgn(self.hwnd, Some(rgn), true);
                        }
                    }
                    None => {
                        let _ = SetWindowRgn(self.hwnd, None, true);
                    }
                }
            }
        }

        /// Synchronize overlay position, size, and Z-order against a bound target window.
        ///
        /// When `follow_z_order` is `true` and `target_hwnd` is provided, the overlay
        /// anchors directly above `target_hwnd` in the normal Z-order instead of stealing
        /// global `HWND_TOPMOST`, so switching to another application naturally covers the
        /// onboarding overlay. Returns `(moved, resized)`.
        pub fn sync_target_window(
            &mut self,
            target_hwnd: Option<isize>,
            x: i32,
            y: i32,
            width: u32,
            height: u32,
            follow_z_order: bool,
        ) -> Result<(bool, bool), String> {
            let width = width.max(16);
            let height = height.max(16);
            let moved = x != self.last_x || y != self.last_y;
            let resized = width != self.width || height != self.height;
            let was_hidden = !self.visible;

            unsafe {
                let insert_after: HWND = if follow_z_order {
                    if let Some(raw_t) = target_hwnd {
                        let target = HWND(raw_t as *mut c_void);
                        let target_topmost =
                            (GetWindowLongW(target, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0;
                        if !target_topmost && self.topmost {
                            let _ = SetWindowPos(
                                self.hwnd,
                                Some(HWND_NOTOPMOST),
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                            );
                            self.topmost = false;
                        } else if target_topmost && !self.topmost {
                            self.topmost = true;
                        }
                        // Walk upward from target to find the window directly above it (skipping self).
                        let mut above = GetWindow(target, GW_HWNDPREV).ok();
                        while let Some(a) = above {
                            if a == self.hwnd {
                                above = GetWindow(a, GW_HWNDPREV).ok();
                            } else {
                                break;
                            }
                        }
                        match above {
                            Some(a) if !a.is_invalid() => a,
                            _ if target_topmost => HWND_TOPMOST,
                            _ => HWND_TOP,
                        }
                    } else {
                        self.topmost = true;
                        HWND_TOPMOST
                    }
                } else {
                    self.topmost = true;
                    HWND_TOPMOST
                };

                // Check whether Z-order already places `self.hwnd` directly above `target_hwnd`.
                let z_ok = if follow_z_order {
                    target_hwnd
                        .map(|raw_t| {
                            let target = HWND(raw_t as *mut c_void);
                            GetWindow(self.hwnd, GW_HWNDNEXT)
                                .map(|next| next == target)
                                .unwrap_or(false)
                        })
                        .unwrap_or(true)
                } else {
                    self.topmost
                };

                if moved || resized || was_hidden || !z_ok {
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(insert_after),
                        x,
                        y,
                        width as i32,
                        height as i32,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                    );
                    self.last_x = x;
                    self.last_y = y;
                    self.visible = true;
                }

                if resized {
                    self.d2d_ctx.SetTarget(None);
                    self.staging_tex = None;
                    let placeholder = self
                        .d2d_ctx
                        .CreateBitmap(
                            D2D_SIZE_U {
                                width: 1,
                                height: 1,
                            },
                            None,
                            0,
                            &D2D1_BITMAP_PROPERTIES1 {
                                pixelFormat: D2D1_PIXEL_FORMAT {
                                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                                },
                                dpiX: 96.0,
                                dpiY: 96.0,
                                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                                ..Default::default()
                            },
                        )
                        .map_err(|e| format!("placeholder bitmap: {e}"))?;
                    self.target_bitmap = placeholder;
                    self.swap_chain
                        .ResizeBuffers(
                            2,
                            width,
                            height,
                            DXGI_FORMAT_B8G8R8A8_UNORM,
                            DXGI_SWAP_CHAIN_FLAG(0),
                        )
                        .map_err(|e| format!("ResizeBuffers: {e}"))?;
                    let (tb, pb, bb) =
                        create_bitmaps(&self.swap_chain, &self.d2d_ctx, width, height)?;
                    self.target_bitmap = tb;
                    self.pre_ink_bitmap = pb;
                    self.board_ink_bitmap = bb;
                    self.width = width;
                    self.height = height;
                }
            }
            Ok((moved, resized))
        }

        #[allow(dead_code)]
        pub fn sync_bounds(
            &mut self,
            x: i32,
            y: i32,
            width: u32,
            height: u32,
        ) -> Result<(), String> {
            self.sync_target_window(None, x, y, width, height, false)?;
            Ok(())
        }

        /// Clear both GPU ink bitmaps cleanly when switching to a new scene.
        pub fn clear_ink_bitmaps(
            &mut self,
            pre_buf: &RasterBuffer,
            board_buf: &RasterBuffer,
        ) -> Result<(), String> {
            let full = DirtyRect {
                x: 0,
                y: 0,
                width: self.width,
                height: self.height,
            };
            unsafe {
                self.upload_rect(&self.pre_ink_bitmap.clone(), pre_buf, full)?;
                self.upload_rect(&self.board_ink_bitmap.clone(), board_buf, full)?;
            }
            Ok(())
        }

        unsafe fn upload_rect(
            &mut self,
            dst_bmp: &ID2D1Bitmap1,
            src: &RasterBuffer,
            rect: DirtyRect,
        ) -> Result<(), String> {
            debug_assert_eq!(src.format(), PixelFormat::Bgra8Premul);
            if rect.is_empty() {
                return Ok(());
            }
            let rx = rect.x.min(self.width);
            let ry = rect.y.min(self.height);
            let rx1 = (rect.x + rect.width).min(self.width);
            let ry1 = (rect.y + rect.height).min(self.height);
            if rx1 <= rx || ry1 <= ry {
                return Ok(());
            }
            let d2d_rect = D2D_RECT_U {
                left: rx,
                top: ry,
                right: rx1,
                bottom: ry1,
            };
            let stride = src.stride() as u32;
            let offset = (ry as usize) * src.stride() + (rx as usize) * 4;
            let ptr = src.data().as_ptr().add(offset) as *const c_void;
            dst_bmp
                .CopyFromMemory(Some(&d2d_rect), ptr, stride)
                .map_err(|e| format!("CopyFromMemory: {e}"))?;
            self.dirty_pixels_uploaded += u64::from(rx1 - rx) * u64::from(ry1 - ry);
            Ok(())
        }

        /// High-speed 60–120 FPS hybrid GPU frame:
        /// 1. Uploads ONLY tiny incremental ink tip dirty rects (`< 1%` of canvas).
        /// 2. Draws ALL vector primitives, spotlights, whiteboards, marching-ants
        ///    marquees, platters, replies, notes, callouts, ripples, pointers, and
        ///    DirectWrite typography 100% natively on the RTX 5080 GPU.
        /// 3. Presents via DirectComposition swap chain (`Present(1, 0)` VSync).
        #[allow(clippy::too_many_arguments)]
        pub fn present_gpu_frame(
            &mut self,
            pre_ink: &RasterBuffer,
            pre_dirty: DirtyRect,
            board_ink: &RasterBuffer,
            board_dirty: DirtyRect,
            frame: Option<&RenderFrame>,
            elapsed_s: f64,
            dpr: f32,
            hud: Option<&str>,
            eraser_tip: Option<ActiveEraserTip>,
            vsync: bool,
            readback_bgra: Option<&mut Vec<u8>>,
        ) -> Result<(), String> {
            self.full_pixels_budget += u64::from(self.width) * u64::from(self.height);
            self.update_pointer_trails(frame, elapsed_s);

            unsafe {
                let pb = self.pre_ink_bitmap.clone();
                let bb = self.board_ink_bitmap.clone();
                self.upload_rect(&pb, pre_ink, pre_dirty)?;
                self.upload_rect(&bb, board_ink, board_dirty)?;

                self.d2d_ctx.SetTarget(&self.target_bitmap);
                self.d2d_ctx.BeginDraw();
                self.d2d_ctx.Clear(Some(&D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }));

                let full_f = D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: self.width as f32,
                    bottom: self.height as f32,
                };

                if let Some(f) = frame {
                    // Pass 1: Spotlights under everything else (hardware D2D1 geometry exclude).
                    for item in &f.items {
                        if let RenderedMark::Spotlight {
                            hole, radius, dim, ..
                        } = item
                        {
                            self.draw_gpu_scrim_with_hole(
                                Bounds {
                                    x: hole.x * dpr,
                                    y: hole.y * dpr,
                                    width: hole.width * dpr,
                                    height: hole.height * dpr,
                                },
                                *radius * dpr,
                                *dim,
                            );
                        }
                    }

                    // Pass 2: Pre-board non-ink vector geometry.
                    let mut has_whiteboard = false;
                    for item in &f.items {
                        if matches!(item, RenderedMark::Whiteboard { .. }) {
                            has_whiteboard = true;
                            break;
                        }
                        self.draw_gpu_vector_mark(f, item, elapsed_s, dpr);
                    }

                    // Pass 3: Pre-board incremental Beer-Lambert / Chisel ink bitmap.
                    self.d2d_ctx.DrawBitmap(
                        &self.pre_ink_bitmap,
                        Some(&full_f),
                        1.0,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        Some(&full_f),
                        None,
                    );

                    // Pass 4: Whiteboard(s) + on-board incremental ink + remaining marks.
                    if has_whiteboard {
                        let mut past_wb = false;
                        for item in &f.items {
                            if let RenderedMark::Whiteboard { .. } = item {
                                self.draw_gpu_whiteboard(f, item, elapsed_s, dpr);
                                past_wb = true;
                            } else if past_wb {
                                self.draw_gpu_vector_mark(f, item, elapsed_s, dpr);
                            }
                        }
                        // Draw on-board incremental ink (with intact eraser!) cleanly on top of whiteboard paper.
                        self.d2d_ctx.DrawBitmap(
                            &self.board_ink_bitmap,
                            Some(&full_f),
                            1.0,
                            D2D1_INTERPOLATION_MODE_LINEAR,
                            Some(&full_f),
                            None,
                        );
                    }

                    // Pass 5: Crisp DirectWrite typography on top of everything.
                    self.draw_typography(f, elapsed_s, dpr);

                    // Pass 5.5: Companion pointer always floats cleanly above wet ink & cards.
                    for item in &f.items {
                        if matches!(item, RenderedMark::Pointer { .. }) {
                            self.draw_gpu_pointer(f, item, elapsed_s, dpr);
                        }
                    }

                    // Pass 6: Tactile tilted pink/white rubber eraser head while erasing!
                    if let Some(tip) = eraser_tip {
                        self.draw_gpu_eraser_head(tip, dpr);
                    }
                }

                if let Some(hud_text) = hud {
                    if !hud_text.trim().is_empty() {
                        self.draw_hud_pill(hud_text, dpr);
                    }
                }

                self.d2d_ctx
                    .EndDraw(None, None)
                    .map_err(|e| format!("EndDraw: {e}"))?;

                if let Some(out) = readback_bgra {
                    self.readback_backbuffer(out)?;
                }

                self.swap_chain
                    .Present(if vsync { 1 } else { 0 }, DXGI_PRESENT(0))
                    .ok()
                    .map_err(|e| format!("Present: {e}"))?;
                self.dcomp_device
                    .Commit()
                    .map_err(|e| format!("DComp::Commit: {e}"))?;
            }
            Ok(())
        }

        unsafe fn draw_gpu_scrim_with_hole(&self, hole: Bounds, radius: f32, dim: f32) {
            if dim <= 0.005 {
                return;
            }
            let dim = dim.clamp(0.0, 0.9);
            // Smooth multi-band feathered spotlight (zero hard sticker edge!).
            let feather = (36.0_f32)
                .min(hole.width * 0.45)
                .min(hole.height * 0.45)
                .max(16.0);
            let outer = Bounds {
                x: hole.x - feather,
                y: hole.y - feather,
                width: hole.width + feather * 2.0,
                height: hole.height + feather * 2.0,
            };
            let full = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: self.width as f32,
                bottom: self.height as f32,
            };
            let outer_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: outer.x,
                    top: outer.y,
                    right: outer.x + outer.width,
                    bottom: outer.y + outer.height,
                },
                radiusX: radius + feather,
                radiusY: radius + feather,
            };
            // 1. Fill everything beyond `hole + feather` at full `dim` opacity.
            if let (Ok(rect_g), Ok(hole_g), Ok(path_g), Some(brush)) = (
                self.d2d_factory.CreateRectangleGeometry(&full),
                self.d2d_factory.CreateRoundedRectangleGeometry(&outer_rr),
                self.d2d_factory.CreatePathGeometry(),
                self.make_brush(Rgba {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: dim,
                }),
            ) {
                if let Ok(sink) = path_g.Open() {
                    let rg: ID2D1Geometry = rect_g.into();
                    let hg: ID2D1Geometry = hole_g.into();
                    if rg
                        .CombineWithGeometry(&hg, D2D1_COMBINE_MODE_EXCLUDE, None, 0.25, &sink)
                        .is_ok()
                        && sink.Close().is_ok()
                    {
                        self.d2d_ctx.FillGeometry(&path_g, &brush, None);
                    }
                }
            }
            // 2. Band-free 1-px-step smoothstep feathered transition across `[0, feather]` (ZERO overlap rings!).
            let bands = (feather.ceil() as usize).clamp(16, 48);
            let step = feather / bands as f32;
            for i in 0..bands {
                let u = (i as f32 + 0.5) / bands as f32;
                let smooth = u * u * (3.0 - 2.0 * u);
                let a = dim * smooth;
                if a <= 0.002 {
                    continue;
                }
                let expand = (i as f32 + 0.5) * step;
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: hole.x - expand,
                        top: hole.y - expand,
                        right: hole.x + hole.width + expand,
                        bottom: hole.y + hole.height + expand,
                    },
                    radiusX: radius + expand,
                    radiusY: radius + expand,
                };
                if let Some(b) = self.make_brush(Rgba {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a,
                }) {
                    self.d2d_ctx.DrawRoundedRectangle(&rr, &b, step, None);
                }
            }
            // 3. Whisper-soft focus rim (no harsh wireframe box).
            let rim_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: hole.x,
                    top: hole.y,
                    right: hole.x + hole.width,
                    bottom: hole.y + hole.height,
                },
                radiusX: radius,
                radiusY: radius,
            };
            if let Some(rb) = self.make_brush(Rgba::WHITE.with_alpha(0.06)) {
                self.d2d_ctx.DrawRoundedRectangle(&rim_rr, &rb, 1.0, None);
            }
        }

        unsafe fn draw_gpu_soft_shadow(&self, rect: Bounds, radius: f32, spread: f32, alpha: f32) {
            let layers = [
                (0.18, 0.14),
                (0.38, 0.11),
                (0.62, 0.08),
                (0.90, 0.05),
                (1.25, 0.025),
            ];
            for (mul, a) in layers {
                let s = spread * mul;
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: rect.x - s * 0.65,
                        top: rect.y - s * 0.35 + s * 0.35,
                        right: rect.x + rect.width + s * 0.65,
                        bottom: rect.y + rect.height + s * 0.95,
                    },
                    radiusX: radius + s * 0.5,
                    radiusY: radius + s * 0.5,
                };
                if let Some(b) = self.make_brush(Rgba {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: a * alpha,
                }) {
                    self.d2d_ctx.FillRoundedRectangle(&rr, &b);
                }
            }
        }

        unsafe fn make_dash_style(&self, dashes: &[f32], offset: f32) -> Option<ID2D1StrokeStyle> {
            let props = D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_FLAT,
                endCap: D2D1_CAP_STYLE_FLAT,
                dashCap: D2D1_CAP_STYLE_FLAT,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 4.0,
                dashStyle: D2D1_DASH_STYLE_CUSTOM,
                dashOffset: offset,
                transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
            };
            self.d2d_factory
                .CreateStrokeStyle(&props, Some(dashes))
                .ok()
                .map(Into::into)
        }

        unsafe fn make_round_style(&self) -> Option<ID2D1StrokeStyle> {
            let props = D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 4.0,
                transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
                ..Default::default()
            };
            self.d2d_factory
                .CreateStrokeStyle(&props, None)
                .ok()
                .map(Into::into)
        }

        unsafe fn draw_gpu_whiteboard(
            &self,
            frame: &RenderFrame,
            item: &RenderedMark,
            elapsed_s: f64,
            dpr: f32,
        ) {
            let RenderedMark::Whiteboard {
                bounds,
                title,
                paper,
                background,
                border,
                radius,
                pull_out,
                dim_outside,
                dismissible,
                ..
            } = item
            else {
                return;
            };
            let sweep = if *pull_out {
                critically_damped_ease((elapsed_s / 0.34).clamp(0.0, 1.0), 7.0) as f32
            } else {
                1.0
            };
            let s = 0.28 + 0.72 * sweep;
            let active = Bounds {
                x: bounds.x * dpr,
                y: (bounds.y + bounds.height * (1.0 - s) * 0.10) * dpr,
                width: (bounds.width * s * dpr).max(16.0),
                height: (bounds.height * s * dpr).max(16.0),
            };
            let r = (*radius * dpr)
                .min(active.width * 0.5)
                .min(active.height * 0.5);
            if *dim_outside > 0.005 {
                self.draw_gpu_scrim_with_hole(active, r, *dim_outside * sweep);
            }
            self.draw_gpu_soft_shadow(active, r, 16.0 * dpr, 0.95);

            let bg_c = Rgba::from_hex(background, 1.0);
            let brd_c = Rgba::from_hex(border, 0.8);
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: active.x,
                    top: active.y,
                    right: active.x + active.width,
                    bottom: active.y + active.height,
                },
                radiusX: r,
                radiusY: r,
            };
            if let Some(bg_b) = self.make_brush(bg_c) {
                self.d2d_ctx.FillRoundedRectangle(&rr, &bg_b);
            }

            let is_light = (0.299 * bg_c.r + 0.587 * bg_c.g + 0.114 * bg_c.b) > 0.55;
            let header_h = if title.is_some() {
                36.0 * frame.scale * dpr
            } else {
                0.0
            };
            if title.is_some() && active.height > header_h + 12.0 {
                let sep_col = if is_light {
                    Rgba::from_rgba8(20, 26, 38, 36)
                } else {
                    Rgba::WHITE.with_alpha(0.14)
                };
                if let Some(sb) = self.make_brush(sep_col) {
                    self.d2d_ctx.DrawLine(
                        v2(active.x + 12.0 * dpr, active.y + header_h),
                        v2(active.x + active.width - 12.0 * dpr, active.y + header_h),
                        &sb,
                        (1.0 * dpr).max(1.0),
                        None,
                    );
                }
                let dots = [
                    Rgba::from_rgba8(255, 95, 86, 230),
                    Rgba::from_rgba8(255, 189, 46, 230),
                    Rgba::from_rgba8(39, 201, 63, 230),
                ];
                let dr = 4.4 * frame.scale * dpr;
                for (i, dc) in dots.iter().enumerate() {
                    if let Some(db) = self.make_brush(*dc) {
                        self.d2d_ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: v2(
                                    active.x + (20.0 + i as f32 * 14.5) * frame.scale * dpr,
                                    active.y + header_h * 0.5,
                                ),
                                radiusX: dr,
                                radiusY: dr,
                            },
                            &db,
                        );
                    }
                }
            }

            // Hardware GPU paper texture (dot grid / grid / lined)
            let pat_col = if is_light {
                Rgba::from_rgba8(30, 41, 59, 34)
            } else {
                Rgba::WHITE.with_alpha(0.11)
            };
            if let Some(pb) = self.make_brush(pat_col) {
                let step = (24.0 * frame.scale * dpr).max(14.0);
                let x0 = active.x + 16.0 * dpr;
                let x1 = active.x + active.width - 16.0 * dpr;
                let y0 = active.y + header_h + 16.0 * dpr;
                let y1 = active.y + active.height - 16.0 * dpr;
                match paper {
                    WhiteboardPaper::DotGrid => {
                        let mut y = y0;
                        while y < y1 {
                            let mut x = x0;
                            while x < x1 {
                                self.d2d_ctx.FillEllipse(
                                    &D2D1_ELLIPSE {
                                        point: v2(x, y),
                                        radiusX: 1.15 * dpr,
                                        radiusY: 1.15 * dpr,
                                    },
                                    &pb,
                                );
                                x += step;
                            }
                            y += step;
                        }
                    }
                    WhiteboardPaper::Grid => {
                        let mut y = y0;
                        while y < y1 {
                            self.d2d_ctx.DrawLine(v2(x0, y), v2(x1, y), &pb, 1.0, None);
                            y += step;
                        }
                        let mut x = x0;
                        while x < x1 {
                            self.d2d_ctx.DrawLine(v2(x, y0), v2(x, y1), &pb, 1.0, None);
                            x += step;
                        }
                    }
                    WhiteboardPaper::Lined => {
                        let mut y = y0 + step;
                        while y < y1 {
                            self.d2d_ctx.DrawLine(v2(x0, y), v2(x1, y), &pb, 1.0, None);
                            y += step * 1.25;
                        }
                    }
                    WhiteboardPaper::Plain => {}
                }
            }

            if let Some(bb) = self.make_brush(brd_c) {
                self.d2d_ctx
                    .DrawRoundedRectangle(&rr, &bb, (1.6 * dpr).max(1.0), None);
            }
            if *dismissible && sweep > 0.92 {
                let chip_x = active.x + active.width - 18.0 * frame.scale * dpr;
                let chip_y = active.y + 18.0 * frame.scale * dpr;
                if is_light {
                    if let (Some(bg), Some(fg)) = (
                        self.make_brush(Rgba::from_rgba8(15, 23, 42, 22)),
                        self.make_brush(Rgba::from_rgba8(30, 41, 59, 200)),
                    ) {
                        let r = 9.0 * frame.scale * dpr;
                        self.d2d_ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: v2(chip_x, chip_y),
                                radiusX: r,
                                radiusY: r,
                            },
                            &bg,
                        );
                        let k = r * 0.4;
                        let round = self.make_round_style();
                        self.d2d_ctx.DrawLine(
                            v2(chip_x - k, chip_y - k),
                            v2(chip_x + k, chip_y + k),
                            &fg,
                            (1.4 * dpr).max(1.1),
                            round.as_ref(),
                        );
                        self.d2d_ctx.DrawLine(
                            v2(chip_x + k, chip_y - k),
                            v2(chip_x - k, chip_y + k),
                            &fg,
                            (1.4 * dpr).max(1.1),
                            round.as_ref(),
                        );
                    }
                } else {
                    self.draw_gpu_close_chip(chip_x, chip_y, 9.0 * frame.scale * dpr, dpr);
                }
            }
        }

        unsafe fn draw_gpu_vector_mark(
            &self,
            frame: &RenderFrame,
            item: &RenderedMark,
            elapsed_s: f64,
            dpr: f32,
        ) {
            let accent = Rgba::from_hex(&frame.tokens.accent, 1.0);
            let stroke_col = Rgba::from_hex(&frame.tokens.stroke, 1.0);
            match item {
                RenderedMark::Marquee {
                    bounds,
                    points,
                    radius,
                    marching_ants,
                    handles,
                    dim_outside,
                    drag_sweep,
                    size_badge,
                    label,
                    color,
                    ..
                } => {
                    let sweep = if *drag_sweep {
                        critically_damped_ease((elapsed_s / 0.36).clamp(0.0, 1.0), 7.0) as f32
                    } else {
                        1.0
                    };
                    let active = Bounds {
                        x: bounds.x * dpr,
                        y: bounds.y * dpr,
                        width: (bounds.width * sweep * dpr).max(4.0),
                        height: (bounds.height * sweep * dpr).max(4.0),
                    };
                    let r = (*radius * dpr)
                        .min(active.width * 0.5)
                        .min(active.height * 0.5);
                    let ac = Rgba::from_hex(color, 1.0);

                    if *dim_outside > 0.005 {
                        self.draw_gpu_scrim_with_hole(active, r, *dim_outside * sweep);
                    }

                    // Build lasso or rounded rect geometry
                    let is_lasso = points.len() >= 3;
                    let stroke_w = (1.6 * frame.scale * dpr).max(1.4);
                    // GPU-animated smooth 60/120 fps marching-ants dash offset!
                    let phase = if *marching_ants {
                        -((elapsed_s * 18.0) as f32)
                    } else {
                        0.0
                    };
                    let dash_style = if *marching_ants {
                        self.make_dash_style(&[4.0, 4.0], phase)
                    } else {
                        None
                    };

                    if is_lasso {
                        if let Ok(pg) = self.d2d_factory.CreatePathGeometry() {
                            if let Ok(sink) = pg.Open() {
                                sink.BeginFigure(
                                    v2(points[0].x * dpr, points[0].y * dpr),
                                    D2D1_FIGURE_BEGIN_FILLED,
                                );
                                for p in &points[1..] {
                                    sink.AddLine(v2(p.x * dpr, p.y * dpr));
                                }
                                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                if sink.Close().is_ok() {
                                    if let Some(tb) = self.make_brush(ac.with_alpha(0.09 * sweep)) {
                                        self.d2d_ctx.FillGeometry(&pg, &tb, None);
                                    }
                                    if let Some(wb) = self.make_brush(Rgba::WHITE.with_alpha(0.96))
                                    {
                                        self.d2d_ctx.DrawGeometry(
                                            &pg,
                                            &wb,
                                            stroke_w + 0.9 * dpr,
                                            None,
                                        );
                                    }
                                    if *marching_ants {
                                        if let Some(kb) =
                                            self.make_brush(Rgba::BLACK.with_alpha(0.95))
                                        {
                                            self.d2d_ctx.DrawGeometry(
                                                &pg,
                                                &kb,
                                                stroke_w,
                                                dash_style.as_ref(),
                                            );
                                        }
                                    } else if let Some(ab) = self.make_brush(ac) {
                                        self.d2d_ctx.DrawGeometry(&pg, &ab, stroke_w, None);
                                    }
                                }
                            }
                        }
                    } else {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: active.x,
                                top: active.y,
                                right: active.x + active.width,
                                bottom: active.y + active.height,
                            },
                            radiusX: r,
                            radiusY: r,
                        };
                        if let Some(tb) = self.make_brush(ac.with_alpha(0.09 * sweep)) {
                            self.d2d_ctx.FillRoundedRectangle(&rr, &tb);
                        }
                        if let Some(wb) = self.make_brush(Rgba::WHITE.with_alpha(0.96)) {
                            self.d2d_ctx
                                .DrawRoundedRectangle(&rr, &wb, stroke_w + 0.9 * dpr, None);
                        }
                        if *marching_ants {
                            if let Some(kb) = self.make_brush(Rgba::BLACK.with_alpha(0.95)) {
                                self.d2d_ctx.DrawRoundedRectangle(
                                    &rr,
                                    &kb,
                                    stroke_w,
                                    dash_style.as_ref(),
                                );
                            }
                        } else if let Some(ab) = self.make_brush(ac) {
                            self.d2d_ctx.DrawRoundedRectangle(&rr, &ab, stroke_w, None);
                        }
                    }

                    // 8 square resize handles (4 corners + 4 edge midpoints)
                    if *handles && sweep >= 0.80 {
                        let ha = ((sweep - 0.80) / 0.20).clamp(0.0, 1.0);
                        if let (Some(wb), Some(ab)) = (
                            self.make_brush(Rgba::WHITE.with_alpha(ha)),
                            self.make_brush(ac.with_alpha(0.95 * ha)),
                        ) {
                            for (_, hr) in selection_handle_rects(active, frame.scale * dpr) {
                                let hrr = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left: hr.x,
                                        top: hr.y,
                                        right: hr.x + hr.width,
                                        bottom: hr.y + hr.height,
                                    },
                                    radiusX: 1.5 * dpr,
                                    radiusY: 1.5 * dpr,
                                };
                                self.d2d_ctx.FillRoundedRectangle(&hrr, &wb);
                                self.d2d_ctx.DrawRoundedRectangle(
                                    &hrr,
                                    &ab,
                                    (1.3 * dpr).max(1.0),
                                    None,
                                );
                            }
                        }
                    }

                    // Live W×H dimension pill (drawn directly on GPU with DirectWrite text)
                    if *size_badge || label.is_some() {
                        let dim_text = format!(
                            "{}×{}",
                            (bounds.width * sweep.max(0.04)).round() as u32,
                            (bounds.height * sweep.max(0.04)).round() as u32
                        );
                        let text = match label {
                            Some(l) if *size_badge => format!("{l}  {dim_text}"),
                            Some(l) => l.clone(),
                            None => dim_text,
                        };
                        let pill_h = 24.0 * frame.scale * dpr;
                        let pill_w =
                            ((text.chars().count() as f32 * 7.6 + 18.0) * frame.scale * dpr)
                                .max(68.0 * dpr);
                        let px = active
                            .x
                            .clamp(6.0, (self.width as f32 - pill_w - 6.0).max(6.0));
                        let py = if active.y >= pill_h + 10.0 * dpr {
                            active.y - pill_h - 6.0 * dpr
                        } else {
                            (active.y + active.height + 6.0 * dpr)
                                .min((self.height as f32 - pill_h - 6.0).max(6.0))
                        };
                        let prr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: px,
                                top: py,
                                right: px + pill_w,
                                bottom: py + pill_h,
                            },
                            radiusX: pill_h * 0.5,
                            radiusY: pill_h * 0.5,
                        };
                        if let (Some(bg), Some(bd), Some(fg), Some(fmt)) = (
                            self.make_brush(Rgba::from_rgba8(16, 20, 29, 234)),
                            self.make_brush(ac.with_alpha(0.85)),
                            self.make_brush(Rgba::WHITE),
                            self.make_format_centered("Segoe UI", 12.0 * frame.scale * dpr, true),
                        ) {
                            self.d2d_ctx.FillRoundedRectangle(&prr, &bg);
                            self.d2d_ctx.DrawRoundedRectangle(
                                &prr,
                                &bd,
                                (1.1 * dpr).max(1.0),
                                None,
                            );
                            let wide: Vec<u16> = text.encode_utf16().collect();
                            self.d2d_ctx.DrawText(
                                &wide,
                                &fmt,
                                &prr.rect,
                                &fg,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    }
                }
                RenderedMark::Rect {
                    bounds,
                    radius,
                    fill,
                    stroke,
                    stroke_width,
                    opacity,
                    ink,
                    ..
                } => {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: bounds.x * dpr,
                            top: bounds.y * dpr,
                            right: (bounds.x + bounds.width) * dpr,
                            bottom: (bounds.y + bounds.height) * dpr,
                        },
                        radiusX: *radius * dpr,
                        radiusY: *radius * dpr,
                    };
                    if let Some(hex) = fill {
                        if let Some(fb) = self.make_brush(Rgba::from_hex(hex, *opacity)) {
                            self.d2d_ctx.FillRoundedRectangle(&rr, &fb);
                        }
                    }
                    if ink.is_empty() {
                        if let Some(hex) = stroke {
                            if let Some(sb) = self.make_brush(Rgba::from_hex(hex, *opacity)) {
                                self.d2d_ctx.DrawRoundedRectangle(
                                    &rr,
                                    &sb,
                                    *stroke_width * dpr,
                                    None,
                                );
                            }
                        }
                    }
                }
                RenderedMark::Circle {
                    bounds,
                    stroke_width,
                    perspective_tilt,
                    color,
                    ink,
                    ..
                } => {
                    let c = color
                        .as_deref()
                        .map(|hex| Rgba::from_hex(hex, 1.0))
                        .unwrap_or(accent);
                    let tilt = perspective_tilt.clamp(0.0, 0.80);
                    if tilt > 0.04 {
                        let cx = (bounds.x + bounds.width * 0.5) * dpr;
                        let cy = (bounds.y + bounds.height * (0.5 + 0.22 * tilt)) * dpr;
                        let rx = (bounds.width * 0.5 * (1.0 + 0.12 * tilt)) * dpr;
                        let ry = ((bounds.height * (1.0 - 0.62 * tilt)).max(12.0 * frame.scale)
                            * 0.5)
                            * dpr;
                        // Grounded contact shadow ellipse underneath the tilted 3D orbit ring
                        if let Some(sb) = self.make_brush(Rgba::from_rgba8(0, 0, 0, 56)) {
                            self.d2d_ctx.DrawEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(cx, cy + 8.0 * dpr),
                                    radiusX: rx * 1.02,
                                    radiusY: ry * 0.96,
                                },
                                &sb,
                                (*stroke_width * 2.6 * dpr).max(4.0 * dpr),
                                None,
                            );
                        }
                        if ink.is_empty() {
                            let round = self.make_round_style();
                            let steps = 64usize;
                            for k in 0..steps {
                                let a0 = TAU * (k as f64 / steps as f64);
                                let a1 = TAU * ((k + 1) as f64 / steps as f64);
                                let depth_01 = (0.5 + 0.5 * (0.5 * (a0 + a1)).sin()) as f32;
                                let sw = (*stroke_width * dpr * (0.62 + 0.92 * depth_01)).max(1.2);
                                if let Some(b) =
                                    self.make_brush(c.with_alpha(c.a * (0.42 + 0.58 * depth_01)))
                                {
                                    self.d2d_ctx.DrawLine(
                                        v2(cx + rx * a0.cos() as f32, cy + ry * a0.sin() as f32),
                                        v2(cx + rx * a1.cos() as f32, cy + ry * a1.sin() as f32),
                                        &b,
                                        sw,
                                        round.as_ref(),
                                    );
                                }
                            }
                        }
                    } else if ink.is_empty() {
                        if let Some(b) = self.make_brush(c) {
                            self.d2d_ctx.DrawEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(
                                        (bounds.x + bounds.width * 0.5) * dpr,
                                        (bounds.y + bounds.height * 0.5) * dpr,
                                    ),
                                    radiusX: bounds.width * 0.5 * dpr,
                                    radiusY: bounds.height * 0.5 * dpr,
                                },
                                &b,
                                *stroke_width * dpr,
                                None,
                            );
                        }
                    }
                }
                RenderedMark::Arrow {
                    from,
                    to,
                    stroke_width,
                    elevation,
                    color,
                    ink,
                    ..
                } => {
                    let c = color
                        .as_deref()
                        .map(|hex| Rgba::from_hex(hex, 1.0))
                        .unwrap_or(accent);
                    let p0 = v2(from.x * dpr, from.y * dpr);
                    let p2 = v2(to.x * dpr, to.y * dpr);
                    let round = self.make_round_style();
                    // Ground shadow chord under 3D soaring elevated arrows (both clean & hand!)
                    if *elevation > 0.5 {
                        let s0 = v2(p0.X + 2.0 * dpr, p0.Y + 6.0 * dpr);
                        let s2 = v2(p2.X + 2.0 * dpr, p2.Y + 6.0 * dpr);
                        if let Some(sb1) = self.make_brush(Rgba::from_rgba8(0, 0, 0, 44)) {
                            self.d2d_ctx.DrawLine(
                                s0,
                                s2,
                                &sb1,
                                (*stroke_width * 3.0 * dpr).max(6.5 * dpr),
                                round.as_ref(),
                            );
                        }
                        if let Some(sb2) = self.make_brush(Rgba::from_rgba8(0, 0, 0, 46)) {
                            self.d2d_ctx.DrawLine(
                                s0,
                                s2,
                                &sb2,
                                (*stroke_width * 1.4 * dpr).max(3.0 * dpr),
                                round.as_ref(),
                            );
                        }
                    }
                    // Clean solid notched dart arrow on GPU (previously missing!)
                    if ink.is_empty() {
                        let reveal =
                            critically_damped_ease((elapsed_s / 0.34).clamp(0.0, 1.0), 7.0) as f32;
                        let lift = if *elevation > 0.5 {
                            *elevation * dpr
                        } else {
                            0.0
                        };
                        let ctrl = v2((p0.X + p2.X) * 0.5, (p0.Y + p2.Y) * 0.5 - lift);
                        let eval = |u: f32| {
                            let inv = 1.0 - u;
                            v2(
                                inv * inv * p0.X + 2.0 * inv * u * ctrl.X + u * u * p2.X,
                                inv * inv * p0.Y + 2.0 * inv * u * ctrl.Y + u * u * p2.Y,
                            )
                        };
                        let tip = eval(reveal.max(0.08));
                        let prev = eval((reveal - 0.07).max(0.0));
                        let dist = (p2.X - p0.X).hypot(p2.Y - p0.Y).max(1.0);
                        let tdx = tip.X - prev.X;
                        let tdy = tip.Y - prev.Y;
                        let tlen = tdx.hypot(tdy).max(1.0);
                        let (ux, uy) = (tdx / tlen, tdy / tlen);
                        let (px, py) = (-uy, ux);
                        let head_len = ((*stroke_width * 5.2 * dpr).clamp(16.0 * dpr, 32.0 * dpr))
                            .min(dist * 0.42);
                        let head_half_w = head_len * 0.46;
                        let notch_depth = head_len * 0.74;
                        let shaft_w = (*stroke_width * 1.48 * dpr).max(2.8 * dpr);

                        // Shaft stops cleanly inside the arrowhead notch base
                        let end_u = (reveal - (notch_depth * 0.85 / dist.max(1.0))).max(0.02);
                        if let Ok(shaft_g) = self.d2d_factory.CreatePathGeometry() {
                            if let Ok(sink) = shaft_g.Open() {
                                let steps = if lift > 0.5 { 36usize } else { 4usize };
                                sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
                                for k in 1..=steps {
                                    sink.AddLine(eval(end_u * (k as f32 / steps as f32)));
                                }
                                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                if sink.Close().is_ok() {
                                    if let Some(gb) = self.make_brush(c.with_alpha(c.a * 0.18)) {
                                        self.d2d_ctx.DrawGeometry(
                                            &shaft_g,
                                            &gb,
                                            shaft_w + 5.0 * dpr,
                                            round.as_ref(),
                                        );
                                    }
                                    if let Some(cb) = self.make_brush(c) {
                                        self.d2d_ctx.DrawGeometry(
                                            &shaft_g,
                                            &cb,
                                            shaft_w,
                                            round.as_ref(),
                                        );
                                    }
                                }
                            }
                        }

                        // Filled sleek notched dart arrowhead + crisp highlight rim
                        if let Ok(head_g) = self.d2d_factory.CreatePathGeometry() {
                            if let Ok(sink) = head_g.Open() {
                                sink.BeginFigure(tip, D2D1_FIGURE_BEGIN_FILLED);
                                sink.AddLine(v2(
                                    tip.X - ux * head_len + px * head_half_w,
                                    tip.Y - uy * head_len + py * head_half_w,
                                ));
                                sink.AddLine(v2(
                                    tip.X - ux * notch_depth,
                                    tip.Y - uy * notch_depth,
                                ));
                                sink.AddLine(v2(
                                    tip.X - ux * head_len - px * head_half_w,
                                    tip.Y - uy * head_len - py * head_half_w,
                                ));
                                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                if sink.Close().is_ok() {
                                    if let Some(cb) = self.make_brush(c) {
                                        self.d2d_ctx.FillGeometry(&head_g, &cb, None);
                                    }
                                    if let Some(wb) = self.make_brush(Rgba::WHITE.with_alpha(0.35))
                                    {
                                        self.d2d_ctx.DrawGeometry(
                                            &head_g,
                                            &wb,
                                            (1.1 * dpr).max(1.0),
                                            round.as_ref(),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                RenderedMark::Underline {
                    from,
                    to,
                    stroke_width,
                    color,
                    ink,
                    ..
                } if ink.is_empty() => {
                    let c = color
                        .as_deref()
                        .map(|hex| Rgba::from_hex(hex, 1.0))
                        .unwrap_or(accent);
                    if let Some(b) = self.make_brush(c) {
                        let round = self.make_round_style();
                        self.d2d_ctx.DrawLine(
                            v2(from.x * dpr, from.y * dpr),
                            v2(to.x * dpr, to.y * dpr),
                            &b,
                            *stroke_width * dpr,
                            round.as_ref(),
                        );
                    }
                }
                RenderedMark::Box3d {
                    front,
                    back,
                    stroke_width,
                    color,
                    fill_opacity,
                    show_axes,
                    label,
                    ink,
                    ..
                } => {
                    let c = Rgba::from_hex(color, 1.0);
                    let f = front.map(|p| v2(p.x * dpr, p.y * dpr));
                    let b = back.map(|p| v2(p.x * dpr, p.y * dpr));
                    let fill_quad = |quad: [Vector2; 4], col: Rgba| {
                        if let (Ok(pg), Some(br)) =
                            (self.d2d_factory.CreatePathGeometry(), self.make_brush(col))
                        {
                            if let Ok(sink) = pg.Open() {
                                sink.BeginFigure(quad[0], D2D1_FIGURE_BEGIN_FILLED);
                                sink.AddLine(quad[1]);
                                sink.AddLine(quad[2]);
                                sink.AddLine(quad[3]);
                                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                                if sink.Close().is_ok() {
                                    self.d2d_ctx.FillGeometry(&pg, &br, None);
                                }
                            }
                        }
                    };
                    // 1. Grounded floor contact shadow
                    fill_quad(
                        [
                            v2(f[3].X + 4.0 * dpr, f[3].Y + 9.0 * dpr),
                            v2(f[2].X + 6.0 * dpr, f[2].Y + 9.0 * dpr),
                            v2(b[2].X + 6.0 * dpr, b[2].Y + 9.0 * dpr),
                            v2(b[3].X + 4.0 * dpr, b[3].Y + 9.0 * dpr),
                        ],
                        Rgba::from_rgba8(0, 0, 0, 62),
                    );
                    // 2. Lit top + side + front translucent volume faces
                    if *fill_opacity > 0.005 {
                        fill_quad(
                            [f[0], f[1], b[1], b[0]],
                            Rgba {
                                r: (c.r * 1.15).min(1.0),
                                g: (c.g * 1.15).min(1.0),
                                b: (c.b * 1.15).min(1.0),
                                a: (*fill_opacity * 1.28).clamp(0.0, 0.55),
                            },
                        );
                        let side = if b[0].X >= f[0].X {
                            [f[1], b[1], b[2], f[2]]
                        } else {
                            [f[0], b[0], b[3], f[3]]
                        };
                        fill_quad(
                            side,
                            Rgba {
                                r: c.r * 0.78,
                                g: c.g * 0.78,
                                b: c.b * 0.78,
                                a: (*fill_opacity * 1.05).clamp(0.0, 0.50),
                            },
                        );
                        fill_quad(f, c.with_alpha(*fill_opacity * 0.42));
                    }
                    // 3. Dashed translucent hidden interior edges
                    let dash = self.make_dash_style(&[4.5, 4.0], 0.0);
                    if let Some(hb) = self.make_brush(c.with_alpha(0.38)) {
                        for (p0, p1) in [(b[3], b[2]), (b[3], b[0]), (f[3], b[3])] {
                            self.d2d_ctx.DrawLine(
                                p0,
                                p1,
                                &hb,
                                (*stroke_width * 0.75 * dpr).max(1.2),
                                dash.as_ref(),
                            );
                        }
                    }
                    // 4. Visible silhouette & glowing front edges (when style == clean)
                    let round = self.make_round_style();
                    if ink.is_empty() {
                        if let Some(bb) = self.make_brush(c.with_alpha(0.76)) {
                            for (p0, p1) in [
                                (b[0], b[1]),
                                (b[1], b[2]),
                                (f[0], b[0]),
                                (f[1], b[1]),
                                (f[2], b[2]),
                            ] {
                                self.d2d_ctx.DrawLine(
                                    p0,
                                    p1,
                                    &bb,
                                    (*stroke_width * 0.92 * dpr).max(1.5),
                                    round.as_ref(),
                                );
                            }
                        }
                        if let (Some(gb), Some(fb)) =
                            (self.make_brush(c.with_alpha(0.18)), self.make_brush(c))
                        {
                            for i in 0..4 {
                                let p0 = f[i];
                                let p1 = f[(i + 1) % 4];
                                self.d2d_ctx.DrawLine(
                                    p0,
                                    p1,
                                    &gb,
                                    (*stroke_width + 5.0) * dpr,
                                    round.as_ref(),
                                );
                                self.d2d_ctx.DrawLine(
                                    p0,
                                    p1,
                                    &fb,
                                    (*stroke_width * 1.2 * dpr).max(2.0),
                                    round.as_ref(),
                                );
                            }
                        }
                    }
                    // Front vertex pins
                    if let Some(wb) = self.make_brush(Rgba::WHITE.with_alpha(0.92)) {
                        let vr = (3.2 * frame.scale * dpr).max(2.4);
                        for pt in f {
                            self.d2d_ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: pt,
                                    radiusX: vr,
                                    radiusY: vr,
                                },
                                &wb,
                            );
                        }
                    }
                    // 5. Optional RGB X/Y/Z 3D spatial triad
                    if *show_axes {
                        let o = f[3];
                        let axis_len = ((f[1].X - f[0].X).min(f[3].Y - f[0].Y) * 0.30)
                            .clamp(24.0 * dpr, 56.0 * dpr);
                        let z_dx = b[3].X - f[3].X;
                        let z_dy = b[3].Y - f[3].Y;
                        let z_len = z_dx.hypot(z_dy).max(1.0);
                        let axes = [
                            (
                                v2(o.X + axis_len, o.Y),
                                Rgba::from_rgba8(248, 113, 113, 250),
                                "X",
                            ),
                            (
                                v2(o.X, o.Y - axis_len),
                                Rgba::from_rgba8(74, 222, 128, 250),
                                "Y",
                            ),
                            (
                                v2(
                                    o.X + (z_dx / z_len) * axis_len * 0.85,
                                    o.Y + (z_dy / z_len) * axis_len * 0.85,
                                ),
                                Rgba::from_rgba8(96, 165, 250, 250),
                                "Z",
                            ),
                        ];
                        for (end, col, tag) in axes {
                            if let Some(ab) = self.make_brush(col) {
                                self.d2d_ctx.DrawLine(
                                    o,
                                    end,
                                    &ab,
                                    (2.5 * dpr).max(1.8),
                                    round.as_ref(),
                                );
                                if let Some(fmt) = self.make_format(
                                    "Segoe UI",
                                    11.5 * frame.scale * dpr,
                                    true,
                                    false,
                                ) {
                                    let wide: Vec<u16> = tag.encode_utf16().collect();
                                    let rc = D2D_RECT_F {
                                        left: end.X + 3.0 * dpr,
                                        top: end.Y - 7.0 * dpr,
                                        right: end.X + 24.0 * dpr,
                                        bottom: end.Y + 14.0 * dpr,
                                    };
                                    self.d2d_ctx.DrawText(
                                        &wide,
                                        &fmt,
                                        &rc,
                                        &ab,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                }
                            }
                        }
                    }
                    // Optional floating spatial tag above the top face
                    if let Some(txt) = label {
                        let ph = 24.0 * frame.scale * dpr;
                        let pw = ((txt.chars().count() as f32 * 7.8 + 20.0) * frame.scale * dpr)
                            .max(68.0 * dpr);
                        let top_y = f[0].Y.min(b[0].Y);
                        let px = f[0].X.clamp(6.0, (self.width as f32 - pw - 6.0).max(6.0));
                        let py = (top_y - ph - 8.0 * dpr).max(6.0);
                        let prr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: px,
                                top: py,
                                right: px + pw,
                                bottom: py + ph,
                            },
                            radiusX: ph * 0.5,
                            radiusY: ph * 0.5,
                        };
                        if let (Some(bg), Some(bd), Some(fg), Some(fmt)) = (
                            self.make_brush(Rgba::from_rgba8(14, 19, 29, 236)),
                            self.make_brush(c.with_alpha(0.82)),
                            self.make_brush(Rgba::WHITE),
                            self.make_format_centered("Segoe UI", 12.0 * frame.scale * dpr, true),
                        ) {
                            self.d2d_ctx.FillRoundedRectangle(&prr, &bg);
                            self.d2d_ctx.DrawRoundedRectangle(
                                &prr,
                                &bd,
                                (1.2 * dpr).max(1.0),
                                None,
                            );
                            let wide: Vec<u16> = txt.encode_utf16().collect();
                            self.d2d_ctx.DrawText(
                                &wide,
                                &fmt,
                                &prr.rect,
                                &fg,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    }
                }
                RenderedMark::StatusPill {
                    bounds,
                    variant,
                    countdown_ms,
                    shimmer_period_ms,
                    color,
                    dismissible,
                    ..
                } => {
                    let b = Bounds {
                        x: bounds.x * dpr,
                        y: bounds.y * dpr,
                        width: bounds.width * dpr,
                        height: bounds.height * dpr,
                    };
                    let ac = Rgba::from_hex(color, 1.0);
                    let r = (b.height * 0.5).min(22.0 * dpr);
                    self.draw_gpu_soft_shadow(b, r, 14.0 * dpr, 0.92);
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: b.x,
                            top: b.y,
                            right: b.x + b.width,
                            bottom: b.y + b.height,
                        },
                        radiusX: r,
                        radiusY: r,
                    };
                    if let Some(bg) = self.make_brush(Rgba::from_rgba8(10, 15, 25, 248)) {
                        self.d2d_ctx.FillRoundedRectangle(&rr, &bg);
                    }
                    // Crisp top specular rim so dark pills pop cleanly over both light and dark UIs
                    if let Some(cap) = self.make_brush(Rgba::from_rgba8(255, 255, 255, 42)) {
                        self.d2d_ctx.DrawLine(
                            v2(b.x + r, b.y + 1.2 * dpr),
                            v2(b.x + b.width - r, b.y + 1.2 * dpr),
                            &cap,
                            (1.0 * dpr).max(0.9),
                            None,
                        );
                    }
                    // 3.6 s sweeping specular shimmer (`TaskWorkingTitle`)!
                    if *variant == StatusPillVariant::Working {
                        let period = (f64::from(*shimmer_period_ms) / 1000.0).max(0.6);
                        let phase = ((elapsed_s % period) / period) as f32;
                        let sx = b.x + (phase * 1.4 - 0.2) * b.width;
                        let sw = (b.width * 0.28).max(32.0 * dpr);
                        let lo = b.x + 2.0;
                        let hi = (b.x + b.width - 2.0).max(lo);
                        let left = sx.clamp(lo, hi);
                        let right = (sx + sw).clamp(left, hi);
                        if right - left > 4.0 {
                            if let Some(shb) = self.make_brush(ac.with_alpha(0.16)) {
                                let srr = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F {
                                        left,
                                        top: b.y + 1.5 * dpr,
                                        right,
                                        bottom: b.y + b.height - 1.5 * dpr,
                                    },
                                    radiusX: r * 0.7,
                                    radiusY: r * 0.7,
                                };
                                self.d2d_ctx.FillRoundedRectangle(&srr, &shb);
                            }
                        }
                    }
                    if let Some(bd) = self.make_brush(ac.with_alpha(0.88)) {
                        self.d2d_ctx
                            .DrawRoundedRectangle(&rr, &bd, (1.5 * dpr).max(1.2), None);
                    }
                    // Pulsing status dot
                    let dot_x = b.x + 19.0 * frame.scale * dpr;
                    let dot_y = b.y + b.height * 0.5;
                    let pulse = 0.75 + 0.25 * (elapsed_s * 5.0).sin() as f32;
                    if let (Some(hb), Some(ab)) =
                        (self.make_brush(ac.with_alpha(0.28)), self.make_brush(ac))
                    {
                        self.d2d_ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: v2(dot_x, dot_y),
                                radiusX: 8.2 * frame.scale * dpr * pulse,
                                radiusY: 8.2 * frame.scale * dpr * pulse,
                            },
                            &hb,
                        );
                        self.d2d_ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: v2(dot_x, dot_y),
                                radiusX: 4.4 * frame.scale * dpr,
                                radiusY: 4.4 * frame.scale * dpr,
                            },
                            &ab,
                        );
                    }
                    // Countdown bar for `ClickPausePill`
                    if *variant == StatusPillVariant::PauseConfirm {
                        let dur = (f64::from(*countdown_ms) / 1000.0).max(0.2);
                        let rem = (1.0 - ((elapsed_s % dur) / dur)) as f32;
                        let bar_w = ((b.width - 32.0 * dpr) * rem.clamp(0.05, 1.0)).max(8.0);
                        if let Some(ab) = self.make_brush(ac) {
                            let bar = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: b.x + 16.0 * dpr,
                                    top: b.y + b.height - 4.0 * dpr,
                                    right: b.x + 16.0 * dpr + bar_w,
                                    bottom: b.y + b.height - 1.5 * dpr,
                                },
                                radiusX: 1.5 * dpr,
                                radiusY: 1.5 * dpr,
                            };
                            self.d2d_ctx.FillRoundedRectangle(&bar, &ab);
                        }
                    }
                    // Interactive `×` close chip visual (aligned with CloseChipHost native hit window!)
                    if *dismissible {
                        self.draw_gpu_close_chip(
                            b.x + b.width - 16.0 * frame.scale * dpr,
                            b.y + b.height * 0.5,
                            9.2 * frame.scale * dpr,
                            dpr,
                        );
                    }
                }
                RenderedMark::Line {
                    from,
                    to,
                    stroke_width,
                    color,
                    opacity,
                    dashed,
                    ink,
                    ..
                } if ink.is_empty() => {
                    let c = Rgba::from_hex(color, *opacity);
                    let p0 = v2(from.x * dpr, from.y * dpr);
                    let p1 = v2(to.x * dpr, to.y * dpr);
                    let style = if *dashed {
                        self.make_dash_style(&[4.0, 3.0], 0.0)
                    } else {
                        self.make_round_style()
                    };
                    if let Some(gb) = self.make_brush(c.with_alpha(c.a * 0.14)) {
                        self.d2d_ctx.DrawLine(
                            p0,
                            p1,
                            &gb,
                            (*stroke_width + 4.5) * dpr,
                            style.as_ref(),
                        );
                    }
                    if let Some(b) = self.make_brush(c) {
                        self.d2d_ctx
                            .DrawLine(p0, p1, &b, *stroke_width * dpr, style.as_ref());
                        // Precision redline end-cap ticks
                        let dx = p1.X - p0.X;
                        let dy = p1.Y - p0.Y;
                        let len = dx.hypot(dy).max(1.0);
                        let nx = -dy / len * (5.5 * frame.scale * dpr);
                        let ny = dx / len * (5.5 * frame.scale * dpr);
                        let round = self.make_round_style();
                        for end in [p0, p1] {
                            self.d2d_ctx.DrawLine(
                                v2(end.X - nx, end.Y - ny),
                                v2(end.X + nx, end.Y + ny),
                                &b,
                                (*stroke_width * 0.85 * dpr).max(1.2),
                                round.as_ref(),
                            );
                        }
                    }
                }
                RenderedMark::Arc {
                    center,
                    radius,
                    start_degrees,
                    end_degrees,
                    stroke_width,
                    color,
                    opacity,
                    ink,
                    ..
                } if ink.is_empty() => {
                    let reveal =
                        critically_damped_ease((elapsed_s / 0.40).clamp(0.0, 1.0), 7.0) as f32;
                    let a0 = start_degrees.to_radians();
                    let a1 = (start_degrees + (end_degrees - start_degrees) * reveal).to_radians();
                    let c = Rgba::from_hex(color, *opacity);
                    if let (Ok(pg), Some(b)) =
                        (self.d2d_factory.CreatePathGeometry(), self.make_brush(c))
                    {
                        if let Ok(sink) = pg.Open() {
                            let steps = 64usize;
                            let cx = center.x * dpr;
                            let cy = center.y * dpr;
                            let r = *radius * dpr;
                            sink.BeginFigure(
                                v2(cx + r * a0.cos(), cy + r * a0.sin()),
                                D2D1_FIGURE_BEGIN_HOLLOW,
                            );
                            for k in 1..=steps {
                                let a = a0 + (a1 - a0) * (k as f32 / steps as f32);
                                sink.AddLine(v2(cx + r * a.cos(), cy + r * a.sin()));
                            }
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            if sink.Close().is_ok() {
                                let style = self.make_round_style();
                                // Ambient glow halo + crisp core stroke + glowing tip dot
                                if let Some(gb) = self.make_brush(c.with_alpha(c.a * 0.16)) {
                                    self.d2d_ctx.DrawGeometry(
                                        &pg,
                                        &gb,
                                        (*stroke_width + 6.0) * dpr,
                                        style.as_ref(),
                                    );
                                }
                                self.d2d_ctx.DrawGeometry(
                                    &pg,
                                    &b,
                                    *stroke_width * dpr,
                                    style.as_ref(),
                                );
                                let tx = cx + r * a1.cos();
                                let ty = cy + r * a1.sin();
                                let tr = (*stroke_width * 0.92 * dpr).max(2.8 * dpr);
                                if let Some(wb) = self.make_brush(Rgba::WHITE.with_alpha(0.96)) {
                                    self.d2d_ctx.FillEllipse(
                                        &D2D1_ELLIPSE {
                                            point: v2(tx, ty),
                                            radiusX: tr,
                                            radiusY: tr,
                                        },
                                        &wb,
                                    );
                                }
                            }
                        }
                    }
                }
                RenderedMark::Gesture {
                    from,
                    to,
                    duration_ms,
                    animated,
                    stroke_width,
                    ghost_pointer,
                    ..
                } => {
                    let p0 = v2(from.x * dpr, from.y * dpr);
                    let p2 = v2(to.x * dpr, to.y * dpr);
                    let dx = p2.X - p0.X;
                    let dy = p2.Y - p0.Y;
                    let dist = dx.hypot(dy).max(1.0);
                    let lift = (dist * 0.16).min(54.0 * frame.scale * dpr);
                    let (mut nx, mut ny) = (-dy / dist, dx / dist);
                    if ny > 0.0 {
                        nx = -nx;
                        ny = -ny;
                    }
                    let ctrl = v2(
                        (p0.X + p2.X) * 0.5 + nx * lift,
                        (p0.Y + p2.Y) * 0.5 + ny * lift,
                    );
                    let eval = |u: f32| {
                        let inv = 1.0 - u;
                        v2(
                            inv * inv * p0.X + 2.0 * inv * u * ctrl.X + u * u * p2.X,
                            inv * inv * p0.Y + 2.0 * inv * u * ctrl.Y + u * u * p2.Y,
                        )
                    };
                    if let (Ok(pg), Some(b)) = (
                        self.d2d_factory.CreatePathGeometry(),
                        self.make_brush(accent),
                    ) {
                        if let Ok(sink) = pg.Open() {
                            let steps = 40usize;
                            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
                            for k in 1..=steps {
                                sink.AddLine(eval(k as f32 / steps as f32));
                            }
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            if sink.Close().is_ok() {
                                let round = self.make_round_style();
                                if let Some(gb) = self.make_brush(accent.with_alpha(0.14)) {
                                    self.d2d_ctx.DrawGeometry(
                                        &pg,
                                        &gb,
                                        (*stroke_width * 2.4 * dpr).max(4.5 * dpr),
                                        round.as_ref(),
                                    );
                                }
                                let dash =
                                    self.make_dash_style(&[4.0, 3.0], -(elapsed_s * 14.0) as f32);
                                if let Some(tb) = self.make_brush(accent.with_alpha(0.75)) {
                                    self.d2d_ctx.DrawGeometry(
                                        &pg,
                                        &tb,
                                        (*stroke_width * 0.95 * dpr).max(1.8 * dpr),
                                        dash.as_ref(),
                                    );
                                }
                            }
                        }
                        // Clean directional chevron at destination
                        let prev = eval(0.93);
                        let tdx = p2.X - prev.X;
                        let tdy = p2.Y - prev.Y;
                        let tlen = tdx.hypot(tdy).max(1.0);
                        let (ux, uy) = (tdx / tlen, tdy / tlen);
                        let head = (10.0 * frame.scale * dpr).max(7.0);
                        let round = self.make_round_style();
                        for side in [-1.0_f32, 1.0] {
                            let (sa, ca) = (side * 0.52_f32).sin_cos();
                            self.d2d_ctx.DrawLine(
                                p2,
                                v2(
                                    p2.X - (ux * ca - uy * sa) * head,
                                    p2.Y - (ux * sa + uy * ca) * head,
                                ),
                                &b,
                                (*stroke_width * 1.05 * dpr).max(1.8 * dpr),
                                round.as_ref(),
                            );
                        }
                        // Sleek animated frosted drag puck gliding along the curved arc
                        let puck = if *animated {
                            let dur = (*duration_ms as f64 / 1000.0).max(0.45);
                            let u = critically_damped_ease(
                                ((elapsed_s % (dur + 0.5)) / dur).clamp(0.0, 1.0),
                                7.0,
                            ) as f32;
                            Some(eval(u))
                        } else {
                            ghost_pointer.map(|gp| v2(gp.x * dpr, gp.y * dpr))
                        };
                        if let Some(gp) = puck {
                            let r = 8.5 * frame.scale * dpr;
                            self.draw_gpu_soft_shadow(
                                Bounds {
                                    x: gp.X - r,
                                    y: gp.Y - r,
                                    width: r * 2.0,
                                    height: r * 2.0,
                                },
                                r,
                                7.0 * dpr,
                                0.78,
                            );
                            let ell = D2D1_ELLIPSE {
                                point: gp,
                                radiusX: r,
                                radiusY: r,
                            };
                            if let Some(bg) = self.make_brush(Rgba::from_rgba8(16, 22, 34, 236)) {
                                self.d2d_ctx.FillEllipse(&ell, &bg);
                            }
                            self.d2d_ctx
                                .DrawEllipse(&ell, &b, (2.0 * dpr).max(1.4), None);
                            if let Some(wb) = self.make_brush(Rgba::WHITE) {
                                self.d2d_ctx.FillEllipse(
                                    &D2D1_ELLIPSE {
                                        point: gp,
                                        radiusX: 3.1 * frame.scale * dpr,
                                        radiusY: 3.1 * frame.scale * dpr,
                                    },
                                    &wb,
                                );
                            }
                        }
                    }
                }
                RenderedMark::Ripple {
                    center,
                    radius,
                    duration_ms,
                    animated,
                    color,
                    stroke_width,
                    ..
                } => {
                    let c = Rgba::from_hex(color, 1.0);
                    let dur = (*duration_ms as f64 / 1000.0).max(0.15);
                    let u = if *animated {
                        (elapsed_s % (dur + 0.35)) / dur
                    } else {
                        0.45
                    };
                    if u < 1.0 {
                        let pop = spring_pop_scale(u) as f32;
                        let r = (*radius * (0.28 + 0.72 * pop)) * dpr;
                        let alpha = (1.0 - u as f32).powf(1.2);
                        // Soft luminous radial pulse fill
                        if let Some(fb) = self.make_brush(c.with_alpha(alpha * 0.20)) {
                            self.d2d_ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(center.x * dpr, center.y * dpr),
                                    radiusX: r,
                                    radiusY: r,
                                },
                                &fb,
                            );
                        }
                        // Primary crisp expanding ring + secondary delayed echo ring
                        for (shift, w_mul, a_mul) in
                            [(0.0_f64, 1.35_f32, 1.0_f32), (0.18, 0.85, 0.55)]
                        {
                            let uu = u - shift;
                            if uu > 0.0 && uu < 1.0 {
                                let rr =
                                    (*radius * (0.28 + 0.72 * spring_pop_scale(uu) as f32)) * dpr;
                                let aa = (1.0 - uu as f32).powf(1.2) * a_mul;
                                if let Some(b) = self.make_brush(c.with_alpha(aa)) {
                                    self.d2d_ctx.DrawEllipse(
                                        &D2D1_ELLIPSE {
                                            point: v2(center.x * dpr, center.y * dpr),
                                            radiusX: rr,
                                            radiusY: rr,
                                        },
                                        &b,
                                        (*stroke_width * w_mul * dpr).max(1.4),
                                        None,
                                    );
                                }
                            }
                        }
                        let ray_a = (1.0 - (u / 0.85).clamp(0.0, 1.0)).powf(1.4) as f32;
                        if ray_a > 0.02 {
                            if let Some(rb) = self.make_brush(c.with_alpha(ray_a * 0.9)) {
                                let r0 = (*radius * (0.38 + 0.44 * u as f32)) * dpr;
                                let r1 = (*radius * (0.60 + 0.44 * u as f32)) * dpr;
                                let style = self.make_round_style();
                                for k in 0..8 {
                                    let ang = TAU * (k as f64 / 8.0) + 0.25;
                                    let (sa, ca) = ang.sin_cos();
                                    self.d2d_ctx.DrawLine(
                                        v2(
                                            center.x * dpr + r0 * ca as f32,
                                            center.y * dpr + r0 * sa as f32,
                                        ),
                                        v2(
                                            center.x * dpr + r1 * ca as f32,
                                            center.y * dpr + r1 * sa as f32,
                                        ),
                                        &rb,
                                        (*stroke_width * 0.9 * dpr).max(1.2),
                                        style.as_ref(),
                                    );
                                }
                            }
                        }
                    }
                }
                RenderedMark::Platter {
                    bounds,
                    tint,
                    radius,
                    ..
                } => {
                    let pop = {
                        let decay = (-SKYDIVE_SPRING_ALPHA * elapsed_s.max(0.0)).exp();
                        let s = 1.0
                            - decay * (SKYDIVE_SPRING_OMEGA_D * elapsed_s.max(0.0)).cos() * 0.06;
                        s.clamp(0.92, 1.04) as f32
                    };
                    let b = Bounds {
                        x: (bounds.x + bounds.width * (1.0 - pop) * 0.5) * dpr,
                        y: (bounds.y + bounds.height * (1.0 - pop) * 0.5) * dpr,
                        width: bounds.width * pop * dpr,
                        height: bounds.height * pop * dpr,
                    };
                    self.draw_gpu_soft_shadow(b, *radius * dpr, 14.0 * dpr, 0.92);
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: b.x,
                            top: b.y,
                            right: b.x + b.width,
                            bottom: b.y + b.height,
                        },
                        radiusX: *radius * dpr,
                        radiusY: *radius * dpr,
                    };
                    if let Some(bg) = self.make_brush(Rgba::from_hex(tint, 0.96)) {
                        self.d2d_ctx.FillRoundedRectangle(&rr, &bg);
                    }
                    if let Some(bd) = self.make_brush(Rgba::from_hex(&frame.tokens.accent, 0.68)) {
                        self.d2d_ctx
                            .DrawRoundedRectangle(&rr, &bd, (1.4 * dpr).max(1.1), None);
                    }
                }
                RenderedMark::Reply {
                    bounds,
                    title,
                    lines,
                    interval_ms,
                    instant,
                    tint,
                    accent: r_accent,
                    radius,
                    ..
                } => {
                    let pop = {
                        let decay = (-SKYDIVE_SPRING_ALPHA * elapsed_s.max(0.0)).exp();
                        let s = 1.0
                            - decay * (SKYDIVE_SPRING_OMEGA_D * elapsed_s.max(0.0)).cos() * 0.05;
                        s.clamp(0.93, 1.03) as f32
                    };
                    let b = Bounds {
                        x: (bounds.x + bounds.width * (1.0 - pop) * 0.5) * dpr,
                        y: (bounds.y + bounds.height * (1.0 - pop) * 0.5) * dpr,
                        width: bounds.width * pop * dpr,
                        height: bounds.height * pop * dpr,
                    };
                    let ac = Rgba::from_hex(r_accent, 1.0);
                    self.draw_gpu_soft_shadow(b, *radius * dpr, 16.0 * dpr, 0.94);
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: b.x,
                            top: b.y,
                            right: b.x + b.width,
                            bottom: b.y + b.height,
                        },
                        radiusX: *radius * dpr,
                        radiusY: *radius * dpr,
                    };
                    if let Some(bg) = self.make_brush(Rgba::from_hex(tint, 0.94)) {
                        self.d2d_ctx.FillRoundedRectangle(&rr, &bg);
                    }
                    if let Some(bd) = self.make_brush(ac.with_alpha(0.58)) {
                        self.d2d_ctx
                            .DrawRoundedRectangle(&rr, &bd, (1.3 * dpr).max(1.0), None);
                    }
                    if title.is_some() {
                        if let Some(ab) = self.make_brush(ac) {
                            let dr = 4.6 * frame.scale * dpr;
                            self.d2d_ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(
                                        b.x + 19.0 * frame.scale * dpr,
                                        b.y + 20.0 * frame.scale * dpr,
                                    ),
                                    radiusX: dr,
                                    radiusY: dr,
                                },
                                &ab,
                            );
                        }
                        if let Some(db) = self.make_brush(Rgba::WHITE.with_alpha(0.14)) {
                            let dy = b.y + 34.0 * frame.scale * dpr;
                            self.d2d_ctx.DrawLine(
                                v2(b.x + 12.0 * dpr, dy),
                                v2(b.x + b.width - 12.0 * dpr, dy),
                                &db,
                                1.0,
                                None,
                            );
                        }
                    }
                    let total_s = if *instant {
                        0.0
                    } else {
                        (lines.len() as f64) * (f64::from(*interval_ms) / 1000.0)
                    };
                    let frac = if total_s <= 0.001 {
                        1.0_f32
                    } else {
                        (elapsed_s / total_s).clamp(0.04, 1.0) as f32
                    };
                    if let Some(ab) = self.make_brush(ac.with_alpha(0.88)) {
                        let bar = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: b.x + 14.0 * dpr,
                                top: b.y + b.height - 4.5 * dpr,
                                right: b.x + 14.0 * dpr + ((b.width - 28.0 * dpr) * frac).max(8.0),
                                bottom: b.y + b.height - 2.0 * dpr,
                            },
                            radiusX: 1.5 * dpr,
                            radiusY: 1.5 * dpr,
                        };
                        self.d2d_ctx.FillRoundedRectangle(&bar, &ab);
                    }
                }
                RenderedMark::Note {
                    anchor,
                    placement,
                    heading,
                    appearance,
                    color,
                    ..
                } => {
                    if *appearance == NoteAppearance::Margin {
                        // Clean borderless Skydive reading margin note (zero card box).
                    } else {
                        let note_accent = color
                            .as_deref()
                            .map(|hex| Rgba::from_hex(hex, 1.0))
                            .unwrap_or(accent);
                        let card_w = 276.0 * frame.scale * dpr;
                        let card_h =
                            (if heading.is_some() { 94.0 } else { 66.0 }) * frame.scale * dpr;
                        let gap = 20.0 * frame.scale * dpr;
                        let ax = anchor.x * dpr;
                        let ay = anchor.y * dpr;
                        let (mut cx, mut cy) = match placement {
                            Placement::Right => (ax + gap, ay - card_h * 0.5),
                            Placement::Left => (ax - gap - card_w, ay - card_h * 0.5),
                            Placement::Top => (ax - card_w * 0.5, ay - gap - card_h),
                            Placement::Bottom => (ax - card_w * 0.5, ay + gap),
                        };
                        cx = cx.clamp(
                            12.0 * dpr,
                            (self.width as f32 - card_w - 12.0 * dpr).max(0.0),
                        );
                        cy = cy.clamp(
                            12.0 * dpr,
                            (self.height as f32 - card_h - 12.0 * dpr).max(0.0),
                        );
                        let ex = ax.clamp(cx, cx + card_w);
                        let ey = ay.clamp(cy, cy + card_h);
                        if let Some(ab) = self.make_brush(note_accent) {
                            let style = self.make_round_style();
                            self.d2d_ctx.DrawLine(
                                v2(ax, ay),
                                v2(ex, ey),
                                &ab,
                                (2.2 * frame.scale * dpr).max(1.5),
                                style.as_ref(),
                            );
                            self.d2d_ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(ax, ay),
                                    radiusX: 4.6 * frame.scale * dpr,
                                    radiusY: 4.6 * frame.scale * dpr,
                                },
                                &ab,
                            );
                        }
                        let card = Bounds {
                            x: cx,
                            y: cy,
                            width: card_w,
                            height: card_h,
                        };
                        self.draw_gpu_soft_shadow(card, 12.0 * dpr, 12.0 * dpr, 0.88);
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: cx,
                                top: cy,
                                right: cx + card_w,
                                bottom: cy + card_h,
                            },
                            radiusX: 12.0 * dpr,
                            radiusY: 12.0 * dpr,
                        };
                        if let Some(bg) =
                            self.make_brush(Rgba::from_hex(&frame.tokens.note_bg, 0.95))
                        {
                            self.d2d_ctx.FillRoundedRectangle(&rr, &bg);
                        }
                        if let Some(bd) = self.make_brush(note_accent.with_alpha(0.78)) {
                            self.d2d_ctx
                                .DrawRoundedRectangle(&rr, &bd, (1.5 * dpr).max(1.0), None);
                        }
                    }
                }
                RenderedMark::Callout {
                    anchor,
                    badge_center,
                    step,
                    label,
                    placement,
                    color,
                    ..
                } => {
                    let ac = Rgba::from_hex(color, 1.0);
                    let ax = anchor.x * dpr;
                    let ay = anchor.y * dpr;
                    let layout = callout_pill_layout(
                        *anchor,
                        *badge_center,
                        *placement,
                        label.as_ref().map(|s| s.chars().count()).unwrap_or(0),
                        frame.scale,
                        dpr,
                        self.width as f32,
                        self.height as f32,
                    );
                    // Smooth curved quadratic Bézier leader from pill perimeter edge to target pin
                    if let (Ok(pg), Some(ab)) = (
                        self.d2d_factory.CreatePathGeometry(),
                        self.make_brush(ac.with_alpha(0.92)),
                    ) {
                        if let Ok(sink) = pg.Open() {
                            let l0 = layout.leader_start;
                            let lc = layout.leader_control;
                            let l2 = Point { x: ax, y: ay };
                            sink.BeginFigure(v2(l0.x, l0.y), D2D1_FIGURE_BEGIN_HOLLOW);
                            for k in 1..=20 {
                                let u = k as f32 / 20.0;
                                let inv = 1.0 - u;
                                sink.AddLine(v2(
                                    inv * inv * l0.x + 2.0 * inv * u * lc.x + u * u * l2.x,
                                    inv * inv * l0.y + 2.0 * inv * u * lc.y + u * u * l2.y,
                                ));
                            }
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            if sink.Close().is_ok() {
                                let round = self.make_round_style();
                                if let Some(gb) = self.make_brush(ac.with_alpha(0.18)) {
                                    self.d2d_ctx.DrawGeometry(
                                        &pg,
                                        &gb,
                                        (4.5 * frame.scale * dpr).max(3.0),
                                        round.as_ref(),
                                    );
                                }
                                self.d2d_ctx.DrawGeometry(
                                    &pg,
                                    &ab,
                                    (2.0 * frame.scale * dpr).max(1.5),
                                    round.as_ref(),
                                );
                            }
                        }
                    }
                    // Double-halo target pin at anchor
                    if let Some(hb) = self.make_brush(ac.with_alpha(0.24)) {
                        self.d2d_ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: v2(ax, ay),
                                radiusX: 8.5 * frame.scale * dpr,
                                radiusY: 8.5 * frame.scale * dpr,
                            },
                            &hb,
                        );
                    }
                    if let Some(ab) = self.make_brush(ac) {
                        self.d2d_ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: v2(ax, ay),
                                radiusX: 4.2 * frame.scale * dpr,
                                radiusY: 4.2 * frame.scale * dpr,
                            },
                            &ab,
                        );
                    }
                    if let Some(wb) = self.make_brush(Rgba::WHITE) {
                        self.d2d_ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: v2(ax, ay),
                                radiusX: 1.7 * frame.scale * dpr,
                                radiusY: 1.7 * frame.scale * dpr,
                            },
                            &wb,
                        );
                    }
                    // Unified sleek frosted dark-glass pill with top catchlight + nested step badge
                    let pill = layout.pill;
                    let pill_r = pill.height * 0.5;
                    self.draw_gpu_soft_shadow(pill, pill_r, 12.0 * dpr, 0.88);
                    let prr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: pill.x,
                            top: pill.y,
                            right: pill.x + pill.width,
                            bottom: pill.y + pill.height,
                        },
                        radiusX: pill_r,
                        radiusY: pill_r,
                    };
                    if let Some(bg) = self.make_brush(Rgba::from_rgba8(15, 20, 30, 238)) {
                        self.d2d_ctx.FillRoundedRectangle(&prr, &bg);
                    }
                    // Subtle top specular highlight hairline
                    if let Some(hl) = self.make_brush(Rgba::WHITE.with_alpha(0.18)) {
                        self.d2d_ctx.DrawLine(
                            v2(pill.x + pill_r * 0.75, pill.y + 1.0 * dpr),
                            v2(pill.x + pill.width - pill_r * 0.75, pill.y + 1.0 * dpr),
                            &hl,
                            (1.0 * dpr).max(1.0),
                            None,
                        );
                    }
                    if let Some(bd) = self.make_brush(ac.with_alpha(0.58)) {
                        self.d2d_ctx
                            .DrawRoundedRectangle(&prr, &bd, (1.25 * dpr).max(1.0), None);
                    }
                    let pop = spring_pop_scale((elapsed_s / 0.30).clamp(0.0, 1.0)) as f32;
                    let br = layout.badge_radius * pop;
                    let bx = layout.badge_center.x;
                    let by = layout.badge_center.y;
                    let ell = D2D1_ELLIPSE {
                        point: v2(bx, by),
                        radiusX: br,
                        radiusY: br,
                    };
                    if let Some(ab) = self.make_brush(ac) {
                        self.d2d_ctx.FillEllipse(&ell, &ab);
                    }
                    if let (Some(wb), Some(fmt)) = (
                        self.make_brush(Rgba::WHITE),
                        self.make_format_centered("Segoe UI", 13.0 * frame.scale * dpr, true),
                    ) {
                        let num: Vec<u16> = step.to_string().encode_utf16().collect();
                        let nrc = D2D_RECT_F {
                            left: bx - br,
                            top: by - br,
                            right: bx + br,
                            bottom: by + br,
                        };
                        self.d2d_ctx.DrawText(
                            &num,
                            &fmt,
                            &nrc,
                            &wb,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }
                RenderedMark::Pointer { .. } => {
                    // Rendered in Pass 5.5 via `draw_gpu_pointer` above ink & typography.
                }
                RenderedMark::Brush {
                    segments,
                    stroke_width,
                    stroke_color,
                    opacity,
                    ink,
                    ..
                } if ink.is_empty() => {
                    if let Some(b) = self.make_brush(Rgba::from_hex(stroke_color, *opacity)) {
                        let style = self.make_round_style();
                        for seg in segments {
                            for pair in seg.windows(2) {
                                self.d2d_ctx.DrawLine(
                                    v2(pair[0].x * dpr, pair[0].y * dpr),
                                    v2(pair[1].x * dpr, pair[1].y * dpr),
                                    &b,
                                    *stroke_width * dpr,
                                    style.as_ref(),
                                );
                            }
                        }
                    }
                }
                RenderedMark::Polyline {
                    segments,
                    stroke_width,
                    ink,
                    ..
                }
                | RenderedMark::Freehand {
                    segments,
                    stroke_width,
                    ink,
                    ..
                } if ink.is_empty() => {
                    if let Some(b) = self.make_brush(stroke_col) {
                        let style = self.make_round_style();
                        for seg in segments {
                            for pair in seg.windows(2) {
                                self.d2d_ctx.DrawLine(
                                    v2(pair[0].x * dpr, pair[0].y * dpr),
                                    v2(pair[1].x * dpr, pair[1].y * dpr),
                                    &b,
                                    *stroke_width * dpr,
                                    style.as_ref(),
                                );
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        fn update_pointer_trails(&mut self, frame: Option<&RenderFrame>, elapsed_s: f64) {
            let Some(f) = frame else {
                self.pointer_trails.clear();
                return;
            };
            // Aligned with Skydive.exe (`ev_a7ed1e9b…`): 22 ms fade-in + 105 ms
            // fade-out (~145 ms hard TTL) so the motion trail vanishes cleanly
            // the instant the cursor stops without leaving a frozen tail.
            const TRAIL_TTL_S: f64 = 0.145;
            let mut active: Vec<String> = Vec::new();
            let min_step = 2.0_f32;
            let max_jump = 420.0_f32;
            for item in &f.items {
                if let RenderedMark::Pointer {
                    id,
                    position,
                    trail,
                    smear,
                    ..
                } = item
                {
                    if *trail == Some(true) || *smear == Some(true) {
                        active.push(id.clone());
                        let pt = (position.x, position.y, elapsed_s);
                        let entry = self.pointer_trails.entry(id.clone()).or_default();
                        entry
                            .retain(|&(_, _, ts)| elapsed_s >= ts && elapsed_s - ts <= TRAIL_TTL_S);
                        if let Some(&(lx, ly, _)) = entry.last() {
                            let dist = (pt.0 - lx).hypot(pt.1 - ly);
                            if dist > max_jump {
                                entry.clear();
                                entry.push(pt);
                            } else if dist >= min_step {
                                entry.push(pt);
                            }
                        } else {
                            entry.push(pt);
                        }
                        while entry.len() > 16 {
                            entry.remove(0);
                        }
                    } else {
                        self.pointer_trails.remove(id);
                    }
                }
            }
            self.pointer_trails
                .retain(|k, _| active.iter().any(|a| a == k));
        }

        unsafe fn load_sprite_bitmap(&self, path: &str) -> Option<ID2D1Bitmap1> {
            let trimmed = path.trim();
            if trimmed.is_empty() {
                return None;
            }
            if let Some(cached) = self.sprite_cache.borrow().get(trimmed) {
                return cached.clone();
            }
            let loaded = (|| -> Option<ID2D1Bitmap1> {
                let p = Path::new(trimmed);
                if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                    return None;
                }
                let meta = std::fs::metadata(p).ok()?;
                if !meta.is_file() || meta.len() == 0 || meta.len() > 2 * 1024 * 1024 {
                    return None;
                }
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let wic: IWICImagingFactory =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
                let wide = HSTRING::from(trimmed);
                let decoder = wic
                    .CreateDecoderFromFilename(
                        &wide,
                        None,
                        GENERIC_READ,
                        WICDecodeMetadataCacheOnLoad,
                    )
                    .ok()?;
                let frame0 = decoder.GetFrame(0).ok()?;
                let converter = wic.CreateFormatConverter().ok()?;
                converter
                    .Initialize(
                        &frame0,
                        &GUID_WICPixelFormat32bppPBGRA,
                        WICBitmapDitherTypeNone,
                        None,
                        0.0,
                        WICBitmapPaletteTypeCustom,
                    )
                    .ok()?;
                self.d2d_ctx
                    .CreateBitmapFromWicBitmap(&converter, None)
                    .ok()
            })();
            let mut cache = self.sprite_cache.borrow_mut();
            if cache.len() >= 64 {
                cache.clear();
            }
            cache.insert(trimmed.to_owned(), loaded.clone());
            loaded
        }

        unsafe fn draw_gpu_pointer(
            &self,
            frame: &RenderFrame,
            item: &RenderedMark,
            elapsed_s: f64,
            dpr: f32,
        ) {
            let RenderedMark::Pointer {
                id,
                position,
                angle,
                color,
                state,
                label,
                treatment,
                trail,
                smear,
                sprite_path,
                sprite_hotspot,
                sprite_size,
                badge_path,
                accent: accent_hex,
                ..
            } = item
            else {
                return;
            };

            let is_skydive = matches!(treatment, Some(PointerTreatment::Skydive));
            let px = position.x * dpr;
            let py = position.y * dpr;
            let base_scale = if is_skydive { 1.18 } else { 1.0 };
            let press_mul = match state {
                PointerState::Press => 0.90,
                PointerState::Drag => 1.04,
                PointerState::Hover => 1.0,
            };
            let sc = frame.scale * dpr * base_scale * press_mul;
            let rad = angle.to_radians();
            let (sa, ca) = rad.sin_cos();

            // Studio semantic color tokens for the Skydive companion cursor, honoring
            // explicit Artwork profile accent hex (e.g. #16B9E6 / #E9AD55 / #62C6D2).
            let accent = if let Some(hex) = accent_hex.as_deref() {
                match state {
                    PointerState::Press => Rgba::from_rgba8(89, 221, 177, 255),
                    _ => Rgba::from_hex(hex, 1.0),
                }
            } else if is_skydive {
                match state {
                    PointerState::Press => Rgba::from_rgba8(89, 221, 177, 255),
                    PointerState::Drag => Rgba::from_rgba8(131, 226, 249, 255),
                    PointerState::Hover => Rgba::from_rgba8(87, 212, 243, 255),
                }
            } else {
                Rgba::from_hex(color, 1.0)
            };

            // 1. Skydive-aligned comet motion trail & velocity smear (`ev_a7ed1e9b…`):
            // 105 ms smooth fade-out, 160 px max normal arc / 76 px smear arc,
            // exponential spatial decay `exp(-arc / 38.0)` and temporal decay `exp(-age / 0.055)`.
            if *trail == Some(true) || *smear == Some(true) {
                if let Some(pts) = self.pointer_trails.get(id) {
                    if pts.len() >= 2 {
                        let head_age = (elapsed_s - pts[pts.len() - 1].2).max(0.0);
                        // Fade out smoothly over 105 ms once motion stops.
                        let motion_fade = (1.0 - (head_age / 0.105)).clamp(0.0, 1.0) as f32;
                        if motion_fade > 0.02 {
                            let style = self.make_round_style();
                            let n = pts.len();
                            if *trail == Some(true) {
                                let mut arc_from_head = 0.0_f32;
                                for idx in (0..n - 1).rev() {
                                    let a = pts[idx];
                                    let b = pts[idx + 1];
                                    let seg_dips = (b.0 - a.0).hypot(b.1 - a.1);
                                    let remain = 160.0 - arc_from_head;
                                    if remain <= 0.5 {
                                        break;
                                    }
                                    if seg_dips < 0.1 {
                                        continue;
                                    }
                                    let (a_x, a_y, drawn_len) = if seg_dips > remain {
                                        let t = remain / seg_dips;
                                        (b.0 + (a.0 - b.0) * t, b.1 + (a.1 - b.1) * t, remain)
                                    } else {
                                        (a.0, a.1, seg_dips)
                                    };
                                    let age_s = (elapsed_s - b.2).max(0.0) as f32;
                                    let spatial = (-arc_from_head / 38.0).exp();
                                    let temporal = (-age_s / 0.055).exp();
                                    let alpha =
                                        (0.40 * spatial * temporal * motion_fade).clamp(0.0, 0.42);
                                    let width = (1.1 + 3.4 * (-arc_from_head / 48.0).exp())
                                        * frame.scale
                                        * dpr;
                                    if alpha >= 0.015 {
                                        if let Some(tb) = self.make_brush(accent.with_alpha(alpha))
                                        {
                                            self.d2d_ctx.DrawLine(
                                                v2(a_x * dpr, a_y * dpr),
                                                v2(b.0 * dpr, b.1 * dpr),
                                                &tb,
                                                width,
                                                style.as_ref(),
                                            );
                                        }
                                    }
                                    arc_from_head += drawn_len;
                                }
                            }
                            if *smear == Some(true) && head_age < 0.085 {
                                let prev = pts[n - 2];
                                let (lx, ly) = (prev.0 * dpr, prev.1 * dpr);
                                let seg_dips = (position.x - prev.0).hypot(position.y - prev.1);
                                if (3.0..=76.0).contains(&seg_dips) {
                                    let smear_alpha =
                                        (0.26 * (seg_dips / 28.0).tanh() * motion_fade)
                                            .clamp(0.0, 0.28);
                                    if smear_alpha >= 0.02 {
                                        if let Some(sb) =
                                            self.make_brush(accent.with_alpha(smear_alpha))
                                        {
                                            self.d2d_ctx.DrawLine(
                                                v2(lx, ly),
                                                v2(px, py),
                                                &sb,
                                                (4.8 * frame.scale * dpr).max(1.8),
                                                style.as_ref(),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Load sprite up front so we avoid drawing redundant ambient rings behind crisp PNGs.
            let sprite_bmp = sprite_path
                .as_deref()
                .and_then(|p| self.load_sprite_bitmap(p));

            if is_skydive {
                let pulse = 0.5 + 0.5 * (elapsed_s * 6.4).sin() as f32;
                // 2. Subtle ambient aura ONLY for vector fallback (never muddies crisp PNG avatars).
                if sprite_bmp.is_none() {
                    let aura_x = px + (8.5 * ca - 12.5 * sa) * sc;
                    let aura_y = py + (8.5 * sa + 12.5 * ca) * sc;
                    if let Some(inner) = self.make_brush(accent.with_alpha(0.14)) {
                        self.d2d_ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: v2(aura_x, aura_y),
                                radiusX: 11.0 * sc,
                                radiusY: 11.0 * sc,
                            },
                            &inner,
                        );
                    }
                }

                // 3. Precision hotspot contact ring ONLY on active Press / Drag (never idle Hover clutter).
                match state {
                    PointerState::Press => {
                        let r = (10.5 + 2.8 * pulse) * frame.scale * dpr;
                        if let Some(fb) = self.make_brush(accent.with_alpha(0.20)) {
                            self.d2d_ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(px, py),
                                    radiusX: r,
                                    radiusY: r,
                                },
                                &fb,
                            );
                        }
                        if let Some(sb) = self.make_brush(accent.with_alpha(0.92)) {
                            self.d2d_ctx.DrawEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(px, py),
                                    radiusX: r,
                                    radiusY: r,
                                },
                                &sb,
                                (1.9 * dpr).max(1.3),
                                None,
                            );
                        }
                    }
                    PointerState::Drag => {
                        let r = (11.5 + 1.4 * pulse) * frame.scale * dpr;
                        if let Some(fb) = self.make_brush(accent.with_alpha(0.14)) {
                            self.d2d_ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(px, py),
                                    radiusX: r,
                                    radiusY: r,
                                },
                                &fb,
                            );
                        }
                        if let Some(sb) = self.make_brush(accent.with_alpha(0.86)) {
                            self.d2d_ctx.DrawEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(px, py),
                                    radiusX: r,
                                    radiusY: r,
                                },
                                &sb,
                                (1.7 * dpr).max(1.2),
                                None,
                            );
                        }
                    }
                    PointerState::Hover => {}
                }
            }

            // 4. Official Artwork PNG Avatar Sprite (preferred when provided) OR sculpted vector fallback
            let mut rendered_sprite_px: Option<f32> = None;
            if let Some(bmp) = sprite_bmp {
                let logical_sz = sprite_size.unwrap_or(58.0).clamp(24.0, 144.0);
                let draw_px = logical_sz * frame.scale * dpr * press_mul;
                let [hx, hy] = sprite_hotspot.unwrap_or([0.125, 0.125]);
                let left = px - hx * draw_px;
                let top = py - hy * draw_px;
                let dst = D2D_RECT_F {
                    left,
                    top,
                    right: left + draw_px,
                    bottom: top + draw_px,
                };
                self.d2d_ctx.DrawBitmap(
                    &bmp,
                    Some(&dst),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
                if let Some(badge_bmp) = badge_path
                    .as_deref()
                    .and_then(|p| self.load_sprite_bitmap(p))
                {
                    let b_sz = draw_px * 0.78;
                    let b_dst = D2D_RECT_F {
                        left: left + draw_px * 0.44,
                        top: top + draw_px * 0.44,
                        right: left + draw_px * 0.44 + b_sz,
                        bottom: top + draw_px * 0.44 + b_sz,
                    };
                    self.d2d_ctx.DrawBitmap(
                        &badge_bmp,
                        Some(&b_dst),
                        1.0,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        None,
                        None,
                    );
                }
                rendered_sprite_px = Some(draw_px);
            } else {
                // Sculpted vector pointer fallback
                let raw: [(f32, f32); 7] = if is_skydive {
                    [
                        (0.0, 0.0),
                        (1.4, 24.4),
                        (7.4, 18.4),
                        (11.8, 27.6),
                        (15.6, 25.8),
                        (11.0, 16.8),
                        (20.2, 15.6),
                    ]
                } else {
                    [
                        (0.0, 0.0),
                        (0.0, 23.0),
                        (6.2, 17.5),
                        (10.8, 27.0),
                        (15.0, 25.0),
                        (10.4, 15.6),
                        (18.5, 15.6),
                    ]
                };

                let map_pt = |lx: f32, ly: f32, ox: f32, oy: f32| {
                    v2(
                        px + ox + (lx * ca - ly * sa) * sc,
                        py + oy + (lx * sa + ly * ca) * sc,
                    )
                };

                // Grounded drop shadow
                if is_skydive {
                    if let Ok(spg) = self.d2d_factory.CreatePathGeometry() {
                        if let Ok(ssink) = spg.Open() {
                            let sh_x = 1.6 * dpr;
                            let sh_y = 2.6 * dpr;
                            ssink.BeginFigure(
                                map_pt(raw[0].0, raw[0].1, sh_x, sh_y),
                                D2D1_FIGURE_BEGIN_FILLED,
                            );
                            for &(lx, ly) in &raw[1..] {
                                ssink.AddLine(map_pt(lx, ly, sh_x, sh_y));
                            }
                            ssink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            if ssink.Close().is_ok() {
                                if let Some(shb) = self.make_brush(Rgba::from_rgba8(4, 10, 22, 132))
                                {
                                    self.d2d_ctx.FillGeometry(&spg, &shb, None);
                                }
                            }
                        }
                    }
                }

                // Main sculpted pointer body
                if let Ok(pg) = self.d2d_factory.CreatePathGeometry() {
                    if let Ok(sink) = pg.Open() {
                        sink.BeginFigure(
                            map_pt(raw[0].0, raw[0].1, 0.0, 0.0),
                            D2D1_FIGURE_BEGIN_FILLED,
                        );
                        for &(lx, ly) in &raw[1..] {
                            sink.AddLine(map_pt(lx, ly, 0.0, 0.0));
                        }
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if sink.Close().is_ok() {
                            if let Some(fb) = self.make_brush(accent) {
                                self.d2d_ctx.FillGeometry(&pg, &fb, None);
                            }
                            let stroke_col = if is_skydive {
                                Rgba::from_rgba8(13, 23, 40, 248) // --dcc-canvas (#0D1728)
                            } else {
                                Rgba::from_rgba8(10, 12, 18, 240)
                            };
                            if let Some(sb) = self.make_brush(stroke_col) {
                                self.d2d_ctx.DrawGeometry(
                                    &pg,
                                    &sb,
                                    (if is_skydive { 2.1 } else { 1.8 } * dpr).max(1.2),
                                    None,
                                );
                            }
                        }
                    }
                }

                // Leading-edge specular highlight for dark DCC viewports
                if is_skydive {
                    if let Some(hl) = self.make_brush(Rgba::from_rgba8(230, 251, 255, 210)) {
                        let style = self.make_round_style();
                        let tip_in = map_pt(1.4, 2.6, 0.0, 0.0);
                        self.d2d_ctx.DrawLine(
                            tip_in,
                            map_pt(2.4, 19.6, 0.0, 0.0),
                            &hl,
                            (1.1 * dpr).max(0.9),
                            style.as_ref(),
                        );
                        self.d2d_ctx.DrawLine(
                            tip_in,
                            map_pt(16.4, 14.5, 0.0, 0.0),
                            &hl,
                            (1.1 * dpr).max(0.9),
                            style.as_ref(),
                        );
                    }
                }
            }

            // 5. Optional Studio Companion Role Capsule (skipped whenever empty/None)
            if let Some(txt) = label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let text_units: f32 = txt
                    .chars()
                    .map(|c| if c.is_ascii() { 7.5 } else { 13.4 })
                    .sum();
                let ph = (if is_skydive { 26.0 } else { 24.0 }) * frame.scale * dpr;
                let dot_space = if is_skydive { 18.0 } else { 0.0 };
                let pw = ((text_units + dot_space + 22.0) * frame.scale * dpr)
                    .max((if is_skydive { 82.0 } else { 64.0 }) * dpr);
                let (ox_pill, oy_pill) = if let Some(sp) = rendered_sprite_px {
                    (sp * 0.78, sp * 0.66)
                } else {
                    (
                        (if is_skydive { 19.0 } else { 18.0 }) * sc,
                        (if is_skydive { 21.0 } else { 20.0 }) * sc,
                    )
                };
                let pill_x = (px + ox_pill).min((self.width as f32 - pw - 6.0).max(0.0));
                let pill_y = (py + oy_pill).min((self.height as f32 - ph - 6.0).max(0.0));
                if is_skydive {
                    self.draw_gpu_soft_shadow(
                        Bounds {
                            x: pill_x,
                            y: pill_y,
                            width: pw,
                            height: ph,
                        },
                        ph * 0.5,
                        10.0 * dpr,
                        0.72,
                    );
                }
                let prr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: pill_x,
                        top: pill_y,
                        right: pill_x + pw,
                        bottom: pill_y + ph,
                    },
                    radiusX: ph * 0.5,
                    radiusY: ph * 0.5,
                };
                let bg_col = if is_skydive {
                    Rgba::from_rgba8(13, 23, 40, 238) // Studio --dcc-canvas glass
                } else {
                    Rgba::from_rgba8(16, 20, 30, 236)
                };
                let fg_col = if is_skydive {
                    Rgba::from_rgba8(241, 247, 252, 255) // Studio --dcc-text (#F1F7FC)
                } else {
                    Rgba::WHITE
                };
                let border_col = if is_skydive {
                    accent.with_alpha(0.84)
                } else {
                    Rgba::from_hex(color, 0.78)
                };
                let pill_fam = if contains_cjk(txt) {
                    "Microsoft YaHei UI"
                } else {
                    "Segoe UI"
                };
                if let (Some(bg), Some(bd), Some(fg), Some(fmt)) = (
                    self.make_brush(bg_col),
                    self.make_brush(border_col),
                    self.make_brush(fg_col),
                    self.make_format_centered(pill_fam, 12.5 * frame.scale * dpr, true),
                ) {
                    self.d2d_ctx.FillRoundedRectangle(&prr, &bg);
                    self.d2d_ctx.DrawRoundedRectangle(
                        &prr,
                        &bd,
                        (if is_skydive { 1.25 } else { 1.1 } * dpr).max(1.0),
                        None,
                    );
                    if is_skydive {
                        // Subtle top glass catchlight
                        if let Some(cap) = self.make_brush(Rgba::from_rgba8(255, 255, 255, 36)) {
                            self.d2d_ctx.DrawLine(
                                v2(pill_x + ph * 0.48, pill_y + 1.2 * dpr),
                                v2(pill_x + pw - ph * 0.48, pill_y + 1.2 * dpr),
                                &cap,
                                (1.0 * dpr).max(0.8),
                                None,
                            );
                        }
                        // Live pulsing status dot inside the pill
                        let dot_x = pill_x + 12.5 * frame.scale * dpr;
                        let dot_y = pill_y + ph * 0.5;
                        let dot_pulse = 0.82 + 0.18 * (elapsed_s * 5.2).sin() as f32;
                        if let Some(dh) = self.make_brush(accent.with_alpha(0.30)) {
                            self.d2d_ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(dot_x, dot_y),
                                    radiusX: 5.4 * frame.scale * dpr * dot_pulse,
                                    radiusY: 5.4 * frame.scale * dpr * dot_pulse,
                                },
                                &dh,
                            );
                        }
                        if let Some(dc) = self.make_brush(accent) {
                            self.d2d_ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: v2(dot_x, dot_y),
                                    radiusX: 3.1 * frame.scale * dpr,
                                    radiusY: 3.1 * frame.scale * dpr,
                                },
                                &dc,
                            );
                        }
                    }
                    let text_rect = D2D_RECT_F {
                        left: pill_x
                            + if is_skydive {
                                16.0 * frame.scale * dpr
                            } else {
                                0.0
                            },
                        top: pill_y,
                        right: pill_x + pw
                            - if is_skydive {
                                4.0 * frame.scale * dpr
                            } else {
                                0.0
                            },
                        bottom: pill_y + ph,
                    };
                    let wide: Vec<u16> = txt.encode_utf16().collect();
                    self.d2d_ctx.DrawText(
                        &wide,
                        &fmt,
                        &text_rect,
                        &fg,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }
        }

        unsafe fn readback_backbuffer(&mut self, out: &mut Vec<u8>) -> Result<(), String> {
            let back: ID3D11Texture2D = self
                .swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("GetBuffer(0): {e}"))?;
            if self.staging_tex.is_none() {
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                back.GetDesc(&mut desc);
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                desc.MiscFlags = 0;
                let mut st: Option<ID3D11Texture2D> = None;
                self.d3d_device
                    .CreateTexture2D(&desc, None, Some(&mut st))
                    .map_err(|e| format!("CreateTexture2D staging: {e}"))?;
                self.staging_tex = st;
            }
            let staging = self.staging_tex.as_ref().unwrap();
            self.d3d_context.CopyResource(staging, &back);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.d3d_context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| format!("Map staging: {e}"))?;
            let row_bytes = (self.width as usize) * 4;
            out.resize(row_bytes * self.height as usize, 0);
            let src_pitch = mapped.RowPitch as usize;
            let src_base = mapped.pData as *const u8;
            for y in 0..self.height as usize {
                let src = std::slice::from_raw_parts(src_base.add(y * src_pitch), row_bytes);
                out[y * row_bytes..(y + 1) * row_bytes].copy_from_slice(src);
            }
            self.d3d_context.Unmap(staging, 0);
            Ok(())
        }

        unsafe fn make_brush(&self, c: Rgba) -> Option<ID2D1SolidColorBrush> {
            self.d2d_ctx
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: c.r,
                        g: c.g,
                        b: c.b,
                        a: c.a,
                    },
                    None,
                )
                .ok()
        }

        unsafe fn make_format(
            &self,
            family: &str,
            size: f32,
            bold: bool,
            semibold: bool,
        ) -> Option<IDWriteTextFormat> {
            let weight = if bold {
                DWRITE_FONT_WEIGHT_BOLD
            } else if semibold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_REGULAR
            };
            let fam = HSTRING::from(family);
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    &fam,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size.max(8.0),
                    w!("en-US"),
                )
                .ok()?;
            let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            Some(fmt)
        }

        unsafe fn make_format_centered(
            &self,
            family: &str,
            size: f32,
            semibold: bool,
        ) -> Option<IDWriteTextFormat> {
            let weight = if semibold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_REGULAR
            };
            let fam = HSTRING::from(family);
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    &fam,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size.max(8.0),
                    w!("en-US"),
                )
                .ok()?;
            let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            Some(fmt)
        }

        unsafe fn draw_typography(&self, frame: &RenderFrame, elapsed_s: f64, dpr: f32) {
            for item in &frame.items {
                match item {
                    RenderedMark::Text {
                        position,
                        text,
                        font,
                        font_size,
                        emphasized,
                        color,
                        max_width,
                        align,
                        ..
                    } => {
                        let is_cjk = contains_cjk(text);
                        let family = match (font, is_cjk) {
                            (TextFont::Handwriting, true) => "YouYuan",
                            (TextFont::Handwriting, false) => "Segoe Print",
                            (TextFont::System, true) => "Microsoft YaHei UI",
                            (TextFont::System, false) => "Segoe UI",
                        };
                        let c = Rgba::from_hex(color, 1.0);
                        let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
                        if let (Some(fmt), Some(brush)) = (
                            self.make_format(family, font_size * dpr, false, *emphasized),
                            self.make_brush(c),
                        ) {
                            let dwrite_align = match align {
                                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                            };
                            let _ = fmt.SetTextAlignment(dwrite_align);
                            let w = max_width.unwrap_or(680.0) * dpr;
                            let wide: Vec<u16> = text.encode_utf16().collect();
                            let x = (position.x * dpr).round();
                            let y = (position.y * dpr).round();
                            if lum > 0.48 {
                                if let Some(shadow_brush) =
                                    self.make_brush(Rgba::from_rgba8(0, 0, 0, 175))
                                {
                                    let shadow_rc = D2D_RECT_F {
                                        left: (x + 1.5 * dpr).round(),
                                        top: (y + 1.5 * dpr).round(),
                                        right: (x + w + 1.5 * dpr).round(),
                                        bottom: (y + 320.0 * dpr).round(),
                                    };
                                    self.d2d_ctx.DrawText(
                                        &wide,
                                        &fmt,
                                        &shadow_rc,
                                        &shadow_brush,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                }
                            }
                            let rc = D2D_RECT_F {
                                left: x,
                                top: y,
                                right: (x + w).round(),
                                bottom: (y + 320.0 * dpr).round(),
                            };
                            self.d2d_ctx.DrawText(
                                &wide,
                                &fmt,
                                &rc,
                                &brush,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    }
                    RenderedMark::Note {
                        anchor,
                        placement,
                        heading,
                        body,
                        appearance,
                        badge_number,
                        color,
                        ..
                    } => {
                        let note_accent = color
                            .as_deref()
                            .map(|hex| Rgba::from_hex(hex, 1.0))
                            .unwrap_or_else(|| Rgba::from_hex(&frame.tokens.accent, 1.0));
                        if *appearance == NoteAppearance::Margin {
                            // Crisp borderless Skydive webpage reading margin note (`⑩ 行动前先检查安全`)!
                            let gap = 24.0 * frame.scale * dpr;
                            let margin_w = (320.0 * frame.scale * dpr).round();
                            let ax = anchor.x * dpr;
                            let ay = anchor.y * dpr;
                            let x = match placement {
                                Placement::Left => (ax - gap - margin_w).max(12.0 * dpr),
                                _ => (ax + gap)
                                    .min((self.width as f32 - margin_w - 12.0 * dpr).max(12.0)),
                            }
                            .round();
                            let mut ty = (ay - 12.0 * frame.scale * dpr).max(8.0 * dpr).round();
                            let fam = if contains_cjk(body)
                                || heading.as_deref().is_some_and(contains_cjk)
                            {
                                "Microsoft YaHei UI"
                            } else {
                                "Segoe UI"
                            };
                            if let Some(ab) = self.make_brush(note_accent) {
                                if let Some(h) = heading {
                                    let head_str = match badge_number {
                                        Some(n) => format!("{} {}", circled_badge_str(*n), h),
                                        None => h.clone(),
                                    };
                                    if let Some(h_fmt) =
                                        self.make_format(fam, 15.5 * frame.scale * dpr, false, true)
                                    {
                                        let wide: Vec<u16> = head_str.encode_utf16().collect();
                                        let rc = D2D_RECT_F {
                                            left: x,
                                            top: ty,
                                            right: x + margin_w,
                                            bottom: (ty + 34.0 * dpr).round(),
                                        };
                                        self.d2d_ctx.DrawText(
                                            &wide,
                                            &h_fmt,
                                            &rc,
                                            &ab,
                                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                                            DWRITE_MEASURING_MODE_NATURAL,
                                        );
                                        ty = (ty + 24.0 * frame.scale * dpr).round();
                                    }
                                }
                                let body_str = if heading.is_none() {
                                    match badge_number {
                                        Some(n) => format!("{} {}", circled_badge_str(*n), body),
                                        None => body.clone(),
                                    }
                                } else {
                                    body.clone()
                                };
                                if let Some(b_fmt) =
                                    self.make_format(fam, 14.5 * frame.scale * dpr, false, false)
                                {
                                    let wide: Vec<u16> = body_str.encode_utf16().collect();
                                    let rc = D2D_RECT_F {
                                        left: x,
                                        top: ty,
                                        right: x + margin_w,
                                        bottom: (ty + 150.0 * dpr).round(),
                                    };
                                    self.d2d_ctx.DrawText(
                                        &wide,
                                        &b_fmt,
                                        &rc,
                                        &ab,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                }
                            }
                        } else {
                            let fg = Rgba::from_hex(&frame.tokens.note_fg, 1.0);
                            let card_w = 276.0 * frame.scale * dpr;
                            let card_h =
                                (if heading.is_some() { 94.0 } else { 66.0 }) * frame.scale * dpr;
                            let gap = 20.0 * frame.scale * dpr;
                            let (mut cx, mut cy) = match placement {
                                Placement::Right => {
                                    (anchor.x * dpr + gap, anchor.y * dpr - card_h * 0.5)
                                }
                                Placement::Left => {
                                    (anchor.x * dpr - gap - card_w, anchor.y * dpr - card_h * 0.5)
                                }
                                Placement::Top => {
                                    (anchor.x * dpr - card_w * 0.5, anchor.y * dpr - gap - card_h)
                                }
                                Placement::Bottom => {
                                    (anchor.x * dpr - card_w * 0.5, anchor.y * dpr + gap)
                                }
                            };
                            cx = cx.clamp(
                                12.0 * dpr,
                                (self.width as f32 - card_w - 12.0 * dpr).max(0.0),
                            );
                            cy = cy.clamp(
                                12.0 * dpr,
                                (self.height as f32 - card_h - 12.0 * dpr).max(0.0),
                            );
                            if let (Some(ac_b), Some(fg_b)) =
                                (self.make_brush(note_accent), self.make_brush(fg))
                            {
                                let pad = 12.0 * dpr;
                                let mut ty = cy + pad;
                                if let Some(h) = heading {
                                    let hfam = if contains_cjk(h) {
                                        "YouYuan"
                                    } else {
                                        "Segoe Print"
                                    };
                                    if let Some(h_fmt) = self.make_format(
                                        hfam,
                                        15.5 * frame.scale * dpr,
                                        true,
                                        false,
                                    ) {
                                        let wide: Vec<u16> = h.encode_utf16().collect();
                                        let rc = D2D_RECT_F {
                                            left: cx + pad,
                                            top: ty,
                                            right: cx + card_w - pad,
                                            bottom: ty + 28.0 * dpr,
                                        };
                                        self.d2d_ctx.DrawText(
                                            &wide,
                                            &h_fmt,
                                            &rc,
                                            &ac_b,
                                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                                            DWRITE_MEASURING_MODE_NATURAL,
                                        );
                                        ty += 25.0 * frame.scale * dpr;
                                    }
                                }
                                let bfam = if contains_cjk(body) {
                                    "Microsoft YaHei UI"
                                } else {
                                    "Segoe UI"
                                };
                                if let Some(b_fmt) =
                                    self.make_format(bfam, 13.0 * frame.scale * dpr, false, false)
                                {
                                    let wide: Vec<u16> = body.encode_utf16().collect();
                                    let rc = D2D_RECT_F {
                                        left: cx + pad,
                                        top: ty,
                                        right: cx + card_w - pad,
                                        bottom: cy + card_h - pad,
                                    };
                                    self.d2d_ctx.DrawText(
                                        &wide,
                                        &b_fmt,
                                        &rc,
                                        &fg_b,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                }
                            }
                        }
                    }
                    RenderedMark::StatusPill {
                        bounds,
                        title,
                        detail,
                        color,
                        dismissible,
                        ..
                    } => {
                        let b = Bounds {
                            x: bounds.x * dpr,
                            y: bounds.y * dpr,
                            width: bounds.width * dpr,
                            height: bounds.height * dpr,
                        };
                        let x_left = b.x + 34.0 * frame.scale * dpr;
                        let x_right = b.x + b.width
                            - if *dismissible {
                                32.0 * frame.scale * dpr
                            } else {
                                12.0 * frame.scale * dpr
                            };
                        let fam =
                            if contains_cjk(title) || detail.as_deref().is_some_and(contains_cjk) {
                                "Microsoft YaHei UI"
                            } else {
                                "Segoe UI"
                            };
                        let _ = color;
                        if let (Some(wb), Some(fmt)) = (
                            self.make_brush(Rgba::WHITE.with_alpha(0.99)),
                            self.make_format(fam, 13.8 * frame.scale * dpr, false, true),
                        ) {
                            let top = if detail.is_some() {
                                b.y + 6.5 * frame.scale * dpr
                            } else {
                                b.y + (b.height - 19.0 * frame.scale * dpr) * 0.5
                            };
                            let wide: Vec<u16> = title.encode_utf16().collect();
                            let rc = D2D_RECT_F {
                                left: x_left,
                                top,
                                right: x_right.max(x_left + 40.0),
                                bottom: top + 22.0 * frame.scale * dpr,
                            };
                            self.d2d_ctx.DrawText(
                                &wide,
                                &fmt,
                                &rc,
                                &wb,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                        if let Some(det) = detail {
                            if let (Some(db), Some(dfmt)) = (
                                self.make_brush(Rgba::from_rgba8(220, 240, 255, 248)),
                                self.make_format(fam, 12.2 * frame.scale * dpr, false, false),
                            ) {
                                let wide: Vec<u16> = det.encode_utf16().collect();
                                let rc = D2D_RECT_F {
                                    left: x_left,
                                    top: b.y + 26.5 * frame.scale * dpr,
                                    right: x_right.max(x_left + 40.0),
                                    bottom: b.y + b.height - 3.5 * dpr,
                                };
                                self.d2d_ctx.DrawText(
                                    &wide,
                                    &dfmt,
                                    &rc,
                                    &db,
                                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                                    DWRITE_MEASURING_MODE_NATURAL,
                                );
                            }
                        }
                    }
                    RenderedMark::Whiteboard {
                        bounds,
                        title: Some(t),
                        background,
                        ..
                    } => {
                        let bg = Rgba::from_hex(background, 1.0);
                        let is_light = (0.299 * bg.r + 0.587 * bg.g + 0.114 * bg.b) > 0.55;
                        let title_col = if is_light {
                            Rgba::from_rgba8(24, 30, 44, 240)
                        } else {
                            Rgba::WHITE
                        };
                        if let (Some(fmt), Some(brush)) = (
                            self.make_format("Segoe UI", 13.5 * frame.scale * dpr, false, true),
                            self.make_brush(title_col),
                        ) {
                            let wide: Vec<u16> = t.encode_utf16().collect();
                            let rc = D2D_RECT_F {
                                left: (bounds.x + 64.0 * frame.scale) * dpr,
                                top: (bounds.y + 9.0 * frame.scale) * dpr,
                                right: (bounds.x + bounds.width - 14.0 * frame.scale) * dpr,
                                bottom: (bounds.y + 34.0 * frame.scale) * dpr,
                            };
                            self.d2d_ctx.DrawText(
                                &wide,
                                &fmt,
                                &rc,
                                &brush,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    }
                    RenderedMark::Reply {
                        bounds,
                        title,
                        lines,
                        interval_ms,
                        instant,
                        font_size,
                        line_height,
                        foreground,
                        accent,
                        padding_x,
                        padding_y,
                        ..
                    } => {
                        let fg = Rgba::from_hex(foreground, 0.96);
                        let ac = Rgba::from_hex(accent, 1.0);
                        if let (Some(fg_b), Some(ac_b)) = (self.make_brush(fg), self.make_brush(ac))
                        {
                            let x = (bounds.x + padding_x) * dpr;
                            let right = (bounds.x + bounds.width - padding_x) * dpr;
                            let mut y = (bounds.y + padding_y) * dpr;
                            if let Some(t) = title {
                                if let Some(t_fmt) = self.make_format(
                                    "Segoe UI",
                                    (font_size + 1.0) * dpr,
                                    true,
                                    false,
                                ) {
                                    let wide: Vec<u16> = t.encode_utf16().collect();
                                    let rc = D2D_RECT_F {
                                        left: x + 16.0 * frame.scale * dpr,
                                        top: y - 1.0 * dpr,
                                        right,
                                        bottom: y + 26.0 * dpr,
                                    };
                                    self.d2d_ctx.DrawText(
                                        &wide,
                                        &t_fmt,
                                        &rc,
                                        &ac_b,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                }
                                y += 28.0 * frame.scale * dpr;
                            }
                            let step_s = (f64::from(*interval_ms) / 1000.0).max(0.012);
                            if let Some(l_fmt) =
                                self.make_format("Segoe UI", font_size * dpr, false, false)
                            {
                                for (idx, line) in lines.iter().enumerate() {
                                    let line_start = idx as f64 * step_s;
                                    if !*instant && elapsed_s < line_start {
                                        break;
                                    }
                                    // Smooth character-by-character typewriter glide inside each line's interval!
                                    let display_text = if *instant {
                                        line.clone()
                                    } else {
                                        let u = ((elapsed_s - line_start) / (step_s * 0.85))
                                            .clamp(0.0, 1.0);
                                        if u >= 1.0 {
                                            line.clone()
                                        } else {
                                            let chars: Vec<char> = line.chars().collect();
                                            let take = ((chars.len() as f64 * u).ceil() as usize)
                                                .clamp(1, chars.len());
                                            let mut s: String = chars[..take].iter().collect();
                                            s.push('▍');
                                            s
                                        }
                                    };
                                    let wide: Vec<u16> = display_text.encode_utf16().collect();
                                    let rc = D2D_RECT_F {
                                        left: x,
                                        top: y,
                                        right,
                                        bottom: y + (line_height + 4.0) * dpr,
                                    };
                                    self.d2d_ctx.DrawText(
                                        &wide,
                                        &l_fmt,
                                        &rc,
                                        &fg_b,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                    y += line_height * dpr;
                                }
                            }
                        }
                    }
                    RenderedMark::Callout {
                        anchor,
                        badge_center,
                        label: Some(txt),
                        placement,
                        ..
                    } => {
                        let layout = callout_pill_layout(
                            *anchor,
                            *badge_center,
                            *placement,
                            txt.chars().count(),
                            frame.scale,
                            dpr,
                            self.width as f32,
                            self.height as f32,
                        );
                        if let (Some(fmt), Some(brush)) = (
                            self.make_format("Segoe UI", 13.0 * frame.scale * dpr, false, true),
                            self.make_brush(Rgba::WHITE.with_alpha(0.96)),
                        ) {
                            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                            let wide: Vec<u16> = txt.encode_utf16().collect();
                            let rc = D2D_RECT_F {
                                left: layout.text_x,
                                top: layout.pill.y,
                                right: layout.text_right.max(layout.text_x + 40.0),
                                bottom: layout.pill.y + layout.pill.height,
                            };
                            self.d2d_ctx.DrawText(
                                &wide,
                                &fmt,
                                &rc,
                                &brush,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                DWRITE_MEASURING_MODE_NATURAL,
                            );
                        }
                    }
                    RenderedMark::Platter {
                        bounds,
                        heading,
                        body,
                        font_size,
                        emphasized,
                        foreground,
                        padding_x,
                        padding_y,
                        ..
                    } => {
                        let fg = Rgba::from_hex(foreground, 0.99);
                        let is_light_fg = fg.r + fg.g + fg.b >= 1.5;
                        let accent = if is_light_fg {
                            Rgba::from_rgba8(124, 232, 255, 255)
                        } else {
                            Rgba::from_rgba8(14, 116, 144, 255)
                        };
                        let platter_fam =
                            if heading.as_deref().is_some_and(contains_cjk) || contains_cjk(body) {
                                "Microsoft YaHei UI"
                            } else {
                                "Segoe UI"
                            };
                        if let (Some(fg_b), Some(ac_b)) =
                            (self.make_brush(fg), self.make_brush(accent))
                        {
                            let x = (bounds.x + padding_x) * dpr;
                            let mut y = (bounds.y + padding_y) * dpr;
                            let right = (bounds.x + bounds.width - padding_x) * dpr;
                            let bottom = (bounds.y + bounds.height - padding_y) * dpr;
                            if let Some(h) = heading {
                                if let Some(h_fmt) = self.make_format(
                                    platter_fam,
                                    (font_size + 2.0) * dpr,
                                    false,
                                    true,
                                ) {
                                    let wide: Vec<u16> = h.encode_utf16().collect();
                                    let rc = D2D_RECT_F {
                                        left: x,
                                        top: y,
                                        right,
                                        bottom: (y + (font_size + 10.0) * dpr).min(bottom),
                                    };
                                    self.d2d_ctx.DrawText(
                                        &wide,
                                        &h_fmt,
                                        &rc,
                                        &ac_b,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        DWRITE_MEASURING_MODE_NATURAL,
                                    );
                                    y += (font_size + 8.0) * dpr;
                                }
                            }
                            if let Some(b_fmt) =
                                self.make_format(platter_fam, font_size * dpr, false, *emphasized)
                            {
                                let wide: Vec<u16> = body.encode_utf16().collect();
                                let rc = D2D_RECT_F {
                                    left: x,
                                    top: y,
                                    right,
                                    bottom,
                                };
                                self.d2d_ctx.DrawText(
                                    &wide,
                                    &b_fmt,
                                    &rc,
                                    &fg_b,
                                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                                    DWRITE_MEASURING_MODE_NATURAL,
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        unsafe fn draw_gpu_close_chip(&self, cx: f32, cy: f32, r: f32, dpr: f32) {
            if let Some(bg) = self.make_brush(Rgba::WHITE.with_alpha(0.16)) {
                self.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: v2(cx, cy),
                        radiusX: r,
                        radiusY: r,
                    },
                    &bg,
                );
            }
            if let Some(fg) = self.make_brush(Rgba::WHITE.with_alpha(0.90)) {
                let k = r * 0.42;
                let round = self.make_round_style();
                self.d2d_ctx.DrawLine(
                    v2(cx - k, cy - k),
                    v2(cx + k, cy + k),
                    &fg,
                    (1.5 * dpr).max(1.2),
                    round.as_ref(),
                );
                self.d2d_ctx.DrawLine(
                    v2(cx + k, cy - k),
                    v2(cx - k, cy + k),
                    &fg,
                    (1.5 * dpr).max(1.2),
                    round.as_ref(),
                );
            }
        }

        unsafe fn draw_gpu_eraser_head(&self, tip: ActiveEraserTip, dpr: f32) {
            let r = tip.radius.max(7.0 * dpr);
            let dash = self.make_dash_style(&[4.0, 3.0], 0.0);
            if let Some(rb) = self.make_brush(Rgba::from_rgba8(236, 72, 153, 195)) {
                self.d2d_ctx.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: v2(tip.x, tip.y),
                        radiusX: r,
                        radiusY: r,
                    },
                    &rb,
                    (1.5 * dpr).max(1.1),
                    dash.as_ref(),
                );
            }
            let ang = -0.58_f32;
            let (sa, ca) = ang.sin_cos();
            let xf = |lx: f32, ly: f32| v2(tip.x + lx * ca - ly * sa, tip.y + lx * sa + ly * ca);
            let bw = (r * 1.15).clamp(12.0 * dpr, 24.0 * dpr);
            let bh = bw * 1.85;
            let draw_poly = |pts: [Vector2; 4], fill: Rgba, stroke: Option<Rgba>| {
                if let Ok(pg) = self.d2d_factory.CreatePathGeometry() {
                    if let Ok(sink) = pg.Open() {
                        sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
                        sink.AddLine(pts[1]);
                        sink.AddLine(pts[2]);
                        sink.AddLine(pts[3]);
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if sink.Close().is_ok() {
                            if let Some(fb) = self.make_brush(fill) {
                                self.d2d_ctx.FillGeometry(&pg, &fb, None);
                            }
                            if let Some(sc) = stroke {
                                if let Some(sb) = self.make_brush(sc) {
                                    self.d2d_ctx
                                        .DrawGeometry(&pg, &sb, (1.4 * dpr).max(1.0), None);
                                }
                            }
                        }
                    }
                }
            };
            let full = [
                xf(-bw * 0.5, 0.0),
                xf(bw * 0.5, 0.0),
                xf(bw * 0.5, -bh),
                xf(-bw * 0.5, -bh),
            ];
            let shadow = [
                v2(full[0].X + 2.5 * dpr, full[0].Y + 3.5 * dpr),
                v2(full[1].X + 2.5 * dpr, full[1].Y + 3.5 * dpr),
                v2(full[2].X + 2.5 * dpr, full[2].Y + 3.5 * dpr),
                v2(full[3].X + 2.5 * dpr, full[3].Y + 3.5 * dpr),
            ];
            draw_poly(shadow, Rgba::from_rgba8(0, 0, 0, 72), None);
            draw_poly(
                [
                    xf(-bw * 0.5, 0.0),
                    xf(bw * 0.5, 0.0),
                    xf(bw * 0.5, -bh * 0.45),
                    xf(-bw * 0.5, -bh * 0.45),
                ],
                Rgba::from_rgba8(244, 114, 182, 248),
                None,
            );
            draw_poly(
                [
                    xf(-bw * 0.5, -bh * 0.45),
                    xf(bw * 0.5, -bh * 0.45),
                    xf(bw * 0.5, -bh),
                    xf(-bw * 0.5, -bh),
                ],
                Rgba::from_rgba8(248, 250, 252, 250),
                None,
            );
            draw_poly(
                full,
                Rgba::from_rgba8(0, 0, 0, 0),
                Some(Rgba::from_rgba8(30, 41, 59, 215)),
            );
        }

        unsafe fn draw_hud_pill(&self, text: &str, dpr: f32) {
            let pill_h = 32.0 * dpr;
            let pill_w = ((text.chars().count() as f32 * 7.8 + 32.0) * dpr)
                .clamp(180.0 * dpr, (self.width as f32 - 32.0 * dpr).max(180.0));
            let x = 18.0 * dpr;
            let y = 14.0 * dpr;
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + pill_w,
                    bottom: y + pill_h,
                },
                radiusX: pill_h * 0.5,
                radiusY: pill_h * 0.5,
            };
            if let (Some(bg), Some(border), Some(fg), Some(fmt)) = (
                self.make_brush(Rgba::from_rgba8(14, 18, 28, 224)),
                self.make_brush(Rgba::from_rgba8(96, 205, 255, 195)),
                self.make_brush(Rgba::WHITE),
                self.make_format("Segoe UI", 13.0 * dpr, false, true),
            ) {
                self.d2d_ctx.FillRoundedRectangle(&rr, &bg);
                self.d2d_ctx
                    .DrawRoundedRectangle(&rr, &border, 1.2 * dpr, None);
                let wide: Vec<u16> = text.encode_utf16().collect();
                let rc = D2D_RECT_F {
                    left: x + 15.0 * dpr,
                    top: y + 6.5 * dpr,
                    right: x + pill_w - 12.0 * dpr,
                    bottom: y + pill_h - 4.0 * dpr,
                };
                self.d2d_ctx.DrawText(
                    &wide,
                    &fmt,
                    &rc,
                    &fg,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }
    }

    impl Drop for DCompOverlay {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }

    unsafe fn create_bitmaps(
        swap_chain: &IDXGISwapChain1,
        d2d_ctx: &ID2D1DeviceContext,
        width: u32,
        height: u32,
    ) -> Result<(ID2D1Bitmap1, ID2D1Bitmap1, ID2D1Bitmap1), String> {
        let surface: IDXGISurface = swap_chain
            .GetBuffer(0)
            .map_err(|e| format!("SwapChain::GetBuffer(0): {e}"))?;
        let target_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let target = d2d_ctx
            .CreateBitmapFromDxgiSurface(&surface, Some(&target_props))
            .map_err(|e| format!("CreateBitmapFromDxgiSurface: {e}"))?;

        let ink_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        let pre_ink = d2d_ctx
            .CreateBitmap(D2D_SIZE_U { width, height }, None, 0, &ink_props)
            .map_err(|e| format!("CreateBitmap pre_ink: {e}"))?;
        let board_ink = d2d_ctx
            .CreateBitmap(D2D_SIZE_U { width, height }, None, 0, &ink_props)
            .map_err(|e| format!("CreateBitmap board_ink: {e}"))?;
        Ok((target, pre_ink, board_ink))
    }

    pub fn composite_premul_bgra_over(dst: &mut [u8], overlay: &[u8]) {
        let n = dst.len().min(overlay.len()) / 4;
        for i in 0..n {
            let o = i * 4;
            let sa = overlay[o + 3] as u32;
            if sa == 0 {
                continue;
            }
            if sa == 255 {
                dst[o..o + 4].copy_from_slice(&overlay[o..o + 4]);
                continue;
            }
            let inv = 255 - sa;
            dst[o] = (overlay[o] as u32 + ((dst[o] as u32 * inv + 127) / 255)).min(255) as u8;
            dst[o + 1] =
                (overlay[o + 1] as u32 + ((dst[o + 1] as u32 * inv + 127) / 255)).min(255) as u8;
            dst[o + 2] =
                (overlay[o + 2] as u32 + ((dst[o + 2] as u32 * inv + 127) / 255)).min(255) as u8;
            dst[o + 3] = 255;
        }
    }

    pub fn spawn_named_pipe_listener(pipe_name: String, tx: std::sync::mpsc::Sender<String>) {
        use std::io::{BufRead, BufReader};
        std::thread::spawn(move || {
            let listener = loop {
                match ipckit::LocalSocketListener::bind(&pipe_name) {
                    Ok(l) => break l,
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
                }
            };
            for conn in listener.incoming() {
                let Ok(stream) = conn else {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    continue;
                };
                let client_tx = tx.clone();
                std::thread::spawn(move || {
                    let reader = BufReader::new(stream);
                    for line in reader.lines() {
                        let Ok(raw) = line else {
                            break;
                        };
                        let trimmed = raw.trim();
                        if !trimmed.is_empty() && client_tx.send(trimmed.to_string()).is_err() {
                            return;
                        }
                    }
                });
            }
        });
    }
}

#[cfg(windows)]
pub use win::*;
