using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Json = System.Collections.Generic.Dictionary<string,object>;

internal static class Audit {
    internal static readonly string Folder = AppDomain.CurrentDomain.BaseDirectory;
    internal static readonly int Pid = Process.GetCurrentProcess().Id;
    internal static readonly JavaScriptSerializer Codec = new JavaScriptSerializer { MaxJsonLength=16777216 };
    internal static object Identity(Process p) {
        string path=p.MainModule.FileName;
        using(var file=File.OpenRead(path))
        using(var hash=System.Security.Cryptography.SHA256.Create()) {
            return new {pid=p.Id,created_utc=p.StartTime.ToUniversalTime().ToString("o"),path,
                sha256=BitConverter.ToString(hash.ComputeHash(file)).Replace("-","").ToLowerInvariant()};
        }
    }
    internal static void Write(string what, object data) {
        string line = Codec.Serialize(new { utc=DateTime.UtcNow.ToString("o"), pid=Pid, action=what, data=data });
        File.AppendAllText(Path.Combine(Folder,"overlay-"+Pid+".jsonl"),line+Environment.NewLine,new UTF8Encoding(false));
    }
}

// Local acceptance host. Use only the sibling GuideKit build, with JSON on stdin.
internal sealed class Session {
    readonly Json request;
    readonly string guide, step, surface;
    readonly uint dpi;
    ulong current;

    internal Session(string path, uint dpi) {
        if (new FileInfo(path).Length>1048576) throw new InvalidDataException("Request exceeds 1 MiB");
        request=Audit.Codec.Deserialize<Json>(File.ReadAllText(path,new UTF8Encoding(false,true)));
        if ((string)request["operation"]!="show" || request.ContainsKey("current_generation"))
            throw new InvalidDataException("Start with a fresh show request");
        var display=(Json)request["surface"];
        this.dpi=dpi;
        display["device_pixel_ratio"]=dpi/96.0;
        guide=(string)request["guide_id"];
        step=(string)request["step_id"];
        surface=(string)display["id"];
        current=Convert.ToUInt64(request["generation"]);
        if (current==0) throw new InvalidDataException("Start the session at generation 1 or later");
        --current;
    }

    internal Frame Send(bool clear, bool delayed=false, bool repeat=false) {
        var packet=new Json(request);
        ulong next=repeat ? current : delayed ? checked(current-1) :
            clear && current==ulong.MaxValue ? current : checked(current+1);
        bool stale=!clear && next<=current;
        ulong expected=Math.Max(current,next);
        if(clear && expected<ulong.MaxValue) ++expected;
        packet["generation"]=next;
        packet["current_generation"]=current;
        if (clear) {
            packet["operation"]="clear";
            packet["reason"]="takeover";
            packet.Remove("marks");
            packet.Remove("targets");
        }
        byte[] input=Encoding.UTF8.GetBytes(Audit.Codec.Serialize(packet));
        var info=new ProcessStartInfo(Path.Combine(Audit.Folder,"guidekit.exe"),"mark") {
            UseShellExecute=false, CreateNoWindow=true, RedirectStandardInput=true,
            RedirectStandardOutput=true, RedirectStandardError=true,
            StandardOutputEncoding=Encoding.UTF8, StandardErrorEncoding=Encoding.UTF8
        };
        var elapsed=Stopwatch.StartNew();
        using (var cli=Process.Start(info)) {
            var output=cli.StandardOutput.ReadToEndAsync();
            var error=cli.StandardError.ReadToEndAsync();
            try {
                using (var stream=cli.StandardInput.BaseStream) stream.Write(input,0,input.Length);
                if (!cli.WaitForExit(5000)) throw new TimeoutException("guidekit mark timed out");
                if (cli.ExitCode!=0) throw new InvalidDataException(error.Result.Trim());
                var frame=Audit.Codec.Deserialize<Frame>(output.Result);
                if (frame.protocol!="guidekit.agent-mark.v1" || !frame.input_passthrough ||
                    frame.surface_id!=surface || frame.guide_id!=guide || frame.step_id!=step ||
                    frame.device_pixel_ratio!=dpi/96f || frame.items==null ||
                    frame.operation!=(string)packet["operation"] ||
                    frame.status!=(stale?"stale":clear?"cleared":"rendered") ||
                    frame.generation!=expected || frame.cancel_reason!=(clear?"takeover":null) ||
                    ((stale||clear) && frame.items.Length!=0))
                    throw new InvalidDataException("Unexpected frame from guidekit mark");
                Audit.Write("mark",new {cli_pid=cli.Id, cli_ms=Math.Round(elapsed.Elapsed.TotalMilliseconds,3),
                    request=next, previous=current, frame.operation,
                    frame.status,frame.generation, frame.cancel_reason, frame.device_pixel_ratio,
                    count=frame.items.Length,kinds=frame.items.Select(m=>m.kind).Distinct().ToArray()});
                current=frame.generation;
                return frame;
            } finally {
                if (!cli.HasExited) cli.Kill();
            }
        }
    }
}

// A real top-level HWND. There are no child controls on the ink surface.
internal sealed class Overlay : NativeWindow, IDisposable {
    readonly bool exclude;
    uint prior;
    bool changed;
    internal Overlay(bool exclude) { this.exclude=exclude; }

    protected override void WndProc(ref Message m) {
        if (m.Msg==0x84) { m.Result=new IntPtr(-1); return; } // HTTRANSPARENT
        if (m.Msg==0x21) { m.Result=new IntPtr(3); return; } // MA_NOACTIVATE
        base.WndProc(ref m);
    }

    internal void Paint(Frame f, Screen screen, Point? testPoint) {
        if (f.status=="stale") return;
        if (f.status=="cleared" || f.items.Length==0) { Dispose(); return; }
        Rectangle rect=Ink.Pixels(f.clip,screen.Bounds,f.device_pixel_ratio);
        using (Bitmap pixels=Ink.Raster(f,screen.Bounds,rect)) {
            Present(rect,screen,f.generation,delegate { Native.Present(Handle,pixels,rect.Location); });
            if (testPoint.HasValue) CheckHit(pixels,rect,testPoint.Value);
        }
    }

    internal void Present(Rectangle rect, Screen screen, ulong generation, Action upload) {
        var fg=Native.GetForegroundWindow();
        const int flags=Native.Layered|Native.Through|Native.NoActivate|Native.Tool;
        if (Handle==IntPtr.Zero)
            CreateHandle(new CreateParams { Caption="GuideKit · Ink", Style=unchecked((int)0x80000000),
                ExStyle=flags, X=rect.X,Y=rect.Y,Width=rect.Width,Height=rect.Height });
        upload();
        Native.Require(Native.SetWindowPos(Handle,new IntPtr(-1),0,0,0,0,0x53),"Show without activation");
        int styles=Native.GetWindowLongW(Handle,-20);
        Native.Edges actual;
        Native.Require(Native.GetWindowRect(Handle,out actual),"GetWindowRect");
        uint windowDpi=Native.GetDpiForWindow(Handle);
        Rectangle readback=Rectangle.FromLTRB(actual.left,actual.top,actual.right,actual.bottom);
        if ((styles & (flags|8))!=(flags|8) || readback!=rect || !Native.IsWindowVisible(Handle)
                || windowDpi!=Native.Dpi(screen)) throw new InvalidOperationException("Window check failed");
        uint affinity;
        Native.Require(Native.GetWindowDisplayAffinity(Handle,out affinity),"GetWindowDisplayAffinity");
        if (exclude && !changed) {
            prior=affinity;
            Native.Require(Native.SetWindowDisplayAffinity(Handle,Native.Exclude),"Exclude test");
            changed=true;
            Native.Require(Native.GetWindowDisplayAffinity(Handle,out affinity),"Read exclusion");
        }
        if (affinity!=(exclude?Native.Exclude:0u)) throw new InvalidOperationException("Affinity mismatch");
        Audit.Write("visible",new {hwnd=Handle.ToInt64(),rect=rect.ToString(),dpi=windowDpi,affinity,
            flags=styles.ToString("X"),foreground_before=fg.ToInt64(),
            foreground_after=Native.GetForegroundWindow().ToInt64(),generation});
    }

    // Measure ink in our own back buffer only. Integrate the red-channel
    // deficit over white across a 33-pixel slice for visual comparisons.
    static double Band(Bitmap pixels,int x,int y,int dx,int dy) {
        double sum=0;
        for (int i=-16;i<=16;i++) {
            int a=x+i*dx, b=y+i*dy;
            if (a<0 || b<0 || a>=pixels.Width || b>=pixels.Height) continue;
            var c=pixels.GetPixel(a,b);
            sum+=c.A/255.0*(1-c.R/255.0);
        }
        return Math.Round(sum,3);
    }

    internal static void CheckHit(Bitmap pixels, Rectangle rect, Point p) {
        if (!rect.Contains(p)) throw new InvalidOperationException("Test point outside window");
        int x=p.X-rect.X, y=p.Y-rect.Y;
        var pixel=pixels.GetPixel(x,y);
        IntPtr hit=Native.WindowFromPoint(p);
        uint pid;
        Native.GetWindowThreadProcessId(hit,out pid);
        Audit.Write("hit",new {p.X,p.Y,alpha=pixel.A,red=pixel.R,green=pixel.G,blue=pixel.B,
            horizontal=Band(pixels,x,y,1,0),vertical=Band(pixels,x,y,0,1),
            recipient=hit.ToInt64(),recipient_pid=pid});
        if (hit==IntPtr.Zero || pid==Audit.Pid || pixel.A==0)
            throw new InvalidOperationException("No underlying recipient at painted test point");
    }

    public void Dispose() {
        IntPtr hwnd=Handle;
        if (hwnd==IntPtr.Zero) return;
        try {
            if (changed) {
                uint restored;
                Native.Require(Native.SetWindowDisplayAffinity(hwnd,prior),"Restore affinity");
                Native.Require(Native.GetWindowDisplayAffinity(hwnd,out restored),"Read restored affinity");
                Audit.Write("restored",new {prior,restored});
                if (prior!=restored) throw new InvalidOperationException("Affinity restore mismatch");
            }
        } finally {
            changed=false;
            DestroyHandle();
            bool gone=!Native.IsWindow(hwnd);
            Audit.Write("removed",new {hwnd=hwnd.ToInt64(),gone,completed_ms=Timing.Now()});
            if (!gone) throw new InvalidOperationException("Overlay HWND survived cleanup");
        }
    }
}
