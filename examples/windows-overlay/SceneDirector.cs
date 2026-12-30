using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Globalization;
using System.IO;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

public sealed class HudPayload {
    public string phase, tool, space, frame_id, capture, status, summary, detail;
    public bool is_error;
}

public sealed class GhostRect {
    public float x, y, width, height;
    public string label;
}

public sealed class ScenePacket {
    public string type;
    public int seq;
    public Frame frame;
    public LiveDelta delta;
    public HudPayload hud;
    public GhostRect[] ghost_boxes;
}

// Persistent real-application transparent click-through overlay driven by real
// guidekit call / mark / stream outputs over stdin JSONL, rendered at 60 Hz
// with 1:1 Skydive physics (analytic spring, logarithmic cursor flight + trail
// + velocity smear + press scale, TapBurst spring-pop, progressive RasterInkPen
// dabs, and live WDA_EXCLUDEFROMCAPTURE toggling).
internal sealed class SceneDirector : NativeWindow, IDisposable {
    const double SpringAlpha = 13.67516802150851;
    const double SpringOmegaD = 12.42974586986279;
    const double CriticalNorm = 0.9927049442755639;
    const double Ln7 = 1.9459101490553132;

    sealed class Spring2 {
        public double X0, Y0, Vx0, Vy0, Tx, Ty, T0;
        public bool Active;
        public void SetImmediate(double x, double y, double now) {
            Tx = x; Ty = y; X0 = 0; Y0 = 0; Vx0 = 0; Vy0 = 0; T0 = now; Active = true;
        }
        public void Eval(double now, out double x, out double y, out double vx, out double vy) {
            double dt = Math.Max(0, now - T0);
            if (!Active || dt > 0.65) { x = Tx; y = Ty; vx = 0; vy = 0; return; }
            double e = Math.Exp(-SpringAlpha * dt);
            double c = Math.Cos(SpringOmegaD * dt);
            double s = Math.Sin(SpringOmegaD * dt);
            double ax = (SpringAlpha * X0 + Vx0) / SpringOmegaD;
            double ay = (SpringAlpha * Y0 + Vy0) / SpringOmegaD;
            x = Tx + e * (X0 * c + ax * s);
            y = Ty + e * (Y0 * c + ay * s);
            vx = e * ((-SpringAlpha * X0 + SpringOmegaD * ax) * c + (-SpringAlpha * ax - SpringOmegaD * X0) * s);
            vy = e * ((-SpringAlpha * Y0 + SpringOmegaD * ay) * c + (-SpringAlpha * ay - SpringOmegaD * Y0) * s);
        }
        public void Retarget(double nx, double ny, double now, bool instant) {
            if (!Active || instant) { SetImmediate(nx, ny, now); return; }
            double cx, cy, cvx, cvy;
            Eval(now, out cx, out cy, out cvx, out cvy);
            X0 = cx - nx; Y0 = cy - ny; Vx0 = cvx; Vy0 = cvy; Tx = nx; Ty = ny; T0 = now; Active = true;
        }
    }

    sealed class PointerAnim {
        public double StartX, StartY, EndX, EndY, StartT, Dur, PressStart, ReleaseStart;
        public bool IsLogarithmic, Pressed, HasInit, Trail, Smear;
        public Spring2 Spring = new Spring2();
        public List<PointF> TrailPts = new List<PointF>();
        public List<double> TrailTimes = new List<double>();
        public double CurX, CurY, Vx, Vy;
    }

    sealed class RippleAnim {
        public double StartT;
        public float X, Y, Radius, DurationSec;
    }

    sealed class BrushAnim {
        public double StartT;
        public int Count;
    }

    // Hand ink replays by pen time; new marks queue behind ones still being drawn.
    sealed class InkAnim {
        public double StartT;
        public float Duration;
        public string Signature;
    }

    sealed class RectAnim {
        public Spring2 Pos = new Spring2();
        public Spring2 Size = new Spring2();
    }

    sealed class ArcAnim {
        public double StartT;
        public float PrevEnd;
    }

    readonly Screen screen;
    readonly IntPtr targetHwnd;
    readonly int maxSeconds;
    readonly bool showHud;
    readonly float dpr;
    Rectangle destRect;
    readonly Native.Surface surface;
    readonly Bitmap inkLayer;
    readonly byte[] inkCommitted;
    Rectangle inkAffected = Rectangle.Empty;
    Rectangle inkOldBoard = Rectangle.Empty;
    Color inkColor = Color.White;
    float inkWidth = 4f;
    string inkTool = "pen";
    Selection inkSelection;
    readonly Stopwatch inkTyping = new Stopwatch();
    int inkShown, inkTotal;

    readonly Stopwatch clockWatch = Stopwatch.StartNew();
    readonly BlockingCollection<ScenePacket> queue = new BlockingCollection<ScenePacket>(256);
    readonly Dictionary<string, PointerAnim> pointers = new Dictionary<string, PointerAnim>();
    readonly Dictionary<string, RippleAnim> ripples = new Dictionary<string, RippleAnim>();
    readonly Dictionary<string, BrushAnim> brushes = new Dictionary<string, BrushAnim>();
    readonly Dictionary<string, InkAnim> inks = new Dictionary<string, InkAnim>();
    double inkQueueEnd;
    readonly List<InkPt> liveStroke = new List<InkPt>();
    bool inkLayerUsed;
    readonly Dictionary<string, RectAnim> rects = new Dictionary<string, RectAnim>();
    readonly Dictionary<string, ArcAnim> arcs = new Dictionary<string, ArcAnim>();
    readonly Dictionary<string, double> gestureStarts = new Dictionary<string, double>();

    Frame currentFrame;
    HudPayload currentHud;
    GhostRect[] currentGhosts;
    double lastRenderTime;
    bool dirty = true;
    uint currentAffinity;
    bool affinityChanged;
    readonly object renderLock = new object();
    System.Windows.Forms.Timer tickTimer;
    Thread readerThread;
    volatile bool stopped;
    volatile bool quitting;

    SceneDirector(Screen screen, IntPtr targetHwnd, int maxSeconds, bool showHud) {
        this.screen = screen;
        this.targetHwnd = targetHwnd;
        this.maxSeconds = maxSeconds;
        this.showHud = showHud;
        uint dpi = targetHwnd != IntPtr.Zero ? Native.GetDpiForWindow(targetHwnd) : Native.Dpi(screen);
        if (dpi == 0) dpi = Native.Dpi(screen);
        dpr = dpi / 96f;
        destRect = ResolveTargetRect();
        surface = new Native.Surface(destRect.Size);
        inkLayer = new Bitmap(destRect.Width, destRect.Height, PixelFormat.Format32bppPArgb);
        inkCommitted = new byte[4 * destRect.Width * destRect.Height];
        using (var g = Graphics.FromImage(inkLayer)) g.Clear(Color.Transparent);
    }

    Rectangle ResolveTargetRect() {
        if (targetHwnd != IntPtr.Zero) {
            Native.Edges e;
            if (Native.GetWindowRect(targetHwnd, out e) && e.right > e.left && e.bottom > e.top)
                return Rectangle.FromLTRB(e.left, e.top, e.right, e.bottom);
        }
        return screen.Bounds;
    }

    protected override void WndProc(ref Message m) {
        if (m.Msg == 0x84) { m.Result = new IntPtr(-1); return; } // HTTRANSPARENT
        if (m.Msg == 0x21) { m.Result = new IntPtr(3); return; }  // MA_NOACTIVATE
        base.WndProc(ref m);
    }

    void EnsureWindow() {
        if (Handle != IntPtr.Zero) return;
        const int flags = Native.Layered | Native.Through | Native.NoActivate | Native.Tool;
        CreateHandle(new CreateParams {
            Caption = "GuideKit · Live Scene",
            Style = unchecked((int)0x80000000),
            ExStyle = flags,
            X = destRect.X, Y = destRect.Y, Width = destRect.Width, Height = destRect.Height
        });
        surface.Upload(Handle, destRect.Location);
        Native.Require(Native.SetWindowPos(Handle, new IntPtr(-1), destRect.X, destRect.Y,
            destRect.Width, destRect.Height, 0x53), "Show scene overlay");
    }

    void SetCaptureAffinity(string captureHint) {
        EnsureWindow();
        uint want = captureHint == "exclude" ? Native.Exclude : 0u;
        if (want == currentAffinity) return;
        if (Native.SetWindowDisplayAffinity(Handle, want)) {
            currentAffinity = want;
            affinityChanged = want != 0u;
        }
    }

    static double CriticalEase(double u) {
        if (u <= 0) return 0;
        if (u >= 1) return 1;
        return (1.0 - (1.0 + 7.0 * u) * Math.Exp(-7.0 * u)) / CriticalNorm;
    }

    static double Smoothstep(double u) {
        if (u <= 0) return 0;
        if (u >= 1) return 1;
        return u * u * (3.0 - 2.0 * u);
    }

    static double SpringPop(double u) {
        if (u <= 0) return 0;
        if (u >= 1) return 1;
        double w = 1.4 * u;
        double env = Math.Exp(-2.2 * u);
        double wave = Math.Cos(Math.PI * w) * (0.72 - 1.0) + Math.Sin(Math.PI * w) * 0.7002817496043395;
        return Math.Max(0, (1.0 + env * wave) / 1.110803158362334 + (1.0 - 1.0 / 1.110803158362334) * u);
    }

    static double LogarithmicDuration(double dist, string preset) {
        if (preset == "fast") return 0.0;
        double speed = preset == "deliberate" ? 2600.0 : 5200.0;
        double dEff = 600.0 * Math.Log(1.0 + dist / 100.0) / Ln7;
        return Math.Max(0.14, Math.Min(0.85, (dEff / speed) * 2.2));
    }

    void ApplyPacket(ScenePacket pkt) {
        if (stopped || quitting) return;
        double now = clockWatch.Elapsed.TotalSeconds;
        dirty = true;
        if (pkt.hud != null) currentHud = pkt.hud;
        if (pkt.ghost_boxes != null) currentGhosts = pkt.ghost_boxes;

        if (pkt.type == "quit") {
            quitting = true;
            Application.ExitThread();
            return;
        }
        if (pkt.type == "frame" && pkt.frame != null) {
            currentFrame = pkt.frame;
            if (pkt.ghost_boxes == null) currentGhosts = null;
            SetCaptureAffinity(currentFrame.capture);
            SyncAnimations(currentFrame, now);
            EmitAck(pkt.seq, "frame");
            return;
        }
        if (pkt.type == "stream_delta" && pkt.delta != null) {
            ApplyInkDelta(pkt.delta);
            EmitAck(pkt.seq, pkt.delta.op ?? "stream");
            return;
        }
        if (pkt.type == "hud") {
            EmitAck(pkt.seq, "hud");
            return;
        }
        EmitAck(pkt.seq, pkt.type ?? "noop");
    }

    void EmitAck(int seq, string op) {
        try {
            Console.Out.WriteLine(Audit.Codec.Serialize(new {
                status = "ok", seq, op, affinity = currentAffinity,
                hwnd = Handle.ToInt64(), rect = new { destRect.X, destRect.Y, destRect.Width, destRect.Height }, dpr
            }));
            Console.Out.Flush();
        } catch { }
    }

    void SyncAnimations(Frame f, double now) {
        if (f.items == null) return;
        var seenPointers = new HashSet<string>();
        var seenRipples = new HashSet<string>();
        var seenRects = new HashSet<string>();
        var seenInks = new HashSet<string>();
        foreach (var m in f.items) {
            if (m.ink != null && m.ink.Length > 0) {
                seenInks.Add(m.id);
                var first = m.ink[0].Length > 0 ? m.ink[0][0] : null;
                string sig = m.kind + ":" + m.ink.Length + ":" + m.ink[m.ink.Length - 1].Length +
                    (first == null ? "" : String.Format(CultureInfo.InvariantCulture, ":{0:0.0},{1:0.0}", first.x, first.y));
                InkAnim ia;
                if (!inks.TryGetValue(m.id, out ia) || ia.Signature != sig) {
                    double start = Math.Max(now, inkQueueEnd);
                    float dur = Ink.InkDuration(m);
                    inks[m.id] = new InkAnim { StartT = start, Duration = dur, Signature = sig };
                    inkQueueEnd = start + dur + 0.12;
                }
            }
            if (m.kind == "pointer") {
                seenPointers.Add(m.id);
                PointerAnim pa;
                if (!pointers.TryGetValue(m.id, out pa)) {
                    pa = new PointerAnim();
                    pointers[m.id] = pa;
                }
                bool isInstant = m.motion != null && m.motion.kind == "instant";
                bool isLog = m.motion != null && m.motion.kind == "logarithmic";
                string preset = m.speed_preset ?? (m.motion != null ? m.motion.preset : null) ?? "balanced";
                if (!pa.HasInit || isInstant || preset == "fast") {
                    pa.StartX = pa.EndX = pa.CurX = m.position.X;
                    pa.StartY = pa.EndY = pa.CurY = m.position.Y;
                    pa.StartT = now; pa.Dur = 0; pa.IsLogarithmic = isLog;
                    pa.Spring.SetImmediate(m.position.X, m.position.Y, now);
                    pa.HasInit = true;
                } else {
                    double dx = m.position.X - pa.CurX, dy = m.position.Y - pa.CurY;
                    double dist = Math.Sqrt(dx * dx + dy * dy);
                    if (dist > 0.5) {
                        if (isLog) {
                            pa.StartX = pa.CurX; pa.StartY = pa.CurY;
                            pa.EndX = m.position.X; pa.EndY = m.position.Y;
                            pa.StartT = now;
                            pa.Dur = LogarithmicDuration(dist, preset);
                            pa.IsLogarithmic = true;
                        } else {
                            pa.IsLogarithmic = false;
                            pa.Spring.Retarget(m.position.X, m.position.Y, now, false);
                        }
                    }
                }
                bool wantPress = m.state == "press" || m.state == "drag";
                if (wantPress && !pa.Pressed) { pa.Pressed = true; pa.PressStart = now; }
                else if (!wantPress && pa.Pressed) { pa.Pressed = false; pa.ReleaseStart = now; }
                pa.Trail = m.trail.HasValue ? m.trail.Value : true;
                pa.Smear = m.smear.HasValue ? m.smear.Value : true;
            } else if (m.kind == "ripple") {
                seenRipples.Add(m.id);
                RippleAnim ra;
                if (!ripples.TryGetValue(m.id, out ra) || Math.Abs(ra.X - m.center.X) > 1 || Math.Abs(ra.Y - m.center.Y) > 1) {
                    ripples[m.id] = new RippleAnim {
                        StartT = now, X = m.center.X, Y = m.center.Y,
                        Radius = m.radius > 0 ? m.radius : 28f * f.scale,
                        DurationSec = Math.Max(0.25f, (m.duration_ms > 0 ? m.duration_ms : 550) / 1000f)
                    };
                }
            } else if (m.kind == "platter" || m.kind == "rect") {
                seenRects.Add(m.id);
                bool instant = m.motion != null && m.motion.kind == "instant";
                RectAnim ra;
                if (!rects.TryGetValue(m.id, out ra)) {
                    ra = new RectAnim();
                    // If a platter has a ghost obstacle box, start from the desired (colliding) box so it visibly springs clear!
                    if (m.kind == "platter" && currentGhosts != null && currentGhosts.Length > 0 && !instant) {
                        var g = currentGhosts[0];
                        ra.Pos.SetImmediate(g.x, g.y, now);
                        ra.Size.SetImmediate(m.bounds.Width, m.bounds.Height, now);
                        ra.Pos.Retarget(m.bounds.X, m.bounds.Y, now, false);
                    } else {
                        ra.Pos.SetImmediate(m.bounds.X, m.bounds.Y, now);
                        ra.Size.SetImmediate(m.bounds.Width, m.bounds.Height, now);
                    }
                    rects[m.id] = ra;
                } else {
                    ra.Pos.Retarget(m.bounds.X, m.bounds.Y, now, instant);
                    ra.Size.Retarget(m.bounds.Width, m.bounds.Height, now, instant);
                }
            } else if (m.kind == "brush" && m.dabs != null && m.dabs.Length > 0) {
                BrushAnim ba;
                if (!brushes.TryGetValue(m.id, out ba) || ba.Count != m.dabs.Length)
                    brushes[m.id] = new BrushAnim { StartT = now, Count = m.dabs.Length };
            } else if (m.kind == "arc") {
                if (!arcs.ContainsKey(m.id))
                    arcs[m.id] = new ArcAnim { StartT = now, PrevEnd = m.start_degrees };
            } else if (m.kind == "gesture") {
                if (!gestureStarts.ContainsKey(m.id)) gestureStarts[m.id] = now;
            }
        }
        // Prune removed ripples so re-creating them later triggers a fresh TapBurst.
        var rmRipples = new List<string>();
        foreach (var k in ripples.Keys) if (!seenRipples.Contains(k)) rmRipples.Add(k);
        foreach (var k in rmRipples) ripples.Remove(k);
        var rmRects = new List<string>();
        foreach (var k in rects.Keys) if (!seenRects.Contains(k)) rmRects.Add(k);
        foreach (var k in rmRects) rects.Remove(k);
        var rmInks = new List<string>();
        foreach (var k in inks.Keys) if (!seenInks.Contains(k)) rmInks.Add(k);
        foreach (var k in rmInks) inks.Remove(k);
        if (inkQueueEnd < now) inkQueueEnd = now;
    }

    PointF MapInk(PointF p) { return new PointF(p.X * dpr, p.Y * dpr); }

    void CommitInk(Rectangle rect, bool restore) {
        rect.Intersect(new Rectangle(Point.Empty, inkLayer.Size));
        if (rect.IsEmpty) return;
        var data = inkLayer.LockBits(new Rectangle(Point.Empty, inkLayer.Size),
            restore ? ImageLockMode.WriteOnly : ImageLockMode.ReadOnly, PixelFormat.Format32bppPArgb);
        try {
            for (int y = rect.Top; y < rect.Bottom; y++) {
                int off = 4 * (y * inkLayer.Width + rect.Left);
                if (restore) System.Runtime.InteropServices.Marshal.Copy(inkCommitted, off, data.Scan0 + off, rect.Width * 4);
                else System.Runtime.InteropServices.Marshal.Copy(data.Scan0 + off, inkCommitted, off, rect.Width * 4);
            }
        } finally { inkLayer.UnlockBits(data); }
    }

    static void ExpandRect(ref Rectangle r, PointF p, int m) {
        var part = new Rectangle((int)Math.Floor(p.X) - m, (int)Math.Floor(p.Y) - m, m * 2 + 2, m * 2 + 2);
        r = r.IsEmpty ? part : Rectangle.Union(r, part);
    }

    void ApplyInkDelta(LiveDelta d) {
        if (d.op == "open") return;
        if (d.op != "cancel" && d.op != "interrupt") inkLayerUsed = true;
        if (d.op == "clear") {
            inkTyping.Reset();
            inkSelection = null;
            inkOldBoard = Rectangle.Empty;
            inkAffected = Rectangle.Empty;
            liveStroke.Clear();
            Array.Clear(inkCommitted, 0, inkCommitted.Length);
            using (var g = Graphics.FromImage(inkLayer)) g.Clear(Color.Transparent);
            inkLayerUsed = false;
            return;
        }
        if (d.op == "cancel" || d.op == "interrupt") {
            CommitInk(inkAffected, true);
            inkAffected = Rectangle.Empty;
            liveStroke.Clear();
            return;
        }
        if (d.op == "end") {
            CommitInk(inkAffected, false);
            inkAffected = Rectangle.Empty;
            liveStroke.Clear();
            return;
        }
        if (d.op == "panel" || d.op == "reply" || d.op == "resize") {
            inkSelection = d.selection;
            if (d.op != "resize") {
                inkTotal = 0;
                foreach (var run in inkSelection.lines) inkTotal += StringInfo.ParseCombiningCharacters(run.text).Length;
                inkShown = inkSelection.interval_ms == 0 || inkSelection.instant ? inkTotal : 0;
                if (inkShown < inkTotal) inkTyping.Restart();
            }
            RasterInkSelection();
            return;
        }
        if (d.op == "write") {
            using (var path = new GraphicsPath()) {
                LetteringPath.Build(path, d.text, true);
                var b = path.GetBounds();
                if (b.IsEmpty) return;
                var p = MapInk(d.position);
                float em = d.font_size * dpr / 128f;
                using (var m = new Matrix(em, 0, 0, em, p.X - em * b.X, p.Y - em * b.Y)) path.Transform(m);
                var bounds = path.GetBounds();
                var dirty = Rectangle.FromLTRB((int)Math.Floor(bounds.Left) - 2, (int)Math.Floor(bounds.Top) - 2,
                    (int)Math.Ceiling(bounds.Right) + 2, (int)Math.Ceiling(bounds.Bottom) + 2);
                using (var g = Graphics.FromImage(inkLayer))
                using (var brush = new SolidBrush(Ink.ColorOf(d.color))) {
                    g.SmoothingMode = SmoothingMode.AntiAlias;
                    g.FillPath(brush, path);
                }
                CommitInk(dirty, false);
            }
            return;
        }
        if (d.op == "paint" && d.strokes != null) {
            Rectangle dirty = Rectangle.Empty;
            using (var g = Graphics.FromImage(inkLayer))
            using (var pen = new Pen(Color.White))
            using (var dot = new SolidBrush(Color.White)) {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                pen.StartCap = pen.EndCap = LineCap.Round;
                foreach (var st in d.strokes) {
                    var a = MapInk(st.from); var b = MapInk(st.to);
                    float sz = st.width * dpr;
                    int mg = 3 + (int)Math.Ceiling(sz / 2);
                    ExpandRect(ref dirty, a, mg); ExpandRect(ref dirty, b, mg);
                    pen.Color = Ink.ColorOf(st.color); pen.Width = sz;
                    if (a == b) { dot.Color = pen.Color; g.FillEllipse(dot, a.X - sz / 2, a.Y - sz / 2, sz, sz); }
                    else g.DrawLine(pen, a, b);
                }
            }
            CommitInk(dirty, false);
            return;
        }
        if (d.op == "begin") {
            inkTool = d.tool ?? "pen";
            inkColor = Ink.ColorOf(d.color, inkTool == "marker_bg" ? 0.38 : 1.0);
            inkWidth = d.width * dpr;
            liveStroke.Clear();
        }
        // Pressure strokes: redraw the whole live outline over the committed pixels
        // so the new tail joins the earlier samples without seams.
        if ((d.op == "begin" || d.op == "append") && d.ink != null && d.ink.Length > 0) {
            foreach (var s in d.ink) liveStroke.Add(new InkPt { x = s.x * dpr, y = s.y * dpr, w = s.w * dpr, t = s.t });
            if (!inkAffected.IsEmpty) CommitInk(inkAffected, true);
            RectangleF drawn;
            using (var g = Graphics.FromImage(inkLayer))
            using (var brush = new SolidBrush(inkTool == "eraser" ? Color.FromArgb(0, 0, 0, 0) : inkColor)) {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                if (inkTool == "eraser") g.CompositingMode = CompositingMode.SourceCopy;
                drawn = Ink.FillOutline(g, liveStroke, brush);
            }
            var dirty = Rectangle.FromLTRB((int)Math.Floor(drawn.Left) - 2, (int)Math.Floor(drawn.Top) - 2,
                (int)Math.Ceiling(drawn.Right) + 2, (int)Math.Ceiling(drawn.Bottom) + 2);
            inkAffected = inkAffected.IsEmpty ? dirty : Rectangle.Union(inkAffected, dirty);
            return;
        }
        if (d.op == "begin" || d.op == "append") {
            Rectangle dirty = Rectangle.Empty;
            int radius = (int)Math.Ceiling(inkWidth / 2) + 4;
            using (var g = Graphics.FromImage(inkLayer))
            using (var pen = new Pen(inkTool == "eraser" ? Color.FromArgb(0, 0, 0, 0) : inkColor, inkWidth)) {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                if (inkTool == "eraser") g.CompositingMode = CompositingMode.SourceCopy;
                pen.StartCap = pen.EndCap = LineCap.Round;
                if (d.dabs != null && d.dabs.Length > 0) {
                    foreach (var dab in d.dabs) {
                        var pt = MapInk(new PointF(dab.x, dab.y));
                        float r = Math.Max(0.6f, dab.radius * dpr);
                        ExpandRect(ref dirty, pt, (int)Math.Ceiling(r) + 3);
                        var c = inkTool == "eraser"
                            ? Color.FromArgb(0, 0, 0, 0)
                            : Color.FromArgb((int)Math.Round(inkColor.A * Math.Max(0, Math.Min(1, dab.opacity))),
                                inkColor.R, inkColor.G, inkColor.B);
                        using (var dot = new SolidBrush(c)) g.FillEllipse(dot, pt.X - r, pt.Y - r, 2 * r, 2 * r);
                    }
                } else {
                    if (d.op == "begin" && d.points != null && d.points.Length > 0) {
                        var p = MapInk(d.points[0]);
                        ExpandRect(ref dirty, p, radius);
                        using (var br = new SolidBrush(inkTool == "eraser" ? Color.FromArgb(0, 0, 0, 0) : inkColor))
                            g.FillEllipse(br, p.X - inkWidth / 2, p.Y - inkWidth / 2, inkWidth, inkWidth);
                    }
                    if (d.cubics != null) {
                        foreach (var c in d.cubics) {
                            var a = MapInk(c[0]); var c1 = MapInk(c[1]); var c2 = MapInk(c[2]); var b = MapInk(c[3]);
                            ExpandRect(ref dirty, a, radius); ExpandRect(ref dirty, c1, radius);
                            ExpandRect(ref dirty, c2, radius); ExpandRect(ref dirty, b, radius);
                            g.DrawBezier(pen, a, c1, c2, b);
                        }
                    }
                }
            }
            inkAffected = inkAffected.IsEmpty ? dirty : Rectangle.Union(inkAffected, dirty);
        }
    }

    void RasterInkSelection() {
        if (inkSelection == null) return;
        var sel = inkSelection;
        bool hand = sel.interval_ms == 0;
        int budget = inkShown;
        var rect = new RectangleF(MapInk(sel.bounds.Location),
            new SizeF(sel.bounds.Width * dpr, sel.bounds.Height * dpr));
        var dirty = Rectangle.FromLTRB((int)Math.Floor(rect.Left) - 3, (int)Math.Floor(rect.Top) - 3,
            (int)Math.Ceiling(rect.Right) + 3, (int)Math.Ceiling(rect.Bottom) + 3);
        dirty.Intersect(new Rectangle(Point.Empty, inkLayer.Size));
        if (!inkOldBoard.IsEmpty) CommitInk(inkOldBoard, true);
        using (var g = Graphics.FromImage(inkLayer))
        using (var plate = Ink.Plate(rect, sel.radius * dpr))
        using (var fill = new SolidBrush(Ink.ColorOf(sel.background, 0.94)))
        using (var edge = new Pen(Ink.ColorOf(sel.border), Math.Max(1.5f, 2 * sel.factor * dpr))) {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.FillPath(fill, plate);
            g.SetClip(plate);
            g.DrawPath(edge, plate);
            foreach (var line in sel.lines) {
                using (var path = new GraphicsPath())
                using (var brush = new SolidBrush(Ink.ColorOf(line.color))) {
                    LetteringPath.Build(path, line.text, hand);
                    int[] breaks = StringInfo.ParseCombiningCharacters(line.text);
                    int available = Math.Min(budget, breaks.Length);
                    budget -= available;
                    var b = path.GetBounds();
                    var loc = MapInk(line.position);
                    float scale = line.font_size * dpr / 128f;
                    using (var m = new Matrix(scale, 0, 0, scale, loc.X - b.X * scale, loc.Y - b.Y * scale)) path.Transform(m);
                    if (available == breaks.Length) g.FillPath(brush, path);
                    else if (available > 0) {
                        path.Reset();
                        LetteringPath.Build(path, line.text.Substring(0, breaks[available]), hand);
                        if (path.PointCount > 0) {
                            using (var pm = new Matrix(scale, 0, 0, scale, loc.X - b.X * scale, loc.Y - b.Y * scale)) path.Transform(pm);
                            g.FillPath(brush, path);
                        }
                    }
                }
            }
        }
        inkOldBoard = dirty;
    }

    bool HasActiveAnimation(double now) {
        if (inkTyping.IsRunning) return true;
        foreach (var ia in inks.Values) if (now - ia.StartT <= ia.Duration + 0.05) return true;
        if (gestureStarts.Count > 0 && currentFrame != null && currentFrame.items != null) {
            foreach (var m in currentFrame.items) if (m.kind == "gesture" && m.animated) return true;
        }
        foreach (var pa in pointers.Values) {
            if (pa.IsLogarithmic && pa.Dur > 0 && now - pa.StartT <= pa.Dur + 0.28) return true;
            if (!pa.IsLogarithmic && pa.Spring.Active && now - pa.Spring.T0 <= 0.68) return true;
            if (pa.Pressed && now - pa.PressStart <= 0.08) return true;
            if (!pa.Pressed && pa.ReleaseStart > 0 && now - pa.ReleaseStart <= 0.24) return true;
            if (pa.TrailPts.Count > 1) return true;
        }
        foreach (var ra in ripples.Values) if (now - ra.StartT <= ra.DurationSec + 0.05) return true;
        foreach (var ra in rects.Values) {
            if (ra.Pos.Active && now - ra.Pos.T0 <= 0.68) return true;
            if (ra.Size.Active && now - ra.Size.T0 <= 0.68) return true;
        }
        foreach (var ba in brushes.Values) if (now - ba.StartT <= 1.15) return true;
        foreach (var aa in arcs.Values) if (now - aa.StartT <= 0.60) return true;
        return false;
    }

    void RenderTick() {
        lock (renderLock) {
            try {
                RenderTickCore();
            } catch (Exception ex) {
                Console.Error.WriteLine("RENDER_ERR: " + ex.GetType().FullName + ": " + ex.Message + "\n" + ex.StackTrace);
                Console.Error.Flush();
                Audit.Write("render_tick_error", ex.ToString());
            }
        }
    }

    void RenderTickCore() {
        if (stopped || quitting) return;
        double now = clockWatch.Elapsed.TotalSeconds;
        if (now >= maxSeconds) { quitting = true; Application.ExitThread(); return; }
        ScenePacket pkt;
        while (queue.TryTake(out pkt)) {
            ApplyPacket(pkt);
            if (quitting) return;
        }
        if (inkTyping.IsRunning && inkSelection != null && inkSelection.interval_ms > 0) {
            int next = Math.Min(inkTotal, (int)(inkTyping.ElapsedMilliseconds / inkSelection.interval_ms));
            if (next != inkShown) {
                inkShown = next;
                RasterInkSelection();
                dirty = true;
                if (inkShown >= inkTotal) inkTyping.Stop();
            }
        }
        bool animating = HasActiveAnimation(now);
        if (!dirty && !animating) return;
        if (!dirty && (now - lastRenderTime) < 0.014) return;
        dirty = false;
        lastRenderTime = now;
        long tickStart = Stopwatch.GetTimestamp();
        EnsureWindow();
        using (var g = Graphics.FromImage(surface.Bitmap)) {
            g.Clear(Color.Transparent);
            g.PageUnit = GraphicsUnit.Pixel;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            // Layer 1: GuideKit declarative agent-mark frame with live Skydive physics
            if (currentFrame != null && currentFrame.items != null && currentFrame.items.Length > 0) {
                var saved = g.Save();
                using (var map = new Matrix(dpr, 0, 0, dpr, 0, 0)) g.Transform = map;
                DrawAnimatedFrame(g, currentFrame, now);
                g.Restore(saved);
            }

            // Layer 2: Live incremental guidekit stream ink surface
            if (inkLayerUsed) g.DrawImageUnscaled(inkLayer, 0, 0);

            // Layer 3: Compact live telemetry HUD pill (optional)
            if (showHud && currentHud != null) {
                var savedHud = g.Save();
                using (var map = new Matrix(dpr, 0, 0, dpr, 0, 0)) g.Transform = map;
                DrawHud(g, currentHud);
                g.Restore(savedHud);
            }
        }
        surface.Upload(Handle, destRect.Location);
        if (mirror != null) mirror.Publish(surface.Bits, false);
        profileMs += (Stopwatch.GetTimestamp() - tickStart) * 1000.0 / Stopwatch.Frequency;
        if (++profileFrames == 120) {
            Audit.Write("render_profile", new { frames = profileFrames, avg_ms = Math.Round(profileMs / profileFrames, 2) });
            profileFrames = 0;
            profileMs = 0;
        }
    }

    int profileFrames;
    double profileMs;

    void DrawAnimatedFrame(Graphics g, Frame f, double now) {
        // Draw dashed obstacle-avoidance ghost boxes first (above spotlight, below platters)
        bool drewGhosts = false;
        foreach (var m in f.items) {
            if (m.kind == "spotlight") { Ink.Draw(g, m, f); continue; }
            if (!drewGhosts && currentGhosts != null) {
                drewGhosts = true;
                foreach (var gb in currentGhosts) DrawGhostBox(g, gb, f.scale);
            }
            InkAnim ia;
            if (m.ink != null && m.ink.Length > 0 && inks.TryGetValue(m.id, out ia)) {
                Ink.DrawInk(g, m, f, now - ia.StartT);
                continue;
            }
            if (m.kind == "pointer") DrawAnimatedPointer(g, m, f, now);
            else if (m.kind == "ripple") DrawAnimatedRipple(g, m, f, now);
            else if (m.kind == "platter" || m.kind == "rect") DrawAnimatedRectOrPlatter(g, m, f, now);
            else if (m.kind == "brush" && m.dabs != null && m.dabs.Length > 0) DrawAnimatedBrush(g, m, f, now);
            else if (m.kind == "arc") DrawAnimatedArc(g, m, f, now);
            else if (m.kind == "gesture") DrawAnimatedGesture(g, m, f, now);
            else Ink.Draw(g, m, f);
        }
        if (!drewGhosts && currentGhosts != null)
            foreach (var gb in currentGhosts) DrawGhostBox(g, gb, f.scale);
    }

    void DrawGhostBox(Graphics g, GhostRect gb, float scale) {
        var r = new RectangleF(gb.x, gb.y, gb.width, gb.height);
        using (var path = Ink.Plate(r, 12f * scale))
        using (var fill = new SolidBrush(Color.FromArgb(24, 245, 158, 11)))
        using (var pen = new Pen(Color.FromArgb(190, 245, 158, 11), 1.5f * scale)) {
            pen.DashStyle = DashStyle.Dash;
            g.FillPath(fill, path);
            g.DrawPath(pen, path);
        }
        if (!String.IsNullOrEmpty(gb.label)) {
            using (var lf = Ink.Face(gb.label, false, 10.5f * scale))
            using (var br = new SolidBrush(Color.FromArgb(235, 251, 191, 36)))
                g.DrawString(gb.label, lf, br, r.Left + 8 * scale, r.Bottom - 16 * scale);
        }
    }

    void DrawAnimatedRectOrPlatter(Graphics g, Mark m, Frame f, double now) {
        RectAnim ra;
        if (!rects.TryGetValue(m.id, out ra)) { Ink.Draw(g, m, f); return; }
        double x, y, vx, vy, w, h, vw, vh;
        ra.Pos.Eval(now, out x, out y, out vx, out vy);
        ra.Size.Eval(now, out w, out h, out vw, out vh);
        var savedBounds = m.bounds;
        m.bounds = new RectangleF((float)x, (float)y, (float)w, (float)h);
        Ink.Draw(g, m, f);
        m.bounds = savedBounds;
    }

    void DrawAnimatedBrush(Graphics g, Mark m, Frame f, double now) {
        BrushAnim ba;
        int limit = m.dabs.Length;
        if (brushes.TryGetValue(m.id, out ba)) {
            double u = Math.Max(0, Math.Min(1.0, (now - ba.StartT) / 1.05));
            limit = Math.Max(1, (int)Math.Ceiling(m.dabs.Length * u));
        }
        string hex = m.stroke_color ?? f.tokens.accent;
        for (int i = 0; i < limit; i++) {
            var d = m.dabs[i];
            float a = Math.Max(0, Math.Min(1, m.opacity * d.opacity));
            if (a <= 0.002f || d.radius <= 0) continue;
            using (var dot = new SolidBrush(Ink.ColorOf(hex, a)))
                g.FillEllipse(dot, d.x - d.radius, d.y - d.radius, 2 * d.radius, 2 * d.radius);
        }
    }

    void DrawAnimatedArc(Graphics g, Mark m, Frame f, double now) {
        ArcAnim aa;
        float endDeg = m.end_degrees;
        if (arcs.TryGetValue(m.id, out aa)) {
            double u = CriticalEase((now - aa.StartT) / 0.55);
            endDeg = (float)(m.start_degrees + (m.end_degrees - m.start_degrees) * u);
        }
        var saved = m.end_degrees;
        m.end_degrees = endDeg;
        Ink.Draw(g, m, f);
        m.end_degrees = saved;
    }

    void DrawAnimatedGesture(Graphics g, Mark m, Frame f, double now) {
        double st;
        if (!gestureStarts.TryGetValue(m.id, out st) || !m.animated) { Ink.Draw(g, m, f); return; }
        double dur = Math.Max(0.4, (m.duration_ms > 0 ? m.duration_ms : 900) / 1000.0);
        double u = ((now - st) % (dur + 0.35)) / dur;
        double e = Smoothstep(Math.Min(1.0, u));
        var saved = m.ghost_pointer;
        m.ghost_pointer = new GhostPoint {
            x = (float)(m.from.X + (m.to.X - m.from.X) * e),
            y = (float)(m.from.Y + (m.to.Y - m.from.Y) * e)
        };
        Ink.Draw(g, m, f);
        m.ghost_pointer = saved;
    }

    void DrawAnimatedRipple(Graphics g, Mark m, Frame f, double now) {
        RippleAnim ra;
        if (!ripples.TryGetValue(m.id, out ra) || !m.animated) { Ink.Draw(g, m, f); return; }
        double u = Math.Max(0, Math.Min(1.0, (now - ra.StartT) / ra.DurationSec));
        double pop = SpringPop(u);
        double alpha = Math.Max(0, 1.0 - Smoothstep(Math.Max(0, (u - 0.35) / 0.65)));
        if (alpha <= 0.01) return;
        string col = m.color ?? f.tokens.accent;
        float rOuter = (float)(ra.Radius * (0.28 + 0.85 * pop));
        float rInner = (float)(ra.Radius * (0.14 + 0.52 * pop));
        using (var p1 = new Pen(Ink.ColorOf(col, 0.85 * alpha), m.stroke_width))
        using (var p2 = new Pen(Ink.ColorOf(col, 0.45 * alpha), Math.Max(1f, m.stroke_width * 0.65f))) {
            g.DrawEllipse(p1, m.center.X - rOuter, m.center.Y - rOuter, 2 * rOuter, 2 * rOuter);
            g.DrawEllipse(p2, m.center.X - rInner, m.center.Y - rInner, 2 * rInner, 2 * rInner);
        }
        // Skydive TapBurst: 10 radial spring-pop sparks
        int rays = 10;
        for (int i = 0; i < rays; i++) {
            double ang = i * (Math.PI * 2.0 / rays) - Math.PI / 2.0;
            float r0 = (float)(ra.Radius * (0.35 + 0.55 * pop));
            float r1 = (float)(r0 + (8.0 * f.scale) * (1.0 - 0.55 * u));
            using (var rp = new Pen(Ink.ColorOf(col, 0.92 * alpha), 2.1f * f.scale)) {
                rp.StartCap = rp.EndCap = LineCap.Round;
                g.DrawLine(rp,
                    m.center.X + (float)(Math.Cos(ang) * r0), m.center.Y + (float)(Math.Sin(ang) * r0),
                    m.center.X + (float)(Math.Cos(ang) * r1), m.center.Y + (float)(Math.Sin(ang) * r1));
            }
        }
    }

    void DrawAnimatedPointer(Graphics g, Mark m, Frame f, double now) {
        PointerAnim pa;
        if (!pointers.TryGetValue(m.id, out pa)) { Ink.Draw(g, m, f); return; }
        double px, py, vx = 0, vy = 0;
        if (pa.IsLogarithmic) {
            if (pa.Dur <= 0.001) {
                px = pa.EndX; py = pa.EndY;
            } else {
                double u = Math.Max(0, Math.Min(1.0, (now - pa.StartT) / pa.Dur));
                double e = CriticalEase(u);
                px = pa.StartX + (pa.EndX - pa.StartX) * e;
                py = pa.StartY + (pa.EndY - pa.StartY) * e;
                if (u < 0.995) {
                    double de = 49.0 * u * Math.Exp(-7.0 * u) / CriticalNorm;
                    vx = (pa.EndX - pa.StartX) * de / pa.Dur;
                    vy = (pa.EndY - pa.StartY) * de / pa.Dur;
                }
            }
        } else {
            pa.Spring.Eval(now, out px, out py, out vx, out vy);
        }
        pa.CurX = px; pa.CurY = py; pa.Vx = vx; pa.Vy = vy;

        // Record trail history (220 ms window)
        if (pa.Trail) {
            var cur = new PointF((float)px, (float)py);
            if (pa.TrailPts.Count == 0) {
                pa.TrailPts.Add(cur); pa.TrailTimes.Add(now);
            } else {
                var prev = pa.TrailPts[pa.TrailPts.Count - 1];
                if (Math.Abs(cur.X - prev.X) + Math.Abs(cur.Y - prev.Y) > 0.6f) {
                    pa.TrailPts.Add(cur); pa.TrailTimes.Add(now);
                }
            }
            while (pa.TrailTimes.Count > 0 && now - pa.TrailTimes[0] > 0.24) {
                pa.TrailPts.RemoveAt(0); pa.TrailTimes.RemoveAt(0);
            }
            if (pa.TrailPts.Count >= 2) {
                string col = m.color ?? f.tokens.ghost_pointer;
                for (int i = 1; i < pa.TrailPts.Count; i++) {
                    double age = now - pa.TrailTimes[i];
                    double a = Math.Max(0, 1.0 - age / 0.24);
                    float tFrac = (float)i / pa.TrailPts.Count;
                    float w = Math.Max(1.2f, 6.2f * f.scale * tFrac * (float)a);
                    using (var tp = new Pen(Ink.ColorOf(col, 0.52 * a * tFrac), w)) {
                        tp.StartCap = tp.EndCap = LineCap.Round;
                        g.DrawLine(tp, pa.TrailPts[i - 1], pa.TrailPts[i]);
                    }
                }
            }
        }

        // Exact Skydive press scale: 1.04 idle -> 0.91 pressed (50 ms press / 200 ms release)
        double pressAmt = pa.Pressed
            ? Smoothstep((now - pa.PressStart) / 0.05)
            : 1.0 - Smoothstep((now - pa.ReleaseStart) / 0.20);
        if (!pa.Pressed && pa.ReleaseStart == 0) pressAmt = 0;
        float cursorScale = f.scale * (float)((1.0 - 0.125 * pressAmt) * 1.04);

        // Velocity smear stretch (up to 13% along heading)
        double speed = Math.Sqrt(vx * vx + vy * vy);
        float stretch = pa.Smear ? (float)(1.0 + Math.Tanh(speed / 1200.0) * 0.13) : 1.0f;

        var saved = g.Save();
        g.TranslateTransform((float)px, (float)py);
        if (stretch > 1.005f && speed > 40) {
            float heading = (float)(Math.Atan2(vy, vx) * 180.0 / Math.PI);
            g.RotateTransform(heading);
            g.ScaleTransform(stretch, 1.0f / (float)Math.Sqrt(stretch));
            g.RotateTransform(-heading);
        }
        g.RotateTransform(m.angle);
        g.ScaleTransform(cursorScale, cursorScale);
        PointF[] arrow = {
            new PointF(0, 0), new PointF(0, 24), new PointF(6.5f, 18.5f),
            new PointF(11.5f, 28.5f), new PointF(16, 26.5f), new PointF(11, 16.5f), new PointF(19.5f, 16.5f)
        };
        using (var glow = new Pen(Ink.ColorOf(m.color ?? f.tokens.ghost_pointer, 0.35), 4.5f))
        using (var fill = new SolidBrush(Ink.ColorOf(m.color ?? f.tokens.ghost_pointer)))
        using (var edge = new Pen(Color.FromArgb(245, 11, 13, 18), 1.8f)) {
            glow.LineJoin = edge.LineJoin = LineJoin.Round;
            g.DrawPolygon(glow, arrow);
            g.FillPolygon(fill, arrow);
            g.DrawPolygon(edge, arrow);
        }
        g.Restore(saved);

        if (!String.IsNullOrEmpty(m.label)) {
            using (var lf = Ink.Face(m.label, false, 11.5f * f.scale))
            using (var fmt = (StringFormat)StringFormat.GenericTypographic.Clone()) {
                var sz = g.MeasureString(m.label, lf, new SizeF(240 * f.scale, 36 * f.scale), fmt);
                var pill = new RectangleF((float)px + 18 * f.scale, (float)py + 22 * f.scale,
                    sz.Width + 16 * f.scale, sz.Height + 8 * f.scale);
                using (var p = Ink.Plate(pill, pill.Height / 2))
                using (var bg = new SolidBrush(Ink.ColorOf(m.color ?? f.tokens.ghost_pointer, 0.96)))
                using (var fg = new SolidBrush(Color.FromArgb(255, 11, 13, 18))) {
                    g.FillPath(bg, p);
                    g.DrawString(m.label, lf, fg, pill.Left + 8 * f.scale, pill.Top + 4 * f.scale, fmt);
                }
            }
        }
    }

    void DrawHud(Graphics g, HudPayload h) {
        float w = destRect.Width / dpr;
        float padX = 14f, padY = 9f;
        float cardW = Math.Min(396f, w * 0.34f);
        float cardH = String.IsNullOrEmpty(h.detail) ? 62f : 80f;
        var box = new RectangleF(70f, 84f, cardW, cardH);
        using (var path = Ink.Plate(box, 12f))
        using (var bg = new SolidBrush(Color.FromArgb(244, 15, 21, 33)))
        using (var rim = new Pen(h.is_error ? Color.FromArgb(235, 255, 69, 58) : Color.FromArgb(205, 96, 205, 255), 1.5f)) {
            g.FillPath(bg, path);
            g.DrawPath(rim, path);
        }
        using (var titleF = new Font("Segoe UI Semibold", 11.5f, FontStyle.Bold, GraphicsUnit.Pixel))
        using (var monoF = new Font("Consolas", 10.5f, FontStyle.Regular, GraphicsUnit.Pixel))
        using (var fmt = (StringFormat)StringFormat.GenericTypographic.Clone()) {
            fmt.Trimming = StringTrimming.EllipsisCharacter;
            var dotCol = h.is_error ? Color.FromArgb(255, 255, 69, 58) : Color.FromArgb(255, 52, 199, 89);
            using (var dot = new SolidBrush(dotCol))
                g.FillEllipse(dot, box.Left + padX, box.Top + padY + 3f, 7f, 7f);
            string head = String.Format("{0}  ·  {1}", h.phase ?? "GuideKit", h.tool ?? "");
            using (var hb = new SolidBrush(Color.FromArgb(245, 232, 244, 255)))
                g.DrawString(head, titleF, hb, new RectangleF(box.Left + padX + 12f, box.Top + padY, cardW - 2 * padX - 12f, 16f), fmt);
            string meta = String.Format("{0} | {1} | capture:{2}",
                h.space ?? "surface", h.frame_id ?? "-", h.capture ?? "include");
            using (var mb = new SolidBrush(Color.FromArgb(220, 96, 205, 255)))
                g.DrawString(meta, monoF, mb, new RectangleF(box.Left + padX, box.Top + padY + 18f, cardW - 2 * padX, 15f), fmt);
            using (var sb = new SolidBrush(h.is_error ? Color.FromArgb(255, 255, 138, 128) : Color.FromArgb(230, 209, 219, 232)))
                g.DrawString(h.summary ?? "", monoF, sb, new RectangleF(box.Left + padX, box.Top + padY + 35f, cardW - 2 * padX, 16f), fmt);
            if (!String.IsNullOrEmpty(h.detail)) {
                using (var db = new SolidBrush(Color.FromArgb(195, 156, 174, 196)))
                    g.DrawString(h.detail, monoF, db, new RectangleF(box.Left + padX, box.Top + padY + 52f, cardW - 2 * padX, 15f), fmt);
            }
        }
    }

    void ReadLoop() {
        var json = new JavaScriptSerializer { MaxJsonLength = 16777216 };
        try {
            string line;
            while (!stopped && (line = Console.In.ReadLine()) != null) {
                if (String.IsNullOrWhiteSpace(line)) continue;
                var pkt = json.Deserialize<ScenePacket>(line);
                if (pkt != null) queue.Add(pkt);
            }
        } catch (Exception ex) {
            Console.Error.WriteLine("READ_ERR: " + ex.GetType().FullName + ": " + ex.Message);
            Console.Error.Flush();
            Audit.Write("scene_pipe_error", ex.ToString());
        } finally {
            queue.Add(new ScenePacket { type = "quit" });
        }
    }

    MirrorRecorder mirror;

    internal static void Run(Screen screen, IntPtr targetHwnd, int seconds, bool showHud, string mirrorDir) {
        using (var ctx = new ApplicationContext())
        using (var host = new SceneDirector(screen, targetHwnd, seconds, showHud)) {
            if (!String.IsNullOrEmpty(mirrorDir)) {
                if (targetHwnd == IntPtr.Zero) throw new ArgumentException("--mirror needs --bind-window");
                Rectangle rect = host.ResolveTargetRect();
                host.mirror = new MirrorRecorder(targetHwnd, rect.Size, mirrorDir, 30);
            }
            host.Start();
            Application.Run(ctx);
        }
    }

    void Start() {
        EnsureWindow();
        tickTimer = new System.Windows.Forms.Timer { Interval = 16 };
        tickTimer.Tick += delegate { RenderTick(); };
        tickTimer.Start();
        readerThread = new Thread(ReadLoop) { IsBackground = true, Name = "GuideKit.ScenePipe" };
        readerThread.Start();
        EmitAck(0, "ready");
    }

    public void Dispose() {
        stopped = true;
        if (tickTimer != null) { tickTimer.Stop(); tickTimer.Dispose(); tickTimer = null; }
        if (mirror != null) { mirror.Dispose(); mirror = null; }
        IntPtr hwnd = Handle;
        if (hwnd != IntPtr.Zero) {
            try {
                if (affinityChanged) Native.SetWindowDisplayAffinity(hwnd, 0u);
            } finally {
                DestroyHandle();
            }
        }
        if (inkLayer != null) inkLayer.Dispose();
        if (surface != null) surface.Dispose();
    }
}
