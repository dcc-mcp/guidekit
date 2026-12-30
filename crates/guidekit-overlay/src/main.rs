//! Native Direct3D11 + Direct2D1 + DirectComposition 60 FPS GPU overlay host CLI.
//!
//! Uses `IncrementalSceneInk` (< 1% dirty-rect GPU upload) + 100% hardware Direct2D1
//! vector/UI rendering + decoupled background ffmpeg encoding so BOTH live desktop
//! presentation AND recorded mirror videos stay silky-smooth at 60 FPS.
//!
//! Supports product-onboarding window tracking (`--bind-pid` / `--bind-window` /
//! IPC `bind_target`): follows move & resize at 60 fps, auto-hides when minimized /
//! hidden / cloaked on another virtual desktop / unfocused, anchors naturally in
//! Z-order right above the target window, and auto-clears when the process exits.

mod gpu;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
struct ScriptedScene {
    duration_ms: u64,
    #[serde(default)]
    hud: Option<String>,
    #[serde(default)]
    request: Option<serde_json::Value>,
    #[serde(default)]
    frame: Option<guidekit::presentation::RenderFrame>,
}

#[derive(Debug, Serialize)]
struct TelemetryReport {
    gpu_adapter: String,
    width: u32,
    height: u32,
    frames: u64,
    elapsed_s: f64,
    avg_fps: f64,
    avg_frame_ms: f64,
    dirty_upload_ratio: f64,
    bound_pid: Option<u32>,
    bound_hwnd: Option<isize>,
    moves_tracked: u64,
    resizes_tracked: u64,
    auto_hides: u64,
    auto_occluded_hides: u64,
    partial_clip_updates: u64,
    auto_restores: u64,
    marks_dismissed: u64,
    monitors_detected: usize,
    active_surfaces: Vec<String>,
    target_exited: bool,
    mirror_mp4: Option<String>,
}

struct CliArgs {
    self_test: bool,
    list_monitors: bool,
    monitor_index: Option<usize>,
    bind_pid: Option<u32>,
    bind_window: Option<isize>,
    hide_when_unfocused: bool,
    disable_occlusion_hide: bool,
    force_topmost: bool,
    scene_file: Option<PathBuf>,
    scene_pipe: bool,
    pipe_name: Option<String>,
    mirror_mp4: Option<PathBuf>,
    mirror_fps: u32,
    telemetry_path: Option<PathBuf>,
    ffmpeg_bin: String,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = std::env::args().skip(1);
    let mut out = CliArgs {
        self_test: false,
        list_monitors: false,
        monitor_index: None,
        bind_pid: None,
        bind_window: None,
        hide_when_unfocused: false,
        disable_occlusion_hide: false,
        force_topmost: false,
        scene_file: None,
        scene_pipe: false,
        pipe_name: None,
        mirror_mp4: None,
        mirror_fps: 60,
        telemetry_path: None,
        ffmpeg_bin: find_ffmpeg(),
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--self-test" => out.self_test = true,
            "--list-monitors" => out.list_monitors = true,
            "--monitor" => {
                let raw = args.next().ok_or("--monitor requires 0-based index")?;
                out.monitor_index = Some(
                    raw.parse::<usize>()
                        .map_err(|_| format!("invalid monitor index: {raw}"))?,
                );
            }
            "--scene-pipe" => out.scene_pipe = true,
            "--hide-when-unfocused" => out.hide_when_unfocused = true,
            "--no-occlusion-hide" => out.disable_occlusion_hide = true,
            "--topmost" => out.force_topmost = true,
            "--bind-pid" => {
                let raw = args.next().ok_or("--bind-pid requires PID")?;
                let pid = raw
                    .parse::<u32>()
                    .map_err(|_| format!("invalid PID: {raw}"))?;
                if pid == 0 {
                    return Err("--bind-pid requires a non-zero PID".into());
                }
                out.bind_pid = Some(pid);
            }
            "--bind-window" => {
                let raw = args.next().ok_or("--bind-window requires HWND")?;
                let val =
                    if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
                        isize::from_str_radix(hex, 16)
                    } else {
                        raw.parse::<isize>()
                    }
                    .map_err(|_| format!("invalid HWND: {raw}"))?;
                out.bind_window = Some(val);
            }
            "--scene-file" => {
                let p = args.next().ok_or("--scene-file requires path")?;
                out.scene_file = Some(PathBuf::from(p));
            }
            "--pipe" => {
                let p = args.next().ok_or("--pipe requires pipe name")?;
                out.pipe_name = Some(p);
            }
            "--mirror-mp4" => {
                let p = args.next().ok_or("--mirror-mp4 requires path")?;
                out.mirror_mp4 = Some(PathBuf::from(p));
            }
            "--mirror-fps" => {
                let f = args.next().ok_or("--mirror-fps requires fps")?;
                out.mirror_fps = f
                    .parse::<u32>()
                    .map_err(|_| format!("invalid fps: {f}"))?
                    .clamp(10, 120);
            }
            "--telemetry" => {
                let p = args.next().ok_or("--telemetry requires path")?;
                out.telemetry_path = Some(PathBuf::from(p));
            }
            "--ffmpeg" => {
                out.ffmpeg_bin = args.next().ok_or("--ffmpeg requires executable path")?;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(out)
}

fn find_ffmpeg() -> String {
    if let Ok(p) = std::env::var("FFMPEG_BIN") {
        if !p.trim().is_empty() {
            return p;
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let winget = PathBuf::from(&local)
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
            .join("ffmpeg.exe");
        if winget.exists() {
            return winget.to_string_lossy().into_owned();
        }
    }
    "ffmpeg".into()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("guidekit-overlay GPU DirectComposition host requires Windows");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    if let Err(e) = run_windows() {
        eprintln!("guidekit-overlay error: {e}");
        std::process::exit(2);
    }
}

#[cfg(windows)]
struct TargetTracker {
    pid: Option<u32>,
    hwnd: Option<isize>,
    options: guidekit_client::WindowFollowOptions,
    hidden_by_target: bool,
    moves_tracked: u64,
    resizes_tracked: u64,
    auto_hides: u64,
    auto_occluded_hides: u64,
    partial_clip_updates: u64,
    auto_restores: u64,
    target_exited: bool,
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
        options: guidekit_client::WindowFollowOptions,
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
            moves_tracked: 0,
            resizes_tracked: 0,
            auto_hides: 0,
            auto_occluded_hides: 0,
            partial_clip_updates: 0,
            auto_restores: 0,
            target_exited: false,
            last_x: x,
            last_y: y,
            last_w: w,
            last_h: h,
        }
    }

    fn is_bound(&self) -> bool {
        self.pid.is_some() || self.hwnd.is_some()
    }

    fn bind(
        &mut self,
        pid: Option<u32>,
        hwnd: Option<isize>,
        options: guidekit_client::WindowFollowOptions,
    ) {
        self.pid = pid.or_else(|| hwnd.map(gpu::window_pid).filter(|&p| p != 0));
        self.hwnd = hwnd;
        self.options = options;
        self.target_exited = false;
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

                let was_hidden = self.hidden_by_target;
                if was_hidden {
                    self.hidden_by_target = false;
                    self.auto_restores += 1;
                }
                let (moved, resized) = overlay.sync_target_window(
                    Some(hwnd),
                    target_x,
                    target_y,
                    target_w,
                    target_h,
                    self.options.follow_z_order,
                )?;
                if overlay.apply_occlusion_clip(&occluders, target_x, target_y) {
                    self.partial_clip_updates += 1;
                }
                if moved {
                    self.moves_tracked += 1;
                }
                if resized {
                    self.resizes_tracked += 1;
                }
                self.last_x = target_x;
                self.last_y = target_y;
                self.last_w = target_w;
                self.last_h = target_h;
                *width = target_w;
                *height = target_h;
                Ok(TrackStep::Active { resized })
            }
            gpu::TargetStatus::Hidden { reason } => {
                if self.options.follow_visibility
                    || self.options.hide_when_unfocused
                    || self.options.hide_when_occluded
                {
                    if !self.hidden_by_target {
                        self.hidden_by_target = true;
                        self.auto_hides += 1;
                        if reason == "occluded" {
                            self.auto_occluded_hides += 1;
                        }
                        overlay.set_visible(false);
                    }
                    Ok(TrackStep::Hidden)
                } else {
                    Ok(TrackStep::Active { resized: false })
                }
            }
            gpu::TargetStatus::Exited => {
                self.target_exited = true;
                if self.options.auto_clear_on_exit {
                    overlay.set_visible(false);
                }
                Ok(TrackStep::Exited)
            }
        }
    }
}

#[cfg(windows)]
fn run_windows() -> Result<(), String> {
    use guidekit::agent::CaptureHint;
    use guidekit::presentation::RenderFrame;
    use guidekit::raster::{IncrementalSceneInk, PixelFormat};
    use guidekit_client::{WindowFollowOptions, WireMessage};
    use serde_json::json;
    use std::io::{BufRead, Write};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::{Duration, Instant};

    let cli = parse_args()?;
    gpu::init_dpi_and_com();
    let monitors = gpu::enumerate_monitors();
    if cli.list_monitors {
        println!(
            "{}",
            serde_json::to_string_pretty(&monitors).map_err(|e| e.to_string())?
        );
        return Ok(());
    }

    if cli.self_test {
        let mut overlay = gpu::DCompOverlay::create(40, 40, 1280, 720, false, false)?;
        overlay.set_capture_hint(CaptureHint::Exclude);
        let req = json!({
            "protocol": guidekit::AGENT_MARK_PROTOCOL,
            "operation": "show",
            "guide_id": "selftest",
            "step_id": "gpu60",
            "surface": {
                "id": "main",
                "clip": {"x": 0, "y": 0, "width": 1280, "height": 720},
                "scale": 1.0,
                "theme": "dark",
                "ink_style": "hand"
            },
            "marks": [
                {"kind": "status_pill", "id": "st-work", "position": {"x": 420, "y": 14}, "variant": "working", "title": "Skydive · GPU Self-Test", "dismissible": true},
                {"kind": "box3d", "id": "b3d", "bounds": {"x": 660, "y": 110, "width": 200, "height": 170}, "depth": 70, "color": "cyan", "show_axes": true, "label": "3D Volume"},
                {"kind": "whiteboard", "id": "wb", "bounds": {"x": 60, "y": 80, "width": 520, "height": 380}, "title": "60fps GPU Self-Test", "paper": "dot_grid"},
                {"kind": "brush", "id": "hi", "points": [{"x": 100, "y": 170}, {"x": 460, "y": 170}, {"x": 180, "y": 170}], "width": 24, "color": "yellow", "opacity": 0.44, "nib": "chisel_highlighter"},
                {"kind": "brush", "id": "ink", "points": [{"x": 100, "y": 280}, {"x": 260, "y": 220}, {"x": 480, "y": 340}], "width": 14, "color": "purple", "width_model": "physical_nib", "nib": "marker"},
                {"kind": "marquee", "id": "sel", "bounds": {"x": 910, "y": 100, "width": 310, "height": 260}, "dim_outside": 0.18, "label": "GPU 60FPS"},
                {"kind": "reply", "id": "rep", "position": {"x": 640, "y": 430}, "width": 440, "title": "Skydive Reply", "lines": ["Incremental dirty-rect GPU upload.", "Hardware Direct2D1 + DirectComposition."]}
            ],
            "generation": 1
        });
        let raw = guidekit::render_agent_mark_json(&req.to_string())?;
        let frame: RenderFrame = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let mut inc = IncrementalSceneInk::new(1280, 720, PixelFormat::Bgra8Premul);
        inc.load_frame(&frame, 1.0);
        overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board)?;
        let mut readback = Vec::new();
        let t0 = Instant::now();
        for k in 0..60 {
            let t = k as f64 / 60.0;
            let (pd, bd) = inc.advance(t);
            let want_rb = k == 59;
            overlay.present_gpu_frame(
                &inc.pre_board,
                pd,
                &inc.on_board,
                bd,
                Some(&frame),
                t,
                1.0,
                Some("GuideKit 60fps GPU Self-Test"),
                inc.active_eraser_tip(t),
                false,
                want_rb.then_some(&mut readback),
            )?;
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let avg_ms = elapsed_ms / 60.0;
        let non_zero = readback
            .iter()
            .skip(3)
            .step_by(4)
            .filter(|&&a| a > 16)
            .count();
        if non_zero < 10_000 {
            return Err(format!(
                "GPU self-test readback had too few lit pixels: {non_zero}"
            ));
        }
        let upload_ratio =
            overlay.dirty_pixels_uploaded as f64 / overlay.full_pixels_budget.max(1) as f64;
        println!(
            "{}",
            json!({
                "status": "ok",
                "gpu_adapter": overlay.adapter_name,
                "width": 1280,
                "height": 720,
                "frames": 60,
                "avg_frame_ms": (avg_ms * 100.0).round() / 100.0,
                "projected_fps": (1000.0 / avg_ms.max(0.1)).round(),
                "dirty_upload_ratio": (upload_ratio * 10000.0).round() / 10000.0,
                "lit_pixels": non_zero
            })
        );
        return Ok(());
    }

    let follow_opts = WindowFollowOptions {
        follow_move: true,
        follow_resize: true,
        follow_visibility: true,
        follow_z_order: !cli.force_topmost,
        hide_when_unfocused: cli.hide_when_unfocused,
        hide_when_occluded: !cli.disable_occlusion_hide,
        auto_clear_on_exit: true,
    };

    let init_pid = cli
        .bind_pid
        .or_else(|| cli.bind_window.map(gpu::window_pid).filter(|&p| p != 0));
    let mut init_hwnd = cli.bind_window;
    let mut init_visible = true;
    let (init_x, init_y, mut width, mut height) = if init_pid.is_some() || init_hwnd.is_some() {
        // Wait briefly if a freshly launched PID is still creating its main window.
        let deadline = Instant::now() + Duration::from_millis(2500);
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
                    std::thread::sleep(Duration::from_millis(50));
                }
                gpu::TargetStatus::Exited => {
                    return Err(format!(
                        "bound target (pid={init_pid:?}, hwnd={init_hwnd:?}) is not running"
                    ));
                }
            }
        }
    } else if let Some(idx) = cli.monitor_index {
        let m = monitors
            .get(idx)
            .or_else(|| monitors.first())
            .ok_or("no display monitors detected")?;
        (m.x, m.y, m.width, m.height)
    } else {
        (100, 100, 1280, 720)
    };
    width = (width & !1).max(16);
    height = (height & !1).max(16);

    let initial_topmost = cli.force_topmost || (init_pid.is_none() && init_hwnd.is_none());
    let mut overlay =
        gpu::DCompOverlay::create(init_x, init_y, width, height, init_visible, initial_topmost)?;
    overlay.set_capture_hint(CaptureHint::Include);
    let mut close_chips = gpu::CloseChipHost::new();
    let mut marks_dismissed = 0u64;
    let mut surface_boards: std::collections::HashMap<String, (RenderFrame, Option<String>)> =
        std::collections::HashMap::new();
    let mut active_surface_id = String::from("display.primary");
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

    // Decoupled background ffmpeg encoder + background PrintWindow refresh (ZERO stall on 60fps render thread!)
    let stop_bg = Arc::new(AtomicBool::new(false));
    let bg_frame = Arc::new(Mutex::new(vec![24u8; (width * height * 4) as usize]));
    let mut bg_thread: Option<std::thread::JoinHandle<()>> = None;
    let mut enc_tx: Option<mpsc::SyncSender<Vec<u8>>> = None;
    let mut enc_thread: Option<std::thread::JoinHandle<Result<(), String>>> = None;

    if let Some(ref mp4_path) = cli.mirror_mp4 {
        if let Some(parent) = mp4_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Some(hwnd) = init_hwnd {
            let mut init_bg = Vec::new();
            if gpu::capture_window_client_bgra(hwnd, width, height, &mut init_bg) {
                *bg_frame.lock().unwrap() = init_bg;
            }
            let stop_c = stop_bg.clone();
            let bg_c = bg_frame.clone();
            bg_thread = Some(std::thread::spawn(move || {
                let mut tmp = Vec::new();
                while !stop_c.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(140));
                    if stop_c.load(Ordering::Relaxed) {
                        break;
                    }
                    if gpu::capture_window_client_bgra(hwnd, width, height, &mut tmp) {
                        let mut guard = bg_c.lock().unwrap();
                        if guard.len() == tmp.len() {
                            guard.copy_from_slice(&tmp);
                        }
                    }
                }
            }));
        }

        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(16);
        let ffmpeg_bin = cli.ffmpeg_bin.clone();
        let mp4_out = mp4_path.clone();
        let fps = cli.mirror_fps;
        let bg_for_enc = bg_frame.clone();
        enc_thread = Some(std::thread::spawn(move || -> Result<(), String> {
            let mut child = Command::new(&ffmpeg_bin)
                .args([
                    "-y",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "bgra",
                    "-s",
                    &format!("{width}x{height}"),
                    "-r",
                    &fps.to_string(),
                    "-i",
                    "-",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "fast",
                    "-crf",
                    "12",
                    "-pix_fmt",
                    "yuv420p",
                    "-colorspace",
                    "bt709",
                    "-color_primaries",
                    "bt709",
                    "-color_trc",
                    "bt709",
                    "-movflags",
                    "+faststart",
                ])
                .arg(&mp4_out)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("failed to spawn ffmpeg ({ffmpeg_bin}): {e}"))?;
            let mut stdin = child.stdin.take().ok_or("missing ffmpeg stdin")?;
            let mut composed = Vec::new();
            while let Ok(overlay_bgra) = rx.recv() {
                {
                    let guard = bg_for_enc.lock().unwrap();
                    composed.clear();
                    composed.extend_from_slice(&guard);
                }
                gpu::composite_premul_bgra_over(&mut composed, &overlay_bgra);
                stdin
                    .write_all(&composed)
                    .map_err(|e| format!("write ffmpeg frame: {e}"))?;
            }
            drop(stdin);
            let status = child.wait().map_err(|e| format!("ffmpeg wait: {e}"))?;
            if !status.success() {
                return Err(format!("ffmpeg exited with {status}"));
            }
            Ok(())
        }));
        enc_tx = Some(tx);
    }

    let mut inc = IncrementalSceneInk::new(width, height, PixelFormat::Bgra8Premul);
    let mut frame_count = 0u64;
    let start_all = Instant::now();

    if let Some(ref scene_path) = cli.scene_file {
        let raw_file = std::fs::read_to_string(scene_path)
            .map_err(|e| format!("read scene file {}: {e}", scene_path.display()))?;
        let mut scenes = Vec::new();
        for (idx, line) in raw_file.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let sc: ScriptedScene = serde_json::from_str(trimmed)
                .map_err(|e| format!("scene line {}: {e}", idx + 1))?;
            scenes.push(sc);
        }
        let fps = cli.mirror_fps.max(1);

        'scenes: for sc in scenes {
            let compiled: Option<RenderFrame> = if let Some(f) = sc.frame {
                Some(f)
            } else if let Some(mut req) = sc.request {
                if let Some(clip) = req.pointer_mut("/surface/clip") {
                    if clip["width"].as_f64().unwrap_or(0.0) <= 0.0 {
                        clip["width"] = json!(width);
                        clip["height"] = json!(height);
                    }
                }
                let out = guidekit::render_agent_mark_json(&req.to_string())?;
                Some(serde_json::from_str(&out).map_err(|e| e.to_string())?)
            } else {
                None
            };
            let mut dpr = compiled
                .as_ref()
                .map(|f| {
                    (width as f32 / f.clip.width.max(1.0))
                        .min(height as f32 / f.clip.height.max(1.0))
                })
                .unwrap_or(1.0);
            if let Some(ref f) = compiled {
                inc.load_frame(f, dpr);
            } else {
                inc.clear();
            }
            overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board)?;

            let total_ticks = ((sc.duration_ms as f64 / 1000.0) * f64::from(fps))
                .round()
                .max(1.0) as u64;
            for tick in 0..total_ticks {
                overlay.pump_messages();
                match tracker.step(&mut overlay, &mut width, &mut height)? {
                    TrackStep::Exited => break 'scenes,
                    TrackStep::Hidden => {
                        std::thread::sleep(Duration::from_millis(16));
                        continue;
                    }
                    TrackStep::Active { resized } => {
                        if resized {
                            inc.resize(width, height);
                            if let Some(ref f) = compiled {
                                dpr = (width as f32 / f.clip.width.max(1.0))
                                    .min(height as f32 / f.clip.height.max(1.0));
                                inc.load_frame(f, dpr);
                                overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board)?;
                            }
                        }
                    }
                }
                let elapsed_s = tick as f64 / f64::from(fps);
                let (pre_dirty, board_dirty) = if compiled.is_some() {
                    inc.advance(elapsed_s)
                } else {
                    (Default::default(), Default::default())
                };
                let mut rb = Vec::new();
                let need_mirror = enc_tx.is_some();
                overlay.present_gpu_frame(
                    &inc.pre_board,
                    pre_dirty,
                    &inc.on_board,
                    board_dirty,
                    compiled.as_ref(),
                    elapsed_s,
                    dpr,
                    sc.hud.as_deref(),
                    inc.active_eraser_tip(elapsed_s),
                    true,
                    need_mirror.then_some(&mut rb),
                )?;
                if let Some(ref tx) = enc_tx {
                    let _ = tx.send(rb);
                }
                frame_count += 1;
            }
        }
    } else {
        // Live interactive Named Pipe / stdin daemon running at true 60fps VSync!
        let (tx, rx) = mpsc::channel::<String>();
        let persistent_pipe = cli.pipe_name.is_some();
        if let Some(pipe_name) = cli.pipe_name.clone() {
            gpu::spawn_named_pipe_listener(pipe_name, tx.clone());
        }
        if cli.scene_pipe {
            let tx_stdin = tx.clone();
            std::thread::spawn(move || {
                let stdin = std::io::stdin();
                for line in stdin.lock().lines().map_while(Result::ok) {
                    if tx_stdin.send(line).is_err() {
                        break;
                    }
                }
            });
        }

        let mut active_frame: Option<RenderFrame> = None;
        let mut active_hud: Option<String> = None;
        let mut active_dpr = 1.0_f32;
        let mut frame_started = Instant::now();
        let mut yield_until: Option<Instant> = None;

        loop {
            overlay.pump_messages();
            let mut should_quit = false;
            while let Ok(line) = rx.try_recv() {
                let trimmed = line.trim();
                if trimmed == "quit" || trimmed == r#"{"op":"quit"}"# {
                    should_quit = true;
                    break;
                }
                if let Ok(msg) = serde_json::from_str::<WireMessage>(trimmed) {
                    match msg {
                        WireMessage::Frame {
                            frame,
                            capture,
                            hud,
                        } => {
                            if let Some(c) = capture {
                                overlay.set_capture_hint(c);
                            }
                            active_surface_id = frame.surface_id.clone();
                            surface_boards
                                .insert(active_surface_id.clone(), (frame.clone(), hud.clone()));
                            active_dpr = (width as f32 / frame.clip.width.max(1.0))
                                .min(height as f32 / frame.clip.height.max(1.0));
                            inc.load_frame(&frame, active_dpr);
                            overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board)?;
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
                            overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board)?;
                        }
                        WireMessage::BindTarget { pid, hwnd, options } => {
                            tracker.bind(pid, hwnd, options);
                        }
                        WireMessage::UnbindTarget => {
                            tracker.unbind();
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
                                let w = (m.width & !1).max(16);
                                let h = (m.height & !1).max(16);
                                let (_, resized) =
                                    overlay.sync_target_window(None, m.x, m.y, w, h, false)?;
                                width = w;
                                height = h;
                                if resized {
                                    inc.resize(width, height);
                                }
                                let target_sid = surface_id.unwrap_or_else(|| m.surface_id.clone());
                                active_surface_id = target_sid.clone();
                                if let Some((saved_f, saved_hud)) =
                                    surface_boards.get(&target_sid).cloned()
                                {
                                    active_dpr = (width as f32 / saved_f.clip.width.max(1.0))
                                        .min(height as f32 / saved_f.clip.height.max(1.0));
                                    inc.load_frame(&saved_f, active_dpr);
                                    overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board)?;
                                    active_frame = Some(saved_f);
                                    active_hud = saved_hud;
                                } else {
                                    active_frame = None;
                                    active_hud = None;
                                    inc.clear();
                                    overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board)?;
                                }
                            }
                        }
                        WireMessage::DismissMark { id } => {
                            if let Some(ref mut f) = active_frame {
                                let before = f.items.len();
                                f.items.retain(|m| m.id() != id);
                                if f.items.len() < before {
                                    marks_dismissed += 1;
                                    surface_boards.insert(
                                        active_surface_id.clone(),
                                        (f.clone(), active_hud.clone()),
                                    );
                                    inc.load_frame(f, active_dpr);
                                    overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board)?;
                                }
                            }
                        }
                        WireMessage::YieldOverlay { ttl_ms, .. } => {
                            yield_until =
                                Some(Instant::now() + Duration::from_millis(u64::from(ttl_ms)));
                            close_chips.hide_all();
                            overlay.set_gpu_opacity(0.0);
                            overlay.set_visible(false);
                        }
                        WireMessage::RestoreOverlay { .. } => {
                            yield_until = None;
                            if !tracker.hidden_by_target {
                                overlay.set_visible(true);
                            }
                            overlay.set_gpu_opacity(1.0);
                        }
                        WireMessage::SetCapture { capture } => {
                            overlay.set_capture_hint(capture);
                        }
                    }
                }
            }
            if should_quit {
                break;
            }
            if let Some(deadline) = yield_until {
                if Instant::now() >= deadline {
                    yield_until = None;
                    if !tracker.hidden_by_target {
                        overlay.set_visible(true);
                    }
                    overlay.set_gpu_opacity(1.0);
                } else {
                    std::thread::sleep(Duration::from_millis(8));
                    continue;
                }
            }

            // Handle real native clicks on any `AnnotationCloseSurfaceWindows` (`×`) chip!
            let clicked_ids = close_chips.poll_dismissed();
            if !clicked_ids.is_empty() {
                if let Some(ref mut f) = active_frame {
                    let before = f.items.len();
                    f.items
                        .retain(|m| !clicked_ids.iter().any(|id| id == m.id()));
                    let removed = before.saturating_sub(f.items.len());
                    if removed > 0 {
                        marks_dismissed += removed as u64;
                        surface_boards
                            .insert(active_surface_id.clone(), (f.clone(), active_hud.clone()));
                        inc.load_frame(f, active_dpr);
                        let _ = overlay.clear_ink_bitmaps(&inc.pre_board, &inc.on_board);
                    }
                }
            }

            match tracker.step(&mut overlay, &mut width, &mut height)? {
                TrackStep::Exited => {
                    close_chips.hide_all();
                    if tracker.options.auto_clear_on_exit {
                        active_frame = None;
                        active_hud = None;
                        inc.clear();
                    }
                    if persistent_pipe {
                        tracker.unbind();
                        std::thread::sleep(Duration::from_millis(16));
                        continue;
                    } else {
                        break;
                    }
                }
                TrackStep::Hidden => {
                    close_chips.hide_all();
                    std::thread::sleep(Duration::from_millis(16));
                    continue;
                }
                TrackStep::Active { resized } => {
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
            overlay.present_gpu_frame(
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
            )?;
            frame_count += 1;
        }
    }

    close_chips.clear();
    stop_bg.store(true, Ordering::Relaxed);
    drop(enc_tx);
    if let Some(h) = bg_thread {
        let _ = h.join();
    }
    if let Some(h) = enc_thread {
        h.join()
            .map_err(|_| "encoder thread panicked".to_string())??;
    }

    let elapsed_s = start_all.elapsed().as_secs_f64().max(0.001);
    let mut active_surfaces: Vec<String> = surface_boards.keys().cloned().collect();
    active_surfaces.sort();
    let report = TelemetryReport {
        gpu_adapter: overlay.adapter_name.clone(),
        width,
        height,
        frames: frame_count,
        elapsed_s: (elapsed_s * 1000.0).round() / 1000.0,
        avg_fps: ((frame_count as f64 / elapsed_s) * 10.0).round() / 10.0,
        avg_frame_ms: ((elapsed_s * 1000.0 / frame_count.max(1) as f64) * 100.0).round() / 100.0,
        dirty_upload_ratio: if overlay.full_pixels_budget > 0 {
            ((overlay.dirty_pixels_uploaded as f64 / overlay.full_pixels_budget as f64) * 10000.0)
                .round()
                / 10000.0
        } else {
            0.0
        },
        bound_pid: tracker.pid,
        bound_hwnd: tracker.hwnd,
        moves_tracked: tracker.moves_tracked,
        resizes_tracked: tracker.resizes_tracked,
        auto_hides: tracker.auto_hides,
        auto_occluded_hides: tracker.auto_occluded_hides,
        partial_clip_updates: tracker.partial_clip_updates,
        auto_restores: tracker.auto_restores,
        marks_dismissed,
        monitors_detected: monitors.len(),
        active_surfaces,
        target_exited: tracker.target_exited,
        mirror_mp4: cli
            .mirror_mp4
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
    };
    let report_json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    if let Some(ref tp) = cli.telemetry_path {
        let _ = std::fs::write(tp, &report_json);
    }
    println!("{report_json}");
    Ok(())
}
