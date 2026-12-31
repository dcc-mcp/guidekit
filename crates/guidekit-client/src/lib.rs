//! Thin, synchronous, zero-Tokio `ipckit`-backed IPC client & typed scene
//! builder for GuideKit and DCC-Buddy overlay daemons.
//!
//! Designed for embedding directly in latency-sensitive hosts (`dcc-buddy`,
//! `dcc-cua`, `dcc-mcp-desktop`, `dcc-skydive`, Rust/Python DCC adapters):
//!
//! - **Unified `ipckit` transport**: shares [`ipckit::LocalSocketStream`] and
//!   [`ipckit::LocalSocketListener`] with the rest of the `dcc-mcp` ecosystem
//!   (Windows Named Pipes / Unix domain sockets, zero Tokio runtime required).
//! - **Headless fast-path (`< 2 ns`)**: setting `GUIDEKIT_DISABLE=1` or
//!   `DCC_BUDDY_DISABLE=1` short-circuits every call with an `AtomicU8` check
//!   before allocating or touching the OS.
//! - **Unified endpoint convention**: honors `GUIDEKIT_ENDPOINT` (or defaults
//!   to `\\.\pipe\guidekit-v1` on Windows / `~/.dcc-mcp/guidekit.sock` on Unix)
//!   and provides [`GuideKitClient::dcc_buddy()`] for `\\.\pipe\dcc-buddy-v1` /
//!   `~/.dcc-mcp/buddy.sock`.
//! - **Atomic capture handoff (`YieldOverlay` / `RestoreOverlay`)**: matches
//!   the 15 ms `dcc-buddy` RFC-0001 lease protocol with fail-safe `ttl_ms`.

pub use ipckit::{IpcError, LocalSocketListener, LocalSocketStream};

use guidekit::agent::{
    render_agent_mark, AgentMarkOperation, AgentMarkRequest, CaptureHint, CoordinateSpace,
    PictureSize, AGENT_MARK_PROTOCOL,
};
use guidekit::ink::InkStyle;
use guidekit::physics::{PointerSpeedPreset, TextStyle};
use guidekit::presentation::{
    Anchor, Bounds, BrushNib, BrushWidthModel, CancelReason, Mark, MarqueeAction, NoteAppearance,
    Placement, Point, PointerButton, PointerState, PointerTreatment, RenderFrame,
    StatusPillVariant, StrokeCap, StrokeJoin, Surface, TextAlign, TextFont, Theme, WhiteboardPaper,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

/// Default Windows Named Pipe endpoint for standalone GuideKit overlay hosts.
pub const DEFAULT_WINDOWS_PIPE: &str = r"\\.\pipe\guidekit-v1";
/// Shared DCC-Buddy Windows Named Pipe endpoint (RFC-0001).
pub const DCC_BUDDY_WINDOWS_PIPE: &str = r"\\.\pipe\dcc-buddy-v1";
/// Default Unix domain socket relative to `$HOME`.
pub const DEFAULT_UNIX_SOCKET_REL: &str = ".dcc-mcp/guidekit.sock";
/// Shared DCC-Buddy Unix domain socket relative to `$HOME`.
pub const DCC_BUDDY_UNIX_SOCKET_REL: &str = ".dcc-mcp/buddy.sock";

/// Cached headless-disable flag: 0 = uninitialized, 1 = enabled, 2 = disabled.
static DISABLE_CACHE: AtomicU8 = AtomicU8::new(0);
static LEASE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Fast `< 2 ns` check for `GUIDEKIT_DISABLE=1` / `DCC_BUDDY_DISABLE=1`.
#[inline]
pub fn is_globally_disabled() -> bool {
    match DISABLE_CACHE.load(Ordering::Relaxed) {
        2 => true,
        1 => false,
        _ => {
            let disabled = env_truthy("GUIDEKIT_DISABLE") || env_truthy("DCC_BUDDY_DISABLE");
            DISABLE_CACHE.store(if disabled { 2 } else { 1 }, Ordering::Relaxed);
            disabled
        }
    }
}

fn env_truthy(var: &str) -> bool {
    std::env::var(var)
        .map(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

fn default_true() -> bool {
    true
}

/// Window tracking & auto-hide policy for product onboarding bound to a live
/// application process (`pid`) or specific window (`hwnd`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowFollowOptions {
    /// Track target window screen position (`x`, `y`) at 60 fps.
    #[serde(default = "default_true")]
    pub follow_move: bool,
    /// Resize the GPU overlay & rescale active marks when the target window resizes.
    #[serde(default = "default_true")]
    pub follow_resize: bool,
    /// Auto-hide when the target window is minimized, hidden, or cloaked on
    /// another virtual desktop, and auto-restore as soon as it becomes visible again.
    #[serde(default = "default_true")]
    pub follow_visibility: bool,
    /// Anchor overlay directly above the target window in Z-order (instead of
    /// forcing global `HWND_TOPMOST`) so switching to other apps naturally covers
    /// the onboarding guide.
    #[serde(default = "default_true")]
    pub follow_z_order: bool,
    /// When `true`, also hide the overlay whenever the foreground window belongs
    /// to a different process (`GetForegroundWindow` PID != bound PID).
    #[serde(default)]
    pub hide_when_unfocused: bool,
    /// When `true` (default), hide the overlay whenever a higher foreign window
    /// (including foreign `WS_EX_TOPMOST` windows) heavily covers the bound target,
    /// and region-clip any partial overlap so zero pixels bleed over other apps.
    #[serde(default = "default_true")]
    pub hide_when_occluded: bool,
    /// Automatically clear & hide active marks when the bound process terminates.
    #[serde(default = "default_true")]
    pub auto_clear_on_exit: bool,
}

impl Default for WindowFollowOptions {
    fn default() -> Self {
        Self {
            follow_move: true,
            follow_resize: true,
            follow_visibility: true,
            follow_z_order: true,
            hide_when_unfocused: false,
            hide_when_occluded: true,
            auto_clear_on_exit: true,
        }
    }
}

/// Wire envelope spoken over Named Pipe / Unix Socket / `--scene-pipe` JSONL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum WireMessage {
    /// Push a compiled, clipped `RenderFrame` directly to the GPU overlay host.
    Frame {
        frame: RenderFrame,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        capture: Option<CaptureHint>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hud: Option<String>,
    },
    /// Clear the overlay immediately with an explicit reason.
    Clear {
        generation: u64,
        reason: CancelReason,
    },
    /// Bind the overlay to a live process (`pid`) and/or window (`hwnd`) so it
    /// follows move/resize, auto-hides on minimize/cloak/focus-loss, anchors
    /// naturally in Z-order, and auto-clears when the process exits.
    BindTarget {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pid: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hwnd: Option<isize>,
        #[serde(default)]
        options: WindowFollowOptions,
    },
    /// Detach from any bound process/window and stay free-floating.
    UnbindTarget,
    /// Bind the overlay to a specific physical display monitor (`DisplayAnnotationBoards`).
    BindMonitor {
        monitor_index: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        surface_id: Option<String>,
    },
    /// Dismiss a single mark by id (emitted by `AnnotationCloseSurfaceWindows` or caller).
    DismissMark { id: String },
    /// Atomically hide the overlay for a clean screenshot/capture window.
    /// The host auto-restores after `ttl_ms` even if the caller crashes.
    YieldOverlay {
        lease_id: String,
        ttl_ms: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// End an active `YieldOverlay` lease early and restore the overlay.
    RestoreOverlay { lease_id: String },
    /// Toggle OS capture exclusion (`WDA_EXCLUDEFROMCAPTURE` / macOS sharingType).
    SetCapture { capture: CaptureHint },
}

/// Result of attempting to emit a message to an overlay daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmitOutcome {
    /// Message was serialized and written to the transport.
    Sent,
    /// Skipped immediately because `GUIDEKIT_DISABLE=1` / `DCC_BUDDY_DISABLE=1`
    /// or `client.set_disabled(true)`.
    Disabled,
    /// Best-effort transport had no running overlay daemon (non-fatal).
    NoDaemon,
}

/// Transport sink for [`GuideKitClient`].
pub enum Transport {
    /// OS IPC endpoint path (Windows Named Pipe or Unix domain socket).
    Endpoint(String),
    /// In-memory or custom `Write` sink (e.g. `Vec<u8>`, child stdin pipe, test capture).
    Writer(Box<dyn Write + Send>),
    /// Explicitly disabled no-op transport.
    Null,
}

impl std::fmt::Debug for Transport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Endpoint(p) => f.debug_tuple("Endpoint").field(p).finish(),
            Self::Writer(_) => f.write_str("Writer(..)"),
            Self::Null => f.write_str("Null"),
        }
    }
}

/// Synchronous, zero-Tokio client that evaluates marks via `guidekit` and emits
/// `WireMessage` JSONL frames to a local GPU overlay host or DCC-Buddy daemon.
///
/// For `Transport::Endpoint`, keeps a persistent [`LocalSocketStream`] and a
/// reusable serialization buffer so high-rate 60–120 fps updates send each
/// JSONL frame in a single contiguous `write_all` syscall with transparent
/// one-shot reconnect if the overlay daemon restarts.
pub struct GuideKitClient {
    transport: Transport,
    endpoint_stream: Option<LocalSocketStream>,
    write_buf: Vec<u8>,
    guide_id: String,
    step_id: String,
    surface: Surface,
    generation: u64,
    current_marks: Vec<Mark>,
    targets: HashMap<String, Bounds>,
    capture: Option<CaptureHint>,
    disabled: bool,
    best_effort: bool,
}

impl GuideKitClient {
    /// Connect to `GUIDEKIT_ENDPOINT` or the default platform GuideKit pipe/socket.
    pub fn connect(guide_id: impl Into<String>, surface: Surface) -> Self {
        let endpoint = std::env::var("GUIDEKIT_ENDPOINT").unwrap_or_else(|_| default_endpoint());
        Self::with_transport(guide_id, surface, Transport::Endpoint(endpoint))
    }

    /// Connect to the shared DCC-Buddy daemon pipe/socket (`\\.\pipe\dcc-buddy-v1`).
    pub fn dcc_buddy(guide_id: impl Into<String>, surface: Surface) -> Self {
        let endpoint = std::env::var("DCC_BUDDY_ENDPOINT").unwrap_or_else(|_| dcc_buddy_endpoint());
        Self::with_transport(guide_id, surface, Transport::Endpoint(endpoint))
    }

    /// Create a client writing JSONL directly to any `Write + Send` sink
    /// (such as a child `guidekit-overlay --scene-pipe` stdin or test buffer).
    pub fn to_writer<W: Write + Send + 'static>(
        guide_id: impl Into<String>,
        surface: Surface,
        writer: W,
    ) -> Self {
        Self::with_transport(guide_id, surface, Transport::Writer(Box::new(writer)))
    }

    pub fn with_transport(
        guide_id: impl Into<String>,
        surface: Surface,
        transport: Transport,
    ) -> Self {
        Self {
            transport,
            endpoint_stream: None,
            write_buf: Vec::with_capacity(4096),
            guide_id: guide_id.into(),
            step_id: "step_1".into(),
            surface,
            generation: 0,
            current_marks: Vec::new(),
            targets: HashMap::new(),
            capture: Some(CaptureHint::Exclude),
            disabled: false,
            best_effort: true,
        }
    }

    /// Explicitly close any cached persistent `ipckit` stream (the next `emit`
    /// reconnects automatically).
    pub fn disconnect(&mut self) {
        self.endpoint_stream = None;
    }

    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    /// When `true` (default), a missing daemon returns `Ok(EmitOutcome::NoDaemon)`
    /// rather than failing host workflows.
    pub fn set_best_effort(&mut self, best_effort: bool) {
        self.best_effort = best_effort;
    }

    pub fn set_step(&mut self, step_id: impl Into<String>) {
        self.step_id = step_id.into();
    }

    pub fn set_surface(&mut self, surface: Surface) {
        self.surface = surface;
    }

    pub fn set_capture_hint(&mut self, capture: Option<CaptureHint>) {
        self.capture = capture;
    }

    pub fn set_targets(&mut self, targets: HashMap<String, Bounds>) {
        self.targets = targets;
    }

    pub fn upsert_target(&mut self, id: impl Into<String>, bounds: Bounds) {
        self.targets.insert(id.into(), bounds);
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Compile and transmit a complete replacement scene (`operation = "show"`).
    pub fn show(
        &mut self,
        marks: Vec<Mark>,
        space: CoordinateSpace,
        picture: Option<PictureSize>,
        hud: Option<String>,
    ) -> Result<(RenderFrame, EmitOutcome), String> {
        let next_gen = self.generation.saturating_add(1);
        let req = AgentMarkRequest {
            protocol: AGENT_MARK_PROTOCOL.into(),
            operation: AgentMarkOperation::Show,
            guide_id: self.guide_id.clone(),
            step_id: self.step_id.clone(),
            surface: self.surface.clone(),
            coordinate_space: space,
            picture,
            capture: self.capture,
            targets: self.targets.clone(),
            marks: marks.clone(),
            reduced_motion: false,
            generation: next_gen,
            current_generation: (self.generation > 0).then_some(self.generation),
            reason: None,
        };
        let frame = render_agent_mark(req)?;
        self.generation = frame.generation;
        self.current_marks = marks;
        let outcome = self
            .emit(&WireMessage::Frame {
                frame: frame.clone(),
                capture: self.capture,
                hud,
            })
            .map_err(|e| e.to_string())?;
        Ok((frame, outcome))
    }

    /// Incrementally upsert and/or remove marks by stable id (Skydive `DrawingScene` patch).
    pub fn patch(
        &mut self,
        upsert: Vec<Mark>,
        remove: &[&str],
        hud: Option<String>,
    ) -> Result<(RenderFrame, EmitOutcome), String> {
        let mut merged: Vec<Mark> = self
            .current_marks
            .iter()
            .filter(|m| !remove.contains(&m.id()))
            .cloned()
            .collect();
        for mark in upsert {
            if let Some(slot) = merged.iter_mut().find(|m| m.id() == mark.id()) {
                *slot = mark;
            } else {
                merged.push(mark);
            }
        }
        self.show(merged, CoordinateSpace::Surface, None, hud)
    }

    /// Clear all active marks with an explicit reason (`stop`, `takeover`, `step_change`).
    pub fn clear(&mut self, reason: CancelReason) -> Result<EmitOutcome, String> {
        let next_gen = self.generation.saturating_add(1);
        let req = AgentMarkRequest {
            protocol: AGENT_MARK_PROTOCOL.into(),
            operation: AgentMarkOperation::Clear,
            guide_id: self.guide_id.clone(),
            step_id: self.step_id.clone(),
            surface: self.surface.clone(),
            coordinate_space: CoordinateSpace::Surface,
            picture: None,
            capture: self.capture,
            targets: HashMap::new(),
            marks: Vec::new(),
            reduced_motion: false,
            generation: next_gen,
            current_generation: (self.generation > 0).then_some(self.generation),
            reason: Some(reason),
        };
        let frame = render_agent_mark(req)?;
        self.generation = frame.generation;
        self.current_marks.clear();
        self.emit(&WireMessage::Clear {
            generation: frame.generation,
            reason,
        })
        .map_err(|e| e.to_string())
    }

    /// Atomically yield the overlay for a clean screen observation (RFC-0001 lease).
    /// Returns the generated `lease_id` to pass to [`Self::restore_overlay`].
    pub fn yield_overlay(
        &mut self,
        ttl_ms: u32,
        reason: Option<String>,
    ) -> Result<(String, EmitOutcome), String> {
        let seq = LEASE_SEQ.fetch_add(1, Ordering::Relaxed);
        let lease_id = format!("yield-{}-{seq}", self.guide_id);
        let outcome = self
            .emit(&WireMessage::YieldOverlay {
                lease_id: lease_id.clone(),
                ttl_ms: ttl_ms.clamp(50, 30_000),
                reason,
            })
            .map_err(|e| e.to_string())?;
        Ok((lease_id, outcome))
    }

    /// Restore an overlay yielded by [`Self::yield_overlay`].
    pub fn restore_overlay(&mut self, lease_id: impl Into<String>) -> Result<EmitOutcome, String> {
        self.emit(&WireMessage::RestoreOverlay {
            lease_id: lease_id.into(),
        })
        .map_err(|e| e.to_string())
    }

    /// Bind the live GPU overlay to a target application PID using default
    /// onboarding tracking (follow move, resize, minimize/cloak auto-hide,
    /// natural Z-order above target, auto-clear on process exit).
    pub fn bind_pid(&mut self, pid: u32) -> Result<EmitOutcome, String> {
        self.bind_pid_with(pid, WindowFollowOptions::default())
    }

    /// Bind the live GPU overlay to a target application PID with explicit
    /// window-follow & auto-hide options.
    pub fn bind_pid_with(
        &mut self,
        pid: u32,
        options: WindowFollowOptions,
    ) -> Result<EmitOutcome, String> {
        if pid == 0 {
            return Err("bind_pid requires a non-zero process id".into());
        }
        self.emit(&WireMessage::BindTarget {
            pid: Some(pid),
            hwnd: None,
            options,
        })
        .map_err(|e| e.to_string())
    }

    /// Bind the live GPU overlay to an exact native window handle (`HWND`),
    /// optionally paired with its owning `pid`.
    pub fn bind_window(
        &mut self,
        hwnd: isize,
        pid: Option<u32>,
        options: WindowFollowOptions,
    ) -> Result<EmitOutcome, String> {
        if hwnd == 0 {
            return Err("bind_window requires a non-zero window handle".into());
        }
        self.emit(&WireMessage::BindTarget {
            pid,
            hwnd: Some(hwnd),
            options,
        })
        .map_err(|e| e.to_string())
    }

    /// Detach the overlay from its currently bound process/window.
    pub fn unbind_target(&mut self) -> Result<EmitOutcome, String> {
        self.emit(&WireMessage::UnbindTarget)
            .map_err(|e| e.to_string())
    }

    /// Emit a raw `WireMessage` over the configured transport.
    pub fn emit(&mut self, msg: &WireMessage) -> io::Result<EmitOutcome> {
        if self.disabled || is_globally_disabled() {
            return Ok(EmitOutcome::Disabled);
        }
        if matches!(self.transport, Transport::Null) {
            return Ok(EmitOutcome::Disabled);
        }
        self.write_buf.clear();
        serde_json::to_writer(&mut self.write_buf, msg)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        self.write_buf.push(b'\n');

        match &mut self.transport {
            Transport::Null => Ok(EmitOutcome::Disabled),
            Transport::Writer(w) => {
                w.write_all(&self.write_buf)?;
                w.flush()?;
                Ok(EmitOutcome::Sent)
            }
            Transport::Endpoint(path) => {
                let path = path.clone();
                match write_endpoint_persistent(&path, &mut self.endpoint_stream, &self.write_buf) {
                    Ok(()) => Ok(EmitOutcome::Sent),
                    Err(e) if self.best_effort && is_missing_daemon(&e) => {
                        Ok(EmitOutcome::NoDaemon)
                    }
                    Err(e) => Err(e),
                }
            }
        }
    }
}

/// Ergonomic fluent scene builder for constructing GuideKit mark lists in Rust.
#[derive(Debug, Default, Clone)]
pub struct SceneBuilder {
    marks: Vec<Mark>,
}

impl SceneBuilder {
    pub fn new() -> Self {
        Self { marks: Vec::new() }
    }

    pub fn build(self) -> Vec<Mark> {
        self.marks
    }

    pub fn push(mut self, mark: Mark) -> Self {
        self.marks.push(mark);
        self
    }

    pub fn circle(
        mut self,
        id: impl Into<String>,
        target_id: impl Into<String>,
        padding: f32,
        style: Option<InkStyle>,
    ) -> Self {
        self.marks.push(Mark::Circle {
            id: id.into(),
            anchor: Anchor {
                target_id: target_id.into(),
                nx: 0.5,
                ny: 0.5,
                offset_x: 0.0,
                offset_y: 0.0,
            },
            padding,
            perspective_tilt: 0.0,
            color: None,
            style,
        });
        self
    }

    pub fn arrow(
        mut self,
        id: impl Into<String>,
        from_target: impl Into<String>,
        to_target: impl Into<String>,
        style: Option<InkStyle>,
    ) -> Self {
        self.marks.push(Mark::Arrow {
            id: id.into(),
            from: Anchor {
                target_id: from_target.into(),
                nx: 0.5,
                ny: 0.5,
                offset_x: 0.0,
                offset_y: 0.0,
            },
            to: Anchor {
                target_id: to_target.into(),
                nx: 0.5,
                ny: 0.5,
                offset_x: 0.0,
                offset_y: 0.0,
            },
            elevation: 0.0,
            color: None,
            style,
        });
        self
    }

    pub fn box3d(
        mut self,
        id: impl Into<String>,
        bounds: Bounds,
        depth: Option<f32>,
        color: impl Into<String>,
        show_axes: bool,
        label: Option<String>,
    ) -> Self {
        self.marks.push(Mark::Box3d {
            id: id.into(),
            anchor: None,
            bounds: Some(bounds),
            padding: 0.0,
            depth,
            yaw_deg: -26.0,
            pitch_deg: 18.0,
            color: Some(color.into()),
            fill_opacity: 0.12,
            show_axes,
            label,
            style: Some(InkStyle::Clean),
        });
        self
    }

    pub fn status_pill(
        mut self,
        id: impl Into<String>,
        position: Point,
        variant: StatusPillVariant,
        title: impl Into<String>,
        detail: Option<String>,
    ) -> Self {
        self.marks.push(Mark::StatusPill {
            id: id.into(),
            anchor: None,
            position: Some(position),
            variant,
            title: title.into(),
            detail,
            countdown_ms: 3600,
            color: None,
            dismissible: true,
        });
        self
    }

    pub fn margin_note(
        mut self,
        id: impl Into<String>,
        target_id: impl Into<String>,
        badge_number: Option<u32>,
        heading: Option<String>,
        body: impl Into<String>,
        color: impl Into<String>,
    ) -> Self {
        self.marks.push(Mark::Note {
            id: id.into(),
            anchor: Anchor {
                target_id: target_id.into(),
                nx: 1.0,
                ny: 0.5,
                offset_x: 0.0,
                offset_y: 0.0,
            },
            heading,
            body: body.into(),
            placement: Some(Placement::Right),
            appearance: NoteAppearance::Margin,
            badge_number,
            color: Some(color.into()),
        });
        self
    }

    pub fn felt_pen(
        mut self,
        id: impl Into<String>,
        points: Vec<Point>,
        width: f32,
        color: impl Into<String>,
    ) -> Self {
        self.marks.push(Mark::Brush {
            id: id.into(),
            points,
            width: Some(width),
            color: Some(color.into()),
            opacity: 1.0,
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            width_model: BrushWidthModel::PhysicalNib,
            nib: BrushNib::FeltPen,
            seed: None,
            speed: None,
        });
        self
    }

    pub fn chisel_highlighter(
        mut self,
        id: impl Into<String>,
        points: Vec<Point>,
        width: f32,
        color: impl Into<String>,
        opacity: f32,
    ) -> Self {
        self.marks.push(Mark::Brush {
            id: id.into(),
            points,
            width: Some(width),
            color: Some(color.into()),
            opacity,
            cap: StrokeCap::Butt,
            join: StrokeJoin::Round,
            width_model: BrushWidthModel::PhysicalNib,
            nib: BrushNib::ChiselHighlighter,
            seed: None,
            speed: None,
        });
        self
    }

    pub fn marquee_rect(
        mut self,
        id: impl Into<String>,
        bounds: Bounds,
        label: Option<String>,
        dim_outside: f32,
    ) -> Self {
        self.marks.push(Mark::Marquee {
            id: id.into(),
            anchor: None,
            bounds: Some(bounds),
            points: None,
            padding: 0.0,
            radius: 4.0,
            marching_ants: true,
            handles: true,
            dim_outside,
            drag_sweep: true,
            size_badge: true,
            label,
            color: Some("accent".into()),
            action: MarqueeAction::Select,
        });
        self
    }

    pub fn marquee_lasso(
        mut self,
        id: impl Into<String>,
        points: Vec<Point>,
        label: Option<String>,
    ) -> Self {
        self.marks.push(Mark::Marquee {
            id: id.into(),
            anchor: None,
            bounds: None,
            points: Some(points),
            padding: 0.0,
            radius: 0.0,
            marching_ants: true,
            handles: false,
            dim_outside: 0.0,
            drag_sweep: false,
            size_badge: true,
            label,
            color: Some("cyan".into()),
            action: MarqueeAction::Select,
        });
        self
    }

    pub fn platter(
        mut self,
        id: impl Into<String>,
        position: Point,
        heading: Option<String>,
        body: impl Into<String>,
    ) -> Self {
        self.marks.push(Mark::Platter {
            id: id.into(),
            anchor: None,
            position: Some(position),
            width: None,
            height: None,
            heading,
            body: body.into(),
            text_style: TextStyle::Callout,
            emphasized: false,
            tint: None,
            radius: 14.0,
            placement: Some(Placement::Top),
            dismissible: true,
            motion: None,
        });
        self
    }

    pub fn pointer(
        mut self,
        id: impl Into<String>,
        position: Point,
        state: PointerState,
        button: Option<PointerButton>,
        label: Option<String>,
    ) -> Self {
        self.marks.push(Mark::Pointer {
            id: id.into(),
            anchor: None,
            position: Some(position),
            state,
            button,
            angle: None,
            label,
            motion: None,
            treatment: Some(PointerTreatment::Skydive),
            speed_preset: Some(PointerSpeedPreset::Balanced),
            trail: Some(true),
            smear: Some(true),
            sprite_path: None,
            sprite_hotspot: None,
            sprite_size: None,
            badge_path: None,
            accent: None,
        });
        self
    }

    pub fn text(
        mut self,
        id: impl Into<String>,
        position: Point,
        text: impl Into<String>,
        font: TextFont,
        color: impl Into<String>,
    ) -> Self {
        self.marks.push(Mark::Text {
            id: id.into(),
            position,
            text: text.into(),
            font,
            font_size: None,
            text_style: Some(TextStyle::Title3),
            emphasized: false,
            color: Some(color.into()),
            max_width: None,
            align: TextAlign::Left,
        });
        self
    }

    pub fn whiteboard(
        mut self,
        id: impl Into<String>,
        bounds: Bounds,
        title: Option<String>,
        paper: WhiteboardPaper,
    ) -> Self {
        self.marks.push(Mark::Whiteboard {
            id: id.into(),
            anchor: None,
            bounds: Some(bounds),
            padding: 0.0,
            title,
            paper,
            background: None,
            border: None,
            radius: 16.0,
            pull_out: true,
            dim_outside: 0.0,
            dismissible: true,
        });
        self
    }

    pub fn eraser(mut self, id: impl Into<String>, points: Vec<Point>, width: f32) -> Self {
        self.marks.push(Mark::Brush {
            id: id.into(),
            points,
            width: Some(width),
            color: None,
            opacity: 1.0,
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            width_model: BrushWidthModel::PhysicalNib,
            nib: BrushNib::Eraser,
            seed: None,
            speed: None,
        });
        self
    }

    pub fn reply(
        mut self,
        id: impl Into<String>,
        position: Point,
        title: Option<String>,
        lines: Vec<String>,
    ) -> Self {
        self.marks.push(Mark::Reply {
            id: id.into(),
            anchor: None,
            position: Some(position),
            width: None,
            title,
            lines,
            interval_ms: 180,
            instant: false,
            tint: None,
            radius: 16.0,
            placement: Some(Placement::Right),
            motion: None,
        });
        self
    }

    pub fn callout(
        mut self,
        id: impl Into<String>,
        position: Point,
        step: u32,
        label: Option<String>,
    ) -> Self {
        self.marks.push(Mark::Callout {
            id: id.into(),
            anchor: None,
            position: Some(position),
            step,
            label,
            placement: Some(Placement::Top),
            color: Some("accent".into()),
            style: Some(InkStyle::Hand),
        });
        self
    }
}

/// Convenience helper for building a standard logical surface.
pub fn surface(
    id: impl Into<String>,
    width: f32,
    height: f32,
    theme: Theme,
    hand_ink: bool,
) -> Surface {
    Surface {
        id: id.into(),
        clip: Bounds {
            x: 0.0,
            y: 0.0,
            width,
            height,
        },
        scale: 1.0,
        theme,
        device_pixel_ratio: 1.0,
        profile: None,
        obstacles: Vec::new(),
        ink_style: if hand_ink {
            InkStyle::Hand
        } else {
            InkStyle::Clean
        },
    }
}

fn default_endpoint() -> String {
    #[cfg(windows)]
    {
        DEFAULT_WINDOWS_PIPE.to_string()
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        format!("{home}/{DEFAULT_UNIX_SOCKET_REL}")
    }
}

fn dcc_buddy_endpoint() -> String {
    #[cfg(windows)]
    {
        DCC_BUDDY_WINDOWS_PIPE.to_string()
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        format!("{home}/{DCC_BUDDY_UNIX_SOCKET_REL}")
    }
}

/// Bind a cross-platform `ipckit` local-socket listener for an overlay host
/// (`\\.\pipe\...` on Windows, Unix domain socket path on Unix).
pub fn bind_listener(endpoint: &str) -> ipckit::Result<LocalSocketListener> {
    LocalSocketListener::bind(endpoint)
}

fn is_missing_daemon(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::NotFound
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::PermissionDenied
    )
}

fn map_ipc_error(err: IpcError) -> io::Error {
    match err {
        IpcError::NotFound(msg) => io::Error::new(io::ErrorKind::NotFound, msg),
        IpcError::PermissionDenied(msg) => io::Error::new(io::ErrorKind::PermissionDenied, msg),
        IpcError::Closed => io::Error::new(io::ErrorKind::BrokenPipe, "ipc channel closed"),
        IpcError::Timeout => io::Error::new(io::ErrorKind::TimedOut, "ipc timed out"),
        IpcError::WouldBlock => io::Error::new(io::ErrorKind::WouldBlock, "ipc would block"),
        IpcError::Io(e) => e,
        other => io::Error::other(other.to_string()),
    }
}

fn is_pipe_busy(err: &IpcError) -> bool {
    match err {
        IpcError::Io(e) => e.raw_os_error() == Some(231),
        IpcError::InvalidState(msg) => msg.to_ascii_lowercase().contains("busy"),
        _ => false,
    }
}

fn connect_endpoint_with_retry(path: &str) -> io::Result<LocalSocketStream> {
    const MAX_ATTEMPTS: usize = 10;
    for attempt in 0..MAX_ATTEMPTS {
        match LocalSocketStream::connect(path) {
            Ok(stream) => return Ok(stream),
            Err(err) if is_pipe_busy(&err) && attempt + 1 < MAX_ATTEMPTS => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => return Err(map_ipc_error(err)),
        }
    }
    unreachable!()
}

fn write_endpoint_persistent(
    path: &str,
    cached: &mut Option<LocalSocketStream>,
    payload: &[u8],
) -> io::Result<()> {
    // Fast path: reuse persistent ipckit stream with a single contiguous write syscall.
    if let Some(stream) = cached.as_mut() {
        if stream.write_all(payload).is_ok() && stream.flush().is_ok() {
            return Ok(());
        }
        // Peer closed or restarted — drop stale handle and transparently reconnect once.
        *cached = None;
    }
    let mut stream = connect_endpoint_with_retry(path)?;
    stream.write_all(payload)?;
    stream.flush()?;
    *cached = Some(stream);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct SharedBuf(Arc<Mutex<Vec<u8>>>);

    impl Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn scene_builder_show_patch_yield_restore_and_clear_roundtrip() {
        let sink = SharedBuf::default();
        let mut client = GuideKitClient::to_writer(
            "demo",
            surface("viewport", 1280.0, 720.0, Theme::Dark, true),
            sink.clone(),
        );
        client.upsert_target(
            "render_btn",
            Bounds {
                x: 80.0,
                y: 40.0,
                width: 140.0,
                height: 36.0,
            },
        );
        let marks = SceneBuilder::new()
            .circle("c1", "render_btn", 8.0, Some(InkStyle::Hand))
            .chisel_highlighter(
                "hi1",
                vec![Point { x: 80.0, y: 58.0 }, Point { x: 220.0, y: 58.0 }],
                22.0,
                "yellow",
                0.42,
            )
            .marquee_rect(
                "m1",
                Bounds {
                    x: 320.0,
                    y: 120.0,
                    width: 400.0,
                    height: 240.0,
                },
                Some("VIEWPORT".into()),
                0.22,
            )
            .build();

        let (frame, outcome) = client
            .show(marks, CoordinateSpace::Surface, None, Some("Step 1".into()))
            .unwrap();
        assert_eq!(outcome, EmitOutcome::Sent);
        assert_eq!(frame.generation, 1);
        assert_eq!(frame.items.len(), 3);

        let (patched, outcome) = client
            .patch(
                SceneBuilder::new()
                    .platter(
                        "p1",
                        Point { x: 760.0, y: 120.0 },
                        Some("Tip".into()),
                        "Marquee selected 400x240 region.",
                    )
                    .build(),
                &["c1"],
                None,
            )
            .unwrap();
        assert_eq!(outcome, EmitOutcome::Sent);
        assert_eq!(patched.generation, 2);
        assert_eq!(patched.items.len(), 3);

        let (lease, y_out) = client
            .yield_overlay(500, Some("screenshot".into()))
            .unwrap();
        assert_eq!(y_out, EmitOutcome::Sent);
        assert_eq!(client.restore_overlay(lease).unwrap(), EmitOutcome::Sent);
        assert_eq!(
            client
                .bind_pid_with(
                    4242,
                    WindowFollowOptions {
                        hide_when_unfocused: true,
                        ..Default::default()
                    }
                )
                .unwrap(),
            EmitOutcome::Sent
        );
        assert_eq!(client.unbind_target().unwrap(), EmitOutcome::Sent);
        assert_eq!(client.clear(CancelReason::Stop).unwrap(), EmitOutcome::Sent);
        assert!(client.generation() >= 3);

        let raw = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        let lines: Vec<&str> = raw.lines().collect();
        assert_eq!(lines.len(), 7);
        for line in &lines {
            let parsed: WireMessage = serde_json::from_str(line).unwrap();
            let _ = parsed;
        }
        match serde_json::from_str::<WireMessage>(lines[4]).unwrap() {
            WireMessage::BindTarget { pid, hwnd, options } => {
                assert_eq!(pid, Some(4242));
                assert_eq!(hwnd, None);
                assert!(options.follow_move);
                assert!(options.follow_visibility);
                assert!(options.follow_z_order);
                assert!(options.hide_when_unfocused);
            }
            other => panic!("expected BindTarget, got {other:?}"),
        }
    }

    #[test]
    fn disabled_client_short_circuits_without_writing() {
        let sink = SharedBuf::default();
        let mut client = GuideKitClient::to_writer(
            "demo",
            surface("viewport", 800.0, 600.0, Theme::Light, false),
            sink.clone(),
        );
        client.set_disabled(true);
        let (_, outcome) = client
            .show(
                SceneBuilder::new()
                    .marquee_rect(
                        "m1",
                        Bounds {
                            x: 10.0,
                            y: 10.0,
                            width: 100.0,
                            height: 80.0,
                        },
                        None,
                        0.0,
                    )
                    .build(),
                CoordinateSpace::Surface,
                None,
                None,
            )
            .unwrap();
        assert_eq!(outcome, EmitOutcome::Disabled);
        assert!(sink.0.lock().unwrap().is_empty());
    }

    #[test]
    fn ipckit_local_socket_roundtrip_delivers_jsonl_wire_messages() {
        use std::io::{BufRead, BufReader};
        use std::time::{SystemTime, UNIX_EPOCH};

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        #[cfg(windows)]
        let endpoint = format!(
            r"\\.\pipe\guidekit-ipckit-test-{}-{nonce}",
            std::process::id()
        );
        #[cfg(not(windows))]
        let endpoint = format!(
            "/tmp/guidekit-ipckit-test-{}-{nonce}.sock",
            std::process::id()
        );

        let listener = bind_listener(&endpoint).expect("bind ipckit listener");
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (msg_tx, msg_rx) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let _ = ready_tx.send(());
            // Persistent client sends all 3 frames over ONE single ipckit connection!
            let stream = listener.accept().expect("accept persistent client");
            let reader = BufReader::new(stream);
            for line in reader.lines() {
                let line = line.expect("read line");
                if !line.trim().is_empty() {
                    let msg = serde_json::from_str::<WireMessage>(&line).expect("json");
                    msg_tx.send(msg).expect("send msg");
                }
            }
        });
        ready_rx.recv().expect("server thread started");
        // Allow Windows NPFS to finish registering the initial `CreateNamedPipeW` instance.
        std::thread::sleep(std::time::Duration::from_millis(30));

        let mut client = GuideKitClient::with_transport(
            "ipckit-demo",
            surface("viewport", 1280.0, 720.0, Theme::Dark, true),
            Transport::Endpoint(endpoint),
        );
        client.set_best_effort(false);

        let marks = SceneBuilder::new()
            .marquee_rect(
                "m1",
                Bounds {
                    x: 40.0,
                    y: 40.0,
                    width: 200.0,
                    height: 120.0,
                },
                Some("IPCKIT".into()),
                0.2,
            )
            .build();
        let (_, out1) = client
            .show(marks, CoordinateSpace::Surface, None, Some("Live".into()))
            .expect("show over ipckit");
        assert_eq!(out1, EmitOutcome::Sent);
        assert_eq!(client.bind_pid(4321).expect("bind_pid"), EmitOutcome::Sent);
        assert_eq!(
            client.clear(CancelReason::Stop).expect("clear"),
            EmitOutcome::Sent
        );
        // Close client stream so server EOF finishes cleanly.
        client.disconnect();

        server.join().expect("server thread");
        let received: Vec<WireMessage> = (0..3)
            .map(|_| {
                msg_rx
                    .recv_timeout(std::time::Duration::from_secs(2))
                    .expect("received message")
            })
            .collect();
        assert_eq!(received.len(), 3);
        assert!(matches!(received[0], WireMessage::Frame { .. }));
        assert!(matches!(
            received[1],
            WireMessage::BindTarget {
                pid: Some(4321),
                ..
            }
        ));
        assert!(matches!(
            received[2],
            WireMessage::Clear {
                reason: CancelReason::Stop,
                ..
            }
        ));
    }

    #[test]
    fn ipckit_persistent_stream_reconnects_and_streams_fast() {
        use std::io::{BufRead, BufReader};
        use std::time::{Instant, SystemTime, UNIX_EPOCH};

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        #[cfg(windows)]
        let endpoint = format!(
            r"\\.\pipe\guidekit-ipckit-perf-{}-{nonce}",
            std::process::id()
        );
        #[cfg(not(windows))]
        let endpoint = format!(
            "/tmp/guidekit-ipckit-perf-{}-{nonce}.sock",
            std::process::id()
        );

        let listener = bind_listener(&endpoint).expect("bind ipckit listener");
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (session1_dropped_tx, session1_dropped_rx) = std::sync::mpsc::channel();
        const BURST: usize = 200;
        let server = std::thread::spawn(move || {
            let _ = ready_tx.send(());
            // Session 1: accept, read 1 frame, then simulate daemon restart by dropping stream.
            {
                let stream = listener.accept().expect("accept session 1");
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).expect("read first");
                assert!(!line.trim().is_empty());
            }
            let _ = session1_dropped_tx.send(());
            // Session 2: accept transparently reconnected persistent stream and read BURST frames.
            let stream = listener.accept().expect("accept session 2");
            let reader = BufReader::new(stream);
            let mut count = 0usize;
            for line in reader.lines() {
                if !line.expect("read burst line").trim().is_empty() {
                    count += 1;
                }
            }
            count
        });
        ready_rx.recv().expect("server started");
        std::thread::sleep(std::time::Duration::from_millis(30));

        let mut client = GuideKitClient::with_transport(
            "ipckit-perf",
            surface("viewport", 1920.0, 1080.0, Theme::Dark, true),
            Transport::Endpoint(endpoint),
        );
        client.set_best_effort(false);

        assert_eq!(client.bind_pid(1001).expect("session 1"), EmitOutcome::Sent);
        // Wait explicitly until the server has dropped session 1 before starting the burst.
        session1_dropped_rx
            .recv()
            .expect("server dropped session 1");

        let t0 = Instant::now();
        for i in 0..BURST {
            assert_eq!(
                client.bind_pid(2000 + i as u32).expect("persistent burst"),
                EmitOutcome::Sent
            );
        }
        let elapsed = t0.elapsed();
        client.disconnect();

        let count = server.join().expect("server thread");
        assert_eq!(count, BURST);
        let us_per_msg = elapsed.as_secs_f64() * 1e6 / BURST as f64;
        eprintln!(
            "[ipckit persistent stream] {BURST} messages in {:.2} ms ({us_per_msg:.1} us/msg)",
            elapsed.as_secs_f64() * 1e3
        );
    }

    #[test]
    fn ipckit_missing_daemon_returns_no_daemon_in_best_effort_mode() {
        #[cfg(windows)]
        let missing = format!(r"\\.\pipe\guidekit-nonexistent-{}", std::process::id());
        #[cfg(not(windows))]
        let missing = format!("/tmp/guidekit-nonexistent-{}.sock", std::process::id());

        let mut client = GuideKitClient::with_transport(
            "missing",
            surface("viewport", 640.0, 360.0, Theme::Light, false),
            Transport::Endpoint(missing),
        );
        let out = client.clear(CancelReason::Stop).expect("best-effort");
        assert_eq!(out, EmitOutcome::NoDaemon);

        client.set_best_effort(false);
        assert!(client.clear(CancelReason::Stop).is_err());
    }
}
