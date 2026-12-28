using System;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

// No input synthesis or desktop capture. Read the real CLI output, rasterize at
// multiple DPIs, and verify the native window lifecycle on the current display.
internal static class Verification {
    // Standalone second process for acceptance only. A plain WinForms
    // background has no access to the stroke stream, paths or overlay pixels.
    internal static void Paper(int owner) {
        using (var process=System.Diagnostics.Process.GetProcessById(owner))
        using (var paper=new Form())
        using (var timer=new Timer {Interval=200}) {
            if (process.ProcessName!="GuideKitOverlay") throw new ArgumentException("Missing stream host");
            paper.Text="GuideKit · Test paper";
            paper.FormBorderStyle=FormBorderStyle.None;
            paper.StartPosition=FormStartPosition.Manual;
            paper.Bounds=Screen.PrimaryScreen.WorkingArea;
            paper.BackColor=Color.White;
            paper.MouseDown+=delegate(object sender,MouseEventArgs e) {
                Audit.Write("paper_click",new {e.X,e.Y});
            };
            timer.Tick+=delegate { if (process.HasExited) paper.Close(); };
            timer.Start();
            Audit.Write("paper",new {owner});
            Application.Run(paper);
            Audit.Write("paper_closed",true);
        }
    }

    static void Check(bool condition, string message) {
        if (!condition) throw new InvalidOperationException(message);
    }

    // Use real Rust deltas and the same outline/raster code as LiveWindow,
    // but do not create a topmost HWND during the geometry regression suite.
    internal static void MeasureBoards() {
        var utf=new System.Text.UTF8Encoding(false);
        using (var input=new StreamReader(Console.OpenStandardInput(),utf))
        using (var output=new StreamWriter(Console.OpenStandardOutput(),utf)) {
            LiveCanvas canvas=null;
            try {
                string line;
                while((line=input.ReadLine())!=null) {
                    var d=Audit.Codec.Deserialize<LiveDelta>(line);
                    Check(d.status=="ok","invalid delta");
                    if(d.op=="open") {
                        if(canvas!=null) canvas.Dispose();
                        canvas=new LiveCanvas(Screen.PrimaryScreen,d.surface.clip,d.surface.device_pixel_ratio,null,true);
                    } else if(d.selection!=null) {
                        canvas.Apply(new System.Collections.Generic.List<LiveDelta>{d});
                        output.WriteLine(Audit.Codec.Serialize(canvas.Lettering));
                    } else if(d.op=="clear") {
                        canvas.Apply(new System.Collections.Generic.List<LiveDelta>{d});
                    }
                }
            } finally { if(canvas!=null) canvas.Dispose(); }
        }
    }

    internal static void Run() {
        int schedules=BatchChecks.VerifyOrder();
        BatchChecks.VerifyPointBudget();
        Audit.Write("verified_batches",new {schedules,point_limit=1024});
        Check(Sketch.ProgressAt(0)==0 && Sketch.ProgressAt(1)==1,"stroke endpoints");
        for(int i=1;i<=1000;i++) {
            float advance=Sketch.ProgressAt(i/1000.0)-Sketch.ProgressAt((i-1)/1000.0);
            Check(advance>0.00082 && advance<0.00118,"smooth forward progress");
            float pressure=Sketch.WidthAt(i/1000f);
            Check(pressure>0.68 && pressure<=1,"width envelope");
        }
        Check(Sketch.Stall(1.0/60)==0 && Math.Abs(.25-Sketch.Stall(.25)-1.0/30)<1e-8,"stall limit");
        Audit.Write("interpolation",new {steps=1000,stall_ms=250,max_advance_ms=1000.0/30});
        string sample=Path.Combine(Audit.Folder,"ink-demo.json");
        foreach (uint dpi in new uint[]{96,120,144,192}) {
            float k=dpi/96f;
            Frame f=new Session(sample,dpi).Send(false);
            var monitor=new Rectangle(-1920,120,1920,1080);
            var dest=Ink.Pixels(f.clip,monitor,k);
            Check(dest.X==-1920+24*k && dest.Y==120+24*k,"offset");
            using(var b=Ink.Raster(f,monitor,dest)) {
                int x=(int)(150*k)-dest.X+monitor.X;
                int y=(int)(176*k)-dest.Y+monitor.Y;
                Color pixel=b.GetPixel(x,y);
                Check(pixel.A==204 && pixel.R>250 && pixel.G>=205 && pixel.B==0,"marker RGBA");
                // Integrate antialiased edges within the isolated marker band.
                int radius=(int)Math.Ceiling(10*k)+3;
                double thickness=Enumerable.Range(y-radius,2*radius+1).Sum(i=>b.GetPixel(x,i).A)/204.0;
                Check(Math.Abs(thickness-20*k)<0.1,"stroke width "+thickness+" dpi "+dpi);
                Check(b.GetPixel(0,0).A==0,"transparent background");
                Audit.Write("raster",new {dpi,thickness,alpha=pixel.A,rect=dest.ToString()});
            }
        }
        Check(Ink.ColorOf("#3479AB80",0.5).A==64,"combined opacity");
        var box=Ink.Place(new PointF(94,30),"right",new SizeF(40,20),new RectangleF(0,0,100,100),4);
        Check(box.Right==90 && box.Top==20,"edge flip");
        var d=Screen.PrimaryScreen;
        var session=new Session(sample,Native.Dpi(d));
        var before=Native.GetForegroundWindow();
        using (var window=new Overlay(false)) {
            foreach (bool clear in new[]{false,true,false,true,false}) {
                var f=session.Send(clear);
                window.Paint(f,d,null);
                Check((window.Handle==IntPtr.Zero)==clear,"visibility");
                if(clear) {
                    window.Paint(session.Send(false,true),d,null);
                    Check(window.Handle==IntPtr.Zero,"resurrection");
                }
            }
            var live=window.Handle;
            var late=session.Send(true,delayed:true);
            window.Paint(late,d,null);
            Check(window.Handle==IntPtr.Zero && !Native.IsWindow(live),"late clear left ink");
            var duplicate=session.Send(false,repeat:true);
            window.Paint(duplicate,d,null);
            Check(duplicate.status=="stale" && window.Handle==IntPtr.Zero,"equal show restored ink");
            var fresh=session.Send(false);
            window.Paint(fresh,d,null);
            Check(fresh.generation==late.generation+1 && window.Handle!=IntPtr.Zero,"fresh show blocked");
            Audit.Write("generation_verified",new {late=late.generation,equal=duplicate.status,fresh=fresh.generation});
        }
        Check(before==Native.GetForegroundWindow(),"activation");
        Audit.Write("verified",true);
    }
}
