using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Linq;
using System.Windows.Forms;

// A single live show frame supplies ordered, opaque round brushes. Advance
// by path length, including a pen lift between strokes. Never move the mouse.
internal sealed class Sketch : IDisposable {
    readonly FrameClock clock;
    readonly double speed;
    readonly Stopwatch watch=new Stopwatch();
    readonly Timing timing=new Timing();
    float previousDistance;
    readonly Native.Surface canvas;
    readonly Overlay ink;
    readonly Frame frame;
    readonly Rectangle box;
    readonly PointF origin;
    readonly float scale;
    readonly Point[] probes;
    readonly Action update;
    int index, next, updates;
    PointF[] path;
    float[] lengths;
    double start, duration, previousTick, delayed;
    PointF tip;
    bool disposed;
    internal bool Done { get { return index==frame.items.Length; } }
    internal string Progress { get { return String.Format("{0}/{1} 笔",Math.Min(index+1,frame.items.Length),frame.items.Length); } }

    internal Sketch(Screen display,Frame f,Overlay ink,Action<Exception> fail,Action update, bool fit,double speed,Point[] probes) {
        this.ink=ink; this.frame=f; this.update=update;
        this.probes=probes;
        this.speed=speed;
        if (f.items.Length==0 || f.items.Any(m=>m.kind!="brush" || m.segments.Length!=1 ||
                m.opacity!=1 || m.cap!="round" || m.join!="round" || Ink.ColorOf(m.stroke_color).A!=255))
            throw new ArgumentException("Sketch expects single-segment opaque round brushes");
        float dpr=f.device_pixel_ratio;
        var area=display.WorkingArea;
        if (fit) {
            // Only the built-in drawing fits the available area.
            var h=area.Height-224*dpr;
            if (h<=0 || f.clip.Width<=0 || f.clip.Height<=0) throw new ArgumentException("No drawing area");
            scale=Math.Min(area.Width*0.955f/f.clip.Width,h/f.clip.Height);
            int width=(int)Math.Floor(f.clip.Width*scale), height=(int)Math.Floor(f.clip.Height*scale);
            if (width<1 || height<1 || (long)width*height>16777216) throw new ArgumentException("Invalid sketch extent");
            box=new Rectangle(area.X+(area.Width-width)/2,area.Y+(area.Height-height)/2+(int)(26*dpr),width,height);
            origin=f.clip.Location;
        } else {
            box=Ink.Pixels(f.clip,display.Bounds,dpr);
            scale=dpr;
            origin=new PointF((box.Left-display.Bounds.Left)/scale,(box.Top-display.Bounds.Top)/scale);
        }
        canvas=new Native.Surface(box.Size);
        try {
            using (var g=Graphics.FromImage(canvas.Bitmap)) g.Clear(Color.Transparent);
            ink.Present(box,display,f.generation,delegate { canvas.Upload(ink.Handle,box.Location); });
            Audit.Write("sketch",new {strokes=f.items.Length,points=f.items.Sum(m=>m.segments[0].Length),scale,dpr,speed,fit});
            BeginStroke();
            clock=new FrameClock(delegate {
                try { Draw(); }
                catch (Exception ex) { Dispose(); fail(ex); }
            });
            watch.Start();
        } catch { Dispose(); throw; }
    }

    void BeginStroke() {
        previousDistance=0;
        var source=frame.items[index].segments[0];
        path=source;
        if (source.Length>2) {
            using (var p=new GraphicsPath()) {
                p.AddCurve(source,0.34f);
                p.Flatten(null,0.18f);
                path=p.PathPoints;
            }
        }
        lengths=new float[path.Length];
        for (int i=1;i<path.Length;i++) {
            float dx=path[i].X-path[i-1].X, dy=path[i].Y-path[i-1].Y;
            lengths[i]=lengths[i-1]+(float)Math.Sqrt(dx*dx+dy*dy);
        }
        tip=path[0]; next=1;
        // A short pen lift; spend more time drawing than waiting on details.
        previousTick=start=watch.Elapsed.TotalSeconds+(index==0 ? 0 : .044/speed);
        duration=Math.Max(.045,(.047+lengths.Last()/1140)/speed);
    }

    // After a long UI stall, extend the stroke rather than jumping straight
    // to its endpoint. Normal 30/60/120 Hz updates follow elapsed time.
    internal static double Stall(double delta) { return Math.Max(0,delta-1.0/30); }
    internal static float ProgressAt(double t) {
        if (t<=0) return 0;
        if (t>=1) return 1;
        return (float)(t-0.027*Math.Sin(Math.PI*2*t));
    }

    // A stroke's width at a given distance stays independent of its position
    // in the request, playback speed, and the number of display updates.
    internal static float WidthAt(float u) {
        return (float)(.95+.045*Math.Cos(u*Math.PI*2)-.30*Math.Pow(u,5));
    }

    void Draw() {
        double now=watch.Elapsed.TotalSeconds;
        if (now<start) return;
        double excess=Stall(now-previousTick);
        previousTick=now;
        start+=excess;
        delayed+=excess;
        double begin=Timing.Now();
        double t=(now-start)/duration;
        float length=lengths.Last();
        // Mild easing keeps long streets from surging at mid-stroke.
        float distance=length*ProgressAt(t);
        var mark=frame.items[index];
        float left=tip.X,right=tip.X,top=tip.Y,bottom=tip.Y;
        using (var g=Graphics.FromImage(canvas.Bitmap))
        using (var pen=new Pen(Ink.ColorOf(mark.stroke_color),mark.stroke_width)) {
            g.SmoothingMode=SmoothingMode.AntiAlias;
            g.ScaleTransform(scale,scale);
            g.TranslateTransform(-origin.X,-origin.Y);
            pen.StartCap=pen.EndCap=LineCap.Round;
            if (length==0) {
                float r=pen.Width/2;
                using (var dot=new SolidBrush(pen.Color)) g.FillEllipse(dot,tip.X-r,tip.Y-r,2*r,2*r);
            } else {
                // Keep all completed geometry stationary as the pen advances.
                while(next<path.Length) {
                    var a=path[next-1]; var b=path[next];
                    float d=lengths[next]-lengths[next-1];
                    if (d<=0) { next++; continue; }
                    bool full=t>=1 || lengths[next]<=distance;
                    float k=full ? 1 : Math.Max(0,(distance-lengths[next-1])/d);
                    var end=full ? b : new PointF(a.X+(b.X-a.X)*k,a.Y+(b.Y-a.Y)*k);
                    left=Math.Min(left,end.X); right=Math.Max(right,end.X);
                    top=Math.Min(top,end.Y); bottom=Math.Max(bottom,end.Y);
                    // Sample pressure by distance, independent of the number of UI callbacks.
                    float to=Math.Min(lengths[next],distance);
                    float from=Math.Max(lengths[next-1],previousDistance);
                    int parts=Math.Max(1,(int)Math.Ceiling((to-from)/4));
                    var initial=tip;
                    for(int j=1;j<=parts;j++) {
                        float ratio=j/(float)parts;
                        if (length>75) {
                            float u=(from+(to-from)*ratio)/length;
                            pen.Width=mark.stroke_width*WidthAt(u);
                        }
                        var part=j==parts?end:new PointF(initial.X+ratio*(end.X-initial.X),initial.Y+ratio*(end.Y-initial.Y));
                        if (tip!=part) g.DrawLine(pen,tip,part);
                        tip=part;
                    }
                    if (!full) break;
                    next++;
                }
            }
        }
        int margin=3+(int)Math.Ceiling(mark.stroke_width*scale*.5);
        var dirty=Rectangle.FromLTRB((int)Math.Floor((left-origin.X)*scale)-margin,
            (int)Math.Floor((top-origin.Y)*scale)-margin,(int)Math.Ceiling((right-origin.X)*scale)+margin,
            (int)Math.Ceiling((bottom-origin.Y)*scale)+margin);
        double rasterized=Timing.Now();
        canvas.Flush(ink.Handle,box.Location,dirty);
        timing.Add(index,begin,rasterized,Timing.Now(),distance-previousDistance);
        previousDistance=distance;
        updates++;
        if (t<1) return;
        index++;
        Audit.Write("stroke",new {index,mark.id,updates});
        if (Done) {
            clock.Dispose(); watch.Stop();
            timing.Finish(watch.Elapsed.TotalSeconds,canvas.Full?"dwm-full":"dwm-dirty",frame.generation,delayed);
            foreach (var p in probes) Overlay.CheckHit(canvas.Bitmap,box,p);
            Audit.Write("finished",new {index,updates,elapsed=watch.Elapsed.TotalSeconds});
        } else BeginStroke();
        update();
    }

    internal bool TogglePause() {
        timing.ResetInterval();
        if (watch.IsRunning) {
            clock.Pause(true); watch.Stop();
            Audit.Write("paused",new {index,updates});
            return true;
        }
        if (!Done) {
            watch.Start(); clock.Pause(false);
            Audit.Write("resumed",new {index,updates});
        }
        return false;
    }

    public void Dispose() {
        if (disposed) return;
        disposed=true;
        if (clock!=null) clock.Dispose();
        canvas.Dispose();
    }
}
