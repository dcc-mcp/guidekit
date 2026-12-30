using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

// Occlusion-proof demo evidence: composites the bound application window
// (PrintWindow PW_RENDERFULLCONTENT, read from the DWM redirection surface, so
// other windows on a shared desktop never leak into the footage) with the exact
// premultiplied pixels this overlay last presented. Frames are JPEG-encoded off
// the render thread and described by a StageCut encode-capture manifest.
internal sealed class MirrorRecorder : IDisposable {
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [StructLayout(LayoutKind.Sequential)]
    struct Header { public int size, width, height; public short planes, bits; public int compression, imageSize, xppm, yppm, used, important; }
    [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr dc, ref Header h, uint usage, out IntPtr bits, IntPtr section, uint offset);

    readonly IntPtr target;
    readonly int width, height, fps;
    readonly string folder;
    readonly byte[] overlay;
    readonly object overlayLock = new object();
    readonly Stopwatch clock = Stopwatch.StartNew();
    readonly BlockingCollection<Tuple<int, byte[]>> jobs = new BlockingCollection<Tuple<int, byte[]>>(48);
    readonly List<Thread> workers = new List<Thread>();
    readonly List<double> stamps = new List<double>();
    readonly Thread loop;
    volatile bool running = true;
    bool overlayEmpty = true;

    internal MirrorRecorder(IntPtr target, Size size, string folder, int fps) {
        this.target = target;
        width = size.Width;
        height = size.Height;
        this.fps = Math.Max(1, Math.Min(60, fps));
        this.folder = folder;
        overlay = new byte[4 * width * height];
        Directory.CreateDirectory(folder);
        var codec = ImageCodecInfo.GetImageEncoders().First(c => c.MimeType == "image/jpeg");
        for (int i = 0; i < 4; i++) {
            var t = new Thread(() => {
                using (var ep = new EncoderParameters(1)) {
                    ep.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, 93L);
                    foreach (var job in jobs.GetConsumingEnumerable()) {
                        var pin = GCHandle.Alloc(job.Item2, GCHandleType.Pinned);
                        try {
                            using (var bmp = new Bitmap(width, height, 4 * width, PixelFormat.Format32bppRgb, pin.AddrOfPinnedObject()))
                                bmp.Save(Path.Combine(folder, String.Format(CultureInfo.InvariantCulture, "frame-{0:D5}.jpg", job.Item1)), codec, ep);
                        } finally { pin.Free(); }
                    }
                }
            }) { IsBackground = true, Name = "GuideKit.MirrorEncode" };
            t.Start();
            workers.Add(t);
        }
        loop = new Thread(Run) { IsBackground = true, Name = "GuideKit.Mirror" };
        loop.Start();
    }

    // Called on the render thread right after UpdateLayeredWindow.
    internal void Publish(IntPtr premultiplied, bool empty) {
        lock (overlayLock) {
            overlayEmpty = empty;
            if (!empty) Marshal.Copy(premultiplied, overlay, 0, overlay.Length);
        }
    }

    void Run() {
        IntPtr dc = CreateCompatibleDC(IntPtr.Zero), bits;
        var h = new Header { size = 40, width = width, height = -height, planes = 1, bits = 32 };
        IntPtr dib = CreateDIBSection(dc, ref h, 0, out bits, IntPtr.Zero, 0);
        IntPtr old = SelectObject(dc, dib);
        var app = new byte[overlay.Length];
        double period = 1.0 / fps, next = 0;
        int index = 0;
        try {
            while (running) {
                double now = clock.Elapsed.TotalSeconds;
                if (now < next) { Thread.Sleep(Math.Max(0, (int)((next - now) * 1000) - 1)); continue; }
                next = Math.Max(next + period, now - period);
                double stamp = clock.Elapsed.TotalSeconds;
                if (!PrintWindow(target, dc, 2)) continue; // PW_RENDERFULLCONTENT
                Marshal.Copy(bits, app, 0, app.Length);
                var frame = new byte[app.Length];
                lock (overlayLock) Composite(app, overlayEmpty ? null : overlay, frame);
                lock (stamps) stamps.Add(stamp);
                jobs.Add(Tuple.Create(++index, frame));
            }
        } finally {
            SelectObject(dc, old);
            DeleteObject(dib);
            DeleteDC(dc);
        }
    }

    // Premultiplied "over": out = overlay + app * (1 - alpha).
    static void Composite(byte[] app, byte[] over, byte[] output) {
        if (over == null) { Buffer.BlockCopy(app, 0, output, 0, app.Length); return; }
        for (int i = 0; i < app.Length; i += 4) {
            int a = over[i + 3];
            if (a == 0) {
                output[i] = app[i]; output[i + 1] = app[i + 1]; output[i + 2] = app[i + 2];
            } else {
                int k = 255 - a;
                output[i] = (byte)Math.Min(255, over[i] + (app[i] * k + 127) / 255);
                output[i + 1] = (byte)Math.Min(255, over[i + 1] + (app[i + 1] * k + 127) / 255);
                output[i + 2] = (byte)Math.Min(255, over[i + 2] + (app[i + 2] * k + 127) / 255);
            }
            output[i + 3] = 255;
        }
    }

    public void Dispose() {
        running = false;
        loop.Join(2000);
        jobs.CompleteAdding();
        foreach (var t in workers) t.Join(20000);
        double stop = clock.Elapsed.TotalSeconds;
        var sb = new StringBuilder();
        sb.Append("{\n  \"version\": 1,\n");
        sb.AppendFormat(CultureInfo.InvariantCulture, "  \"viewport\": {{\"width\": {0}, \"height\": {1}, \"deviceScaleFactor\": 1}},\n", width, height);
        sb.AppendFormat(CultureInfo.InvariantCulture, "  \"startEpochSeconds\": 0,\n  \"stopEpochSeconds\": {0:0.0000},\n  \"pointer\": [],\n  \"frames\": [\n", stop);
        lock (stamps) {
            for (int i = 0; i < stamps.Count; i++)
                sb.AppendFormat(CultureInfo.InvariantCulture, "    {{\"epochSeconds\": {0:0.0000}, \"file\": \"frame-{1:D5}.jpg\"}}{2}\n",
                    stamps[i], i + 1, i + 1 < stamps.Count ? "," : "");
        }
        sb.Append("  ]\n}\n");
        File.WriteAllText(Path.Combine(folder, "manifest.json"), sb.ToString());
        Audit.Write("mirror_done", new { frames = stamps.Count, seconds = Math.Round(stop, 2), folder });
    }
}
