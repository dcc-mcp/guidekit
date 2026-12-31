//! In-process native Direct3D11 + Direct2D1 + DirectComposition 60 FPS GPU overlay library.
//!
//! Allows Rust hosts (`dcc-skydive`, DCC plugins) and C ABI consumers
//! (`guidekit_ffi.dll` → C++, C#, Python, Node.js) to drive the native GPU
//! overlay directly in-process over a lock-free channel with zero child
//! `guidekit-overlay.exe` process spawn and zero Named Pipe serialization.

#[cfg(windows)]
#[allow(dead_code)]
mod gpu;

use guidekit::agent::CaptureHint;
use guidekit::presentation::RenderFrame;
use guidekit_client::{WindowFollowOptions, WireMessage};
use serde::{Deserialize, Serialize};
use std::sync::mpsc;

/// Launch options for an in-process 60fps GPU overlay host.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EmbeddedOverlayConfig {
    pub bind_pid: Option<u32>,
    pub bind_hwnd: Option<isize>,
    pub monitor_index: Option<usize>,
    pub hide_when_unfocused: bool,
    pub disable_occlusion_hide: bool,
    pub force_topmost: bool,
    pub capture_hint: CaptureHint,
}

impl Default for EmbeddedOverlayConfig {
    fn default() -> Self {
        Self {
            bind_pid: None,
            bind_hwnd: None,
            monitor_index: None,
            hide_when_unfocused: false,
            disable_occlusion_hide: false,
            force_topmost: false,
            capture_hint: CaptureHint::Exclude,
        }
    }
}

/// Startup metadata returned once the dedicated DirectComposition thread is ready.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmbeddedOverlayInfo {
    pub overlay_hwnd: isize,
    pub gpu_adapter: String,
    pub width: u32,
    pub height: u32,
}

enum OverlayCommand {
    Wire(Box<WireMessage>),
    Quit,
}

/// Live handle to an in-process 60fps D3D11/D2D1/DirectComposition overlay thread.
///
/// Dropping this handle cleanly signals the render thread to exit and joins it.
pub struct EmbeddedOverlay {
    tx: mpsc::Sender<OverlayCommand>,
    info: EmbeddedOverlayInfo,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl EmbeddedOverlay {
    /// Start the dedicated 60fps GPU overlay thread and wait until its HWND
    /// and DirectComposition swapchain are live.
    pub fn start(config: EmbeddedOverlayConfig) -> Result<Self, String> {
        #[cfg(windows)]
        {
            start_windows(config)
        }
        #[cfg(not(windows))]
        {
            let _ = config;
            Err("guidekit-overlay DirectComposition GPU host requires Windows".into())
        }
    }

    #[must_use]
    pub fn info(&self) -> &EmbeddedOverlayInfo {
        &self.info
    }

    #[must_use]
    pub fn overlay_hwnd(&self) -> isize {
        self.info.overlay_hwnd
    }

    /// Submit a typed `WireMessage` directly in-process (zero JSON/IPC serialization).
    pub fn send(&self, msg: WireMessage) -> Result<(), String> {
        self.tx
            .send(OverlayCommand::Wire(Box::new(msg)))
            .map_err(|_| "embedded guidekit overlay thread exited".to_owned())
    }

    /// Submit a serialized `WireMessage` JSON string (used by `guidekit_ffi.dll`).
    pub fn send_json(&self, json: &str) -> Result<(), String> {
        let trimmed = json.trim();
        if trimmed == "quit" || trimmed == r#"{"op":"quit"}"# {
            return self
                .tx
                .send(OverlayCommand::Quit)
                .map_err(|_| "embedded guidekit overlay thread exited".to_owned());
        }
        let msg: WireMessage =
            serde_json::from_str(trimmed).map_err(|e| format!("invalid WireMessage JSON: {e}"))?;
        self.send(msg)
    }

    /// Submit a compiled `RenderFrame` directly to the GPU ink & D2D1 renderer.
    pub fn submit_frame(
        &self,
        frame: RenderFrame,
        capture: Option<CaptureHint>,
        hud: Option<String>,
    ) -> Result<(), String> {
        self.send(WireMessage::Frame {
            frame,
            capture,
            hud,
        })
    }

    /// Bind (or rebind) the overlay to follow a specific `(pid, hwnd)` target window.
    pub fn bind_target(
        &self,
        pid: Option<u32>,
        hwnd: Option<isize>,
        options: WindowFollowOptions,
    ) -> Result<(), String> {
        self.send(WireMessage::BindTarget { pid, hwnd, options })
    }

    /// Update screen-capture visibility (`Exclude` for production privacy,
    /// `Include` for GPU-composited demo recording).
    pub fn set_capture_hint(&self, capture: CaptureHint) -> Result<(), String> {
        self.send(WireMessage::SetCapture { capture })
    }

    /// Clear all active marks immediately.
    pub fn clear(&self) -> Result<(), String> {
        self.send(WireMessage::Clear {
            generation: 0,
            reason: guidekit::presentation::CancelReason::Stop,
        })
    }

    /// Signal the overlay thread to close and join it.
    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        let _ = self.tx.send(OverlayCommand::Quit);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for EmbeddedOverlay {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[cfg(windows)]
struct TargetTracker {
    pid: Option<u32>,
    hwnd: Option<isize>,
    options: WindowFollowOptions,
    hidden_by_target: bool,
    last_x: i32,
    last_y: i32,
    last_w: u32,
    last_h: u32,
}

#[cfg(windows)]
enum TrackStep {
    Active { resized: bool },
    Hidden,
    Exited,
}

#[cfg(windows)]
impl TargetTracker {
    fn new(
        pid: Option<u32>,
        hwnd: Option<isize>,
        options: WindowFollowOptions,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
    ) -> Self {
        Self {
            pid,
            hwnd,
            options,
            hidden_by_target: false,
            last_x: x,
            last_y: y,
            last_w: w,
            last_h: h,
        }
    }

    fn is_bound(&self) -> bool {
        self.pid.is_some() || self.hwnd.is_some()
    }

    fn bind(&mut self, pid: Option<u32>, hwnd: Option<isize>, options: WindowFollowOptions) {
        self.pid = pid.or_else(|| hwnd.map(gpu::window_pid).filter(|&p| p != 0));
        self.hwnd = hwnd;
        self.options = options;
    }

    fn unbind(&mut self) {
        self.pid = None;
        self.hwnd = None;
        self.hidden_by_target = false;
    }

    fn step(
        &mut self,
        overlay: &mut gpu::DCompOverlay,
        width: &mut u32,
        height: &mut u32,
    ) -> Result<TrackStep, String> {
        if !self.is_bound() {
            return Ok(TrackStep::Active { resized: false });
        }
        match gpu::poll_target(self.pid, self.hwnd, self.options, overlay.overlay_hwnd()) {
            gpu::TargetStatus::Visible {
                hwnd,
                x,
                y,
                width: cw,
                height: ch,
                occluders,
            } => {
                self.hwnd = Some(hwnd);
                let target_x = if self.options.follow_move {
                    x
                } else {
                    self.last_x
                };
                let target_y = if self.options.follow_move {
                    y
                } else {
                    self.last_y
                };
                let target_w = if self.options.follow_resize {
                    (cw & !1).max(16)
                } else {
                    self.last_w
                };
                let target_h = if self.options.follow_resize {
                    (ch & !1).max(16)
                } else {
                    self.last_h
                };

                if self.hidden_by_target {
                    self.hidden_by_target = false;
                }
                let (_moved, resized) = overlay.sync_target_window(
                    Some(hwnd),
                    target_x,
                    target_y,
                    target_w,
                    target_h,
                    self.options.follow_z_order,
                )?;
                let _ = overlay.apply_occlusion_clip(&occluders, target_x, target_y);
                self.last_x = target_x;
                self.last_y = target_y;
                self.last_w = target_w;
                self.last_h = target_h;
                *width = target_w;
                *height = target_h;
                Ok(TrackStep::Active { resized })
            }
            gpu::TargetStatus::Hidden { reason } => {
                if should_hide_for_reason(self.options, reason) {
                    if !self.hidden_by_target {
                        self.hidden_by_target = true;
                        overlay.set_visible(false);
                    }
                    Ok(TrackStep::Hidden)
                } else {
                    Ok(TrackStep::Active { resized: false })
                }
            }
            gpu::TargetStatus::Exited => {
                if self.options.auto_clear_on_exit {
                    overlay.set_visible(false);
                }
                Ok(TrackStep::Exited)
            }
        }
    }
}

#[cfg(windows)]
fn start_windows(config: EmbeddedOverlayConfig) -> Result<EmbeddedOverlay, String> {
    use guidekit::raster::{IncrementalSceneInk, PixelFormat};
    use std::time::{Duration, Instant};

    let (cmd_tx, cmd_rx) = mpsc::channel::<OverlayCommand>();
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<EmbeddedOverlayInfo, String>>(1);

    let thread = std::thread::Builder::new()
        .name("guidekit-gpu-overlay".into())
        .spawn(move || {
            gpu::init_thread_dpi_and_com();
            let monitors = gpu::enumerate_monitors();

            let follow_opts = WindowFollowOptions {
                follow_move: true,
                follow_resize: true,
                follow_visibility: true,
                follow_z_order: !config.force_topmost,
                hide_when_unfocused: config.hide_when_unfocused,
                hide_when_occluded: !config.disable_occlusion_hide,
                auto_clear_on_exit: true,
            };

            let init_pid = config
                .bind_pid
                .or_else(|| config.bind_hwnd.map(gpu::window_pid).filter(|&p| p != 0));
            let mut init_hwnd = config.bind_hwnd;
            let mut init_visible = true;
            let (init_x, init_y, mut width, mut height) =
                if init_pid.is_some() || init_hwnd.is_some() {
                    let deadline = Instant::now() + Duration::from_millis(1200);
                    loop {
                        match gpu::poll_target(init_pid, init_hwnd, follow_opts, 0) {
                            gpu::TargetStatus::Visible {
                                hwnd,
                                x,
                                y,
                                width: w,
                                height: h,
                                ..
                            } => {
                                init_hwnd = Some(hwnd);
                                break (x, y, w, h);
                            }
                            gpu::TargetStatus::Hidden { reason } => {
                                if reason == "minimized"
                                    || reason == "cloaked"
                                    || reason == "unfocused"
                                    || reason == "occluded"
                                    || Instant::now() >= deadline
                                {
                                    init_visible = false;
                                    break (100, 100, 1280, 720);
                                }
                                std::thread::sleep(Duration::from_millis(30));
                            }
                            gpu::TargetStatus::Exited => {
                                let _ = ready_tx.send(Err(format!(
                                    "bound target (pid={init_pid:?}, hwnd={init_hwnd:?}) is not running"
                                )));
                                return;
                            }
                        }
                    }
                } else if let Some(idx) = config.monitor_index {
                    if let Some(m) = monitors.get(idx).or_else(|| monitors.first()) {
                        (m.x, m.y, m.width, m.height)
                    } else {
                        (100, 100, 1280, 720)
                    }
                } else if let Some(m) = monitors.first() {
                    (m.x, m.y, m.width, m.height)
                } else {
                    (100, 100, 1280, 720)
                };

            width = (width & !1).max(16);
            height = (height & !1).max(16);

            let initial_topmost =
                config.force_topmost || (init_pid.is_none() && init_hwnd.is_none());
            let mut overlay = match gpu::DCompOverlay::create(
                init_x,
                init_y,
                width,
                height,
                init_visible,
                initial_topmost,
            ) {
                Ok(ov) => ov,
                Err(err) => {
                    let _ = ready_tx.send(Err(err));
                    return;
                }
            };
            overlay.set_capture_hint(config.capture_hint);

            let mut tracker = TargetTracker::new(
                init_pid,
                init_hwnd,
                follow_opts,
                init_x,
                init_y,
                width,
                height,
            );
            if !init_visible {
                tracker.hidden_by_target = true;
            } else if let Some(hwnd) = init_hwnd {
                let _ = overlay.sync_target_window(
                    Some(hwnd),
                    init_x,
                    init_y,
                    width,
                    height,
                    follow_opts.follow_z_order,
                );
            }

            let info = EmbeddedOverlayInfo {
                overlay_hwnd: overlay.overlay_hwnd(),
                gpu_adapter: overlay.adapter_name.clone(),
                width,
                height,
            };
            let _ = ready_tx.send(Ok(info));

            let mut inc = IncrementalSceneInk::new(width, height, PixelFormat::Bgra8Premul);
            let mut close_chips = gpu::CloseChipHost::new();
            let mut surface_boards: std::collections::HashMap<
                String,
                (RenderFrame, Option<String>),
            > = std::collections::HashMap::new();
            let mut active_surface_id = String::from("display.primary");
            let mut active_frame: Option<RenderFrame> = None;
            let mut active_hud: Option<String> = None;
            let mut active_dpr = 1.0_f32;
            let mut frame_started = Instant::now();
            let mut yield_until: Option<Instant> = None;
            let mut yield_lease_id: Option<String> = None;
            let mut consecutive_frame_errors: u32 = 0;
            const MAX_CONSECUTIVE_FRAME_ERRORS: u32 = 5;

            loop {
                overlay.pump_messages();
                let mut should_quit = false;
                loop {
                    match cmd_rx.try_recv() {
                        Ok(OverlayCommand::Quit) | Err(mpsc::TryRecvError::Disconnected) => {
                            should_quit = true;
                            break;
                        }
                        Err(mpsc::TryRecvError::Empty) => break,
                        Ok(OverlayCommand::Wire(msg)) => match *msg {
                            WireMessage::Frame {
                                frame,
                                capture,
                                hud,
                            } => {
                                if let Some(c) = capture {
                                    overlay.set_capture_hint(c);
                                }
                                active_surface_id = frame.surface_id.clone();
                                surface_boards.insert(
                                    active_surface_id.clone(),
                                    (frame.clone(), hud.clone()),
                                );
                                active_dpr = (width as f32 / frame.clip.width.max(1.0))
                                    .min(height as f32 / frame.clip.height.max(1.0));
                                inc.load_frame(&frame, active_dpr);
                                let _ = overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board);
                                active_frame = Some(frame);
                                active_hud = hud;
                                frame_started = Instant::now();
                            }
                            WireMessage::Clear { .. } => {
                                surface_boards.remove(&active_surface_id);
                                active_frame = None;
                                active_hud = None;
                                close_chips.clear();
                                inc.clear();
                                let _ = overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board);
                            }
                            WireMessage::BindTarget { pid, hwnd, options } => {
                                tracker.bind(pid, hwnd, options);
                            }
                            WireMessage::UnbindTarget => {
                                tracker.unbind();
                                let _ = overlay.apply_occlusion_clip(&[], 0, 0);
                                if yield_until.is_none() {
                                    overlay.set_visible(true);
                                }
                            }
                            WireMessage::BindMonitor {
                                monitor_index,
                                surface_id,
                            } => {
                                if let Some(m) = monitors.get(monitor_index) {
                                    tracker.unbind();
                                    let _ = overlay.apply_occlusion_clip(&[], 0, 0);
                                    let w = (m.width & !1).max(16);
                                    let h = (m.height & !1).max(16);
                                    if let Ok((_, resized)) =
                                        overlay.sync_target_window(None, m.x, m.y, w, h, false)
                                    {
                                        width = w;
                                        height = h;
                                        if resized {
                                            inc.resize(width, height);
                                        }
                                    }
                                    let target_sid =
                                        surface_id.unwrap_or_else(|| m.surface_id.clone());
                                    active_surface_id = target_sid.clone();
                                    if let Some((saved_f, saved_hud)) =
                                        surface_boards.get(&target_sid).cloned()
                                    {
                                        active_dpr = (width as f32 / saved_f.clip.width.max(1.0))
                                            .min(height as f32 / saved_f.clip.height.max(1.0));
                                        inc.load_frame(&saved_f, active_dpr);
                                        let _ = overlay
                                            .clear_ink_bitmaps(&inc.pre_board, &inc.on_board);
                                        active_frame = Some(saved_f);
                                        active_hud = saved_hud;
                                    } else {
                                        active_frame = None;
                                        active_hud = None;
                                        inc.clear();
                                        let _ = overlay
                                            .clear_ink_bitmaps(&inc.pre_board, &inc.on_board);
                                    }
                                }
                            }
                            WireMessage::DismissMark { id } => {
                                if let Some(ref mut f) = active_frame {
                                    let before = f.items.len();
                                    f.items.retain(|m| m.id() != id);
                                    if f.items.len() < before {
                                        surface_boards.insert(
                                            active_surface_id.clone(),
                                            (f.clone(), active_hud.clone()),
                                        );
                                        inc.load_frame(f, active_dpr);
                                        let _ = overlay
                                            .clear_ink_bitmaps(&inc.pre_board, &inc.on_board);
                                    }
                                }
                            }
                            WireMessage::YieldOverlay {
                                lease_id, ttl_ms, ..
                            } => {
                                yield_until =
                                    Some(Instant::now() + Duration::from_millis(u64::from(ttl_ms)));
                                yield_lease_id = Some(lease_id);
                                close_chips.hide_all();
                                overlay.set_gpu_opacity(0.0);
                                overlay.set_visible(false);
                            }
                            WireMessage::RestoreOverlay { lease_id } => {
                                if yield_lease_id.as_deref() == Some(lease_id.as_str()) {
                                    yield_until = None;
                                    yield_lease_id = None;
                                    if !tracker.hidden_by_target {
                                        overlay.set_visible(true);
                                    }
                                    overlay.set_gpu_opacity(1.0);
                                }
                            }
                            WireMessage::SetCapture { capture } => {
                                overlay.set_capture_hint(capture);
                            }
                        },
                    }
                }
                if should_quit {
                    break;
                }
                if let Some(deadline) = yield_until {
                    if Instant::now() >= deadline {
                        yield_until = None;
                        yield_lease_id = None;
                        if !tracker.hidden_by_target {
                            overlay.set_visible(true);
                        }
                        overlay.set_gpu_opacity(1.0);
                    } else {
                        std::thread::sleep(Duration::from_millis(8));
                        continue;
                    }
                }

                let clicked_ids = close_chips.poll_dismissed();
                if !clicked_ids.is_empty() {
                    if let Some(ref mut f) = active_frame {
                        let before = f.items.len();
                        f.items
                            .retain(|m| !clicked_ids.iter().any(|id| id == m.id()));
                        if f.items.len() < before {
                            surface_boards
                                .insert(active_surface_id.clone(), (f.clone(), active_hud.clone()));
                            inc.load_frame(f, active_dpr);
                            let _ = overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board);
                        }
                    }
                }

                match tracker.step(&mut overlay, &mut width, &mut height) {
                    Ok(TrackStep::Exited) => {
                        close_chips.hide_all();
                        let _ = overlay.apply_occlusion_clip(&[], 0, 0);
                        if tracker.options.auto_clear_on_exit {
                            surface_boards.remove(&active_surface_id);
                            active_frame = None;
                            active_hud = None;
                            inc.clear();
                        }
                        tracker.unbind();
                        std::thread::sleep(Duration::from_millis(16));
                        continue;
                    }
                    Ok(TrackStep::Hidden) => {
                        close_chips.hide_all();
                        std::thread::sleep(Duration::from_millis(16));
                        continue;
                    }
                    Ok(TrackStep::Active { resized }) => {
                        if resized {
                            inc.resize(width, height);
                            if let Some(ref f) = active_frame {
                                active_dpr = (width as f32 / f.clip.width.max(1.0))
                                    .min(height as f32 / f.clip.height.max(1.0));
                                inc.load_frame(f, active_dpr);
                                let _ = overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board);
                            }
                        }
                    }
                    Err(_) => {
                        consecutive_frame_errors += 1;
                        if consecutive_frame_errors >= MAX_CONSECUTIVE_FRAME_ERRORS {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(16));
                        continue;
                    }
                }

                let (ox, oy) = overlay.position();
                close_chips.sync_from_frame(
                    active_frame.as_ref(),
                    ox,
                    oy,
                    active_dpr,
                    overlay.is_visible(),
                    overlay.hwnd(),
                );

                let elapsed_s = frame_started.elapsed().as_secs_f64();
                let (pd, bd) = if active_frame.is_some() {
                    inc.advance(elapsed_s)
                } else {
                    (Default::default(), Default::default())
                };
                match overlay.present_gpu_frame(
                    &inc.pre_board,
                    pd,
                    &inc.on_board,
                    bd,
                    active_frame.as_ref(),
                    elapsed_s,
                    active_dpr,
                    active_hud.as_deref(),
                    inc.active_eraser_tip(elapsed_s),
                    true,
                    None,
                ) {
                    Ok(()) => consecutive_frame_errors = 0,
                    Err(_) => {
                        consecutive_frame_errors += 1;
                        if consecutive_frame_errors >= MAX_CONSECUTIVE_FRAME_ERRORS {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(16));
                    }
                }
            }

            close_chips.clear();
        })
        .map_err(|e| format!("spawn guidekit-gpu-overlay thread: {e}"))?;

    let info = ready_rx
        .recv()
        .map_err(|_| "guidekit-gpu-overlay thread terminated before initialization".to_owned())??;

    Ok(EmbeddedOverlay {
        tx: cmd_tx,
        info,
        thread: Some(thread),
    })
}

#[cfg(any(windows, test))]
fn should_hide_for_reason(options: WindowFollowOptions, reason: &str) -> bool {
    match reason {
        "occluded" => options.hide_when_occluded,
        "unfocused" => options.hide_when_unfocused,
        "unbound" | "no_visible_window" => false,
        _ => options.follow_visibility,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_off() -> WindowFollowOptions {
        WindowFollowOptions {
            follow_move: false,
            follow_resize: false,
            follow_visibility: false,
            follow_z_order: false,
            hide_when_unfocused: false,
            hide_when_occluded: false,
            auto_clear_on_exit: false,
        }
    }

    #[test]
    fn hidden_reason_respects_matching_policy_only() {
        let occlusion_only = WindowFollowOptions {
            hide_when_occluded: true,
            ..all_off()
        };
        assert!(should_hide_for_reason(occlusion_only, "occluded"));
        assert!(!should_hide_for_reason(occlusion_only, "no_visible_window"));
        assert!(!should_hide_for_reason(occlusion_only, "minimized"));
        assert!(!should_hide_for_reason(occlusion_only, "cloaked"));
        assert!(!should_hide_for_reason(occlusion_only, "unfocused"));
        assert!(!should_hide_for_reason(occlusion_only, "unbound"));

        let focus_only = WindowFollowOptions {
            hide_when_unfocused: true,
            ..all_off()
        };
        assert!(should_hide_for_reason(focus_only, "unfocused"));
        assert!(!should_hide_for_reason(focus_only, "occluded"));
        assert!(!should_hide_for_reason(focus_only, "minimized"));
        assert!(!should_hide_for_reason(focus_only, "no_visible_window"));

        let visibility_only = WindowFollowOptions {
            follow_visibility: true,
            ..all_off()
        };
        assert!(should_hide_for_reason(visibility_only, "minimized"));
        assert!(should_hide_for_reason(visibility_only, "cloaked"));
        assert!(should_hide_for_reason(visibility_only, "invisible"));
        assert!(should_hide_for_reason(visibility_only, "zero_size"));
        assert!(!should_hide_for_reason(visibility_only, "occluded"));
        assert!(!should_hide_for_reason(visibility_only, "unfocused"));
        assert!(!should_hide_for_reason(
            visibility_only,
            "no_visible_window"
        ));
    }
}
