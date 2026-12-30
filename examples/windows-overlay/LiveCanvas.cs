using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;
using System.Globalization;
using System.Diagnostics;

// Native sink for the portable Rust stream. No file, scene, replay clock,
// interpolation, input injection or desktop capture in this renderer.
internal sealed class LiveCanvas : IDisposable {
    readonly Screen screen;
    readonly Overlay overlay=new Overlay(false);
    readonly float ratio;
    readonly Rectangle box;
    readonly WindowBinding binding;
    readonly bool offscreen;
    Rectangle destination;
    readonly Native.Surface pixels;
    readonly byte[] committed;
    Rectangle affected;
    Rectangle oldBoard;
    Selection current;
    readonly Stopwatch typing=new Stopwatch();
    int shown,total;
    internal bool Typing { get { return typing.IsRunning; } }
    Color color;
    float width;
    string tool;
    internal long Strokes {get;private set;}
    internal int Runs {get;private set;}
    internal object Lettering {get;private set;}
    internal long Count {get;private set;}
    internal bool Active {get;private set;}
    internal bool Visible {get {return overlay.Handle!=IntPtr.Zero;}}
    // Verification inspects only the process-owned, never-presented DIB.
    internal int CountInkPixels() {
        if (!offscreen || Visible) throw new InvalidOperationException("Expected offscreen surface");
        var image=pixels.Bitmap;
        var region=new Rectangle(Point.Empty,image.Size);
        var data=image.LockBits(region,System.Drawing.Imaging.ImageLockMode.ReadOnly,image.PixelFormat);
        try {
            var row=new int[image.Width];
            int count=0;
            for(int y=0;y<image.Height;y++) {
                System.Runtime.InteropServices.Marshal.Copy(data.Scan0+y*data.Stride,row,0,row.Length);
                foreach(int argb in row) if ((argb & unchecked((int)0xff000000))!=0) ++count;
            }
            return count;
        } finally {image.UnlockBits(data);}
    }

    internal LiveCanvas(Screen screen,RectangleF clip,float ratio,WindowBinding binding,bool offscreen=false) {
        this.offscreen=offscreen;
        this.screen=screen;
        this.binding=binding;
        this.ratio=ratio;
        box=Ink.Pixels(clip,screen.Bounds,ratio);
        destination=box;
        committed=new byte[4*box.Width*box.Height];
        pixels=new Native.Surface(box.Size);
    }

    PointF Map(PointF p) {
        return new PointF(p.X*ratio+(screen.Bounds.Left-box.X),p.Y*ratio+(screen.Bounds.Top-box.Y));
    }

    internal bool Follow() {
        if(binding==null) return true;
        Point origin;
        if(!binding.Resolve(out origin)) {overlay.Dispose();return false;}
        var pos=new Point(origin.X+box.X-screen.Bounds.X,origin.Y+box.Y-screen.Bounds.Y);
        if(destination.Location!=pos) {
            destination.Location=pos;
            if(Visible) {
                Native.Require(Native.SetWindowPos(overlay.Handle,IntPtr.Zero,pos.X,pos.Y,
                    0,0,0x15),"Move ink without activation");
                Native.Edges actual;
                Native.Require(Native.GetWindowRect(overlay.Handle,out actual),"Read moved ink");
                Audit.Write("translated",new {hwnd=overlay.Handle.ToInt64(),pos.X,pos.Y,actual.left,actual.top});
            }
        }
        return true;
    }

    void Flush(Rectangle dirty,ulong seq) {
        if(offscreen) return;
        if (!Follow()) return;
        if (!Visible) {
            overlay.Present(destination,screen,seq,delegate { pixels.Upload(overlay.Handle,destination.Location); });
        } else if (!dirty.IsEmpty) pixels.Flush(overlay.Handle,destination.Location,dirty);
    }

    bool Write(LiveDelta d) {
        // Anchor the visible glyphs, avoiding differences in the ascender
        // metrics of CJK and Latin typefaces. Report real bounds to callers.
        using (var path=new GraphicsPath()) {
            string family=LetteringPath.Build(path,d.text,true);
            var b=path.GetBounds();
            if (b.IsEmpty) throw new ArgumentException("No drawable glyphs");
            var p=Map(d.position);
            float em=d.font_size*ratio/128;
            using(var m=new Matrix(em,0,0,em,p.X-em*b.X,p.Y-em*b.Y)) {
                path.Transform(m);
            }
            var bounds=path.GetBounds();
            var frame=new Rectangle(Point.Empty,box.Size);
            var dirty=Rectangle.FromLTRB((int)Math.Floor(bounds.Left)-2,(int)Math.Floor(bounds.Top)-2,
                (int)Math.Ceiling(bounds.Right)+2,(int)Math.Ceiling(bounds.Bottom)+2);
            Lettering=new {family,x=d.position.X,y=d.position.Y,
                width=bounds.Width/ratio,height=bounds.Height/ratio,
                clipped=!new RectangleF(0,0,box.Width,box.Height).Contains(bounds)};
            dirty.Intersect(frame);
            if (dirty.IsEmpty) return false;
            using (var g=Graphics.FromImage(pixels.Bitmap))
            using (var brush=new SolidBrush(Ink.ColorOf(d.color))) {
                g.SmoothingMode=SmoothingMode.AntiAlias;
                g.FillPath(brush,path);
            }
            pixels.Transfer(dirty,committed,false);
            Flush(dirty,d.seq.Value);
            Runs++;
            return true;
        }
    }

    bool Paint(LiveDelta d) {
        Rectangle dirty=Rectangle.Empty;
        using(var g=Graphics.FromImage(pixels.Bitmap))
        using(var pen=new Pen(Color.Black))
        using(var dot=new SolidBrush(Color.Black)) {
            g.SmoothingMode=SmoothingMode.AntiAlias;
            g.PageUnit=GraphicsUnit.Pixel;
            pen.StartCap=pen.EndCap=LineCap.Round;
            foreach(var stroke in d.strokes) {
                PointF a=Map(stroke.from), b=Map(stroke.to);
                float size=stroke.width*ratio;
                int margin=3+(int)Math.Ceiling(size/2);
                Expand(ref dirty,a,margin);
                Expand(ref dirty,b,margin);
                pen.Color=Ink.ColorOf(stroke.color);
                pen.Width=size;
                if (a==b) {
                    dot.Color=pen.Color;
                    g.FillEllipse(dot,a.X-size/2,a.Y-size/2,size,size);
                } else g.DrawLine(pen,a,b);
            }
        }
        dirty.Intersect(new Rectangle(Point.Empty,box.Size));
        pixels.Transfer(dirty,committed,false);
        Flush(dirty,d.seq.Value);
        Strokes+=d.strokes.Length;
        return true;
    }

    bool DrawSelection(LiveDelta d) {
        current=d.selection;
        if(d.op!="resize") {
            total=0;
            foreach(var run in current.lines) total+=StringInfo.ParseCombiningCharacters(run.text).Length;
            shown=current.interval_ms==0 || current.instant || offscreen ? total : 0;
            if(shown<total) typing.Restart();
        }
        RasterSelection(d.seq.Value);
        return true;
    }

    internal void Reveal(ulong seq) {
        if(!Typing) return;
        int next=Math.Min(total,(int)(typing.ElapsedMilliseconds/current.interval_ms));
        if (next==shown) return;
        shown=next;
        RasterSelection(seq);
        if (shown==1 || shown==total || shown==total/2)
            Audit.Write("reveal",new {seq,shown,total,elapsed_ms=typing.ElapsedMilliseconds});
        if(shown==total) typing.Stop();
    }

    void RasterSelection(ulong seq) {
        var sel=current;
        bool hand=sel.interval_ms==0;
        int budget=shown;
        var rect=new RectangleF(Map(sel.bounds.Location),
            new SizeF(sel.bounds.Width*ratio,sel.bounds.Height*ratio));
        var dirty=Rectangle.FromLTRB((int)Math.Floor(rect.Left)-2,(int)Math.Floor(rect.Top)-2,
            (int)Math.Ceiling(rect.Right)+2,(int)Math.Ceiling(rect.Bottom)+2);
        dirty.Intersect(new Rectangle(Point.Empty,box.Size));
        if(!oldBoard.IsEmpty) pixels.Transfer(oldBoard,committed,true);
        var lines=new List<object>();
        bool clipped=false;
        using(var g=Graphics.FromImage(pixels.Bitmap))
        using(var plate=Ink.Plate(rect,sel.radius*ratio))
        using(var fill=new SolidBrush(Ink.ColorOf(sel.background)))
        using(var edge=new Pen(Ink.ColorOf(sel.border),2*sel.factor*ratio)) {
            g.PageUnit=GraphicsUnit.Pixel;
            g.SmoothingMode=SmoothingMode.AntiAlias;
            g.FillPath(fill,plate);
            g.SetClip(plate);
            g.DrawPath(edge,plate);
            foreach (var line in sel.lines) {
                // Extract outlines at a fixed em. Apply the absolute scale
                // once to the vector geometry, never to an earlier bitmap.
                using(var path=new GraphicsPath())
                using(var brush=new SolidBrush(Ink.ColorOf(line.color))) {
                    string family=LetteringPath.Build(path,line.text,hand);
                    int[] breaks=StringInfo.ParseCombiningCharacters(line.text);
                    int available=Math.Min(budget,breaks.Length);
                    budget-=available;
                    var b=path.GetBounds();
                    var loc=Map(line.position);
                    float scale=line.font_size*ratio/128;
                    using(var m=new Matrix(scale,0,0,scale,loc.X-b.X*scale,loc.Y-b.Y*scale))
                      path.Transform(m);
                    var bounds=path.GetBounds();
                    clipped|=!rect.Contains(bounds);
                    lines.Add(new {family,x=loc.X,y=loc.Y,width=bounds.Width,height=bounds.Height});
                    if (available==breaks.Length) g.FillPath(brush,path);
                    else if(available>0) {
                        path.Reset();
                        LetteringPath.Build(path,line.text.Substring(0,breaks[available]),hand);
                        if(path.PointCount>0) {
                            using(var prefix=new Matrix(scale,0,0,scale,loc.X-b.X*scale,loc.Y-b.Y*scale))
                                path.Transform(prefix);
                            g.FillPath(brush,path);
                        }
                    }
                }
            }
        }
        Lettering=new {sel.factor,shown,total,x=rect.X,y=rect.Y,width=rect.Width,height=rect.Height,lines,clipped};
        var upload=oldBoard.IsEmpty ? dirty : Rectangle.Union(oldBoard,dirty);
        oldBoard=dirty;
        Runs=sel.lines.Length;
        Flush(upload,seq);
    }

    internal bool Apply(List<LiveDelta> batch) {
        var d=batch[0];
        Lettering=null;
        switch (d.op) {
            case "panel": case "reply": case "resize": return DrawSelection(d);
            case "write": return Write(d);
            case "paint": return Paint(d);
            case "clear":
                typing.Reset();
                current=null;
                overlay.Dispose();
                if(binding!=null) binding.Clear();
                Array.Clear(committed,0,committed.Length);
                using (var g=Graphics.FromImage(pixels.Bitmap)) g.Clear(Color.Transparent);
                Runs=0;
                Strokes=0;
                oldBoard=Rectangle.Empty;
                Count=0;
                Active=false;
                affected=Rectangle.Empty;
                return true;
            case "cancel":
            case "interrupt":
                pixels.Transfer(affected,committed,true);
                if (Strokes==0 && Runs==0) overlay.Dispose();
                else Flush(affected,d.seq.Value);
                Active=false;
                Count=0;
                affected=Rectangle.Empty;
                return true;
            case "end":
                pixels.Transfer(affected,committed,false);
                Strokes++;
                Active=false;
                Count=0;
                affected=Rectangle.Empty;
                return false;
            case "begin":
                Active=true;
                tool=d.tool;
                color=Ink.ColorOf(d.color,d.tool=="marker_bg" ? 0.36 : 1.0);
                width=d.width*ratio;
                break;
            case "append": break;
            default: throw new InvalidOperationException("Unknown ink event");
        }

        Rectangle dirty=Rectangle.Empty;
        int radius=(int)Math.Ceiling(width/2)+3;
        using(var g=Graphics.FromImage(pixels.Bitmap))
        using(var pen=new Pen(color,width)) {
            g.SmoothingMode=SmoothingMode.AntiAlias;
            g.PageUnit=GraphicsUnit.Pixel;
            if (tool=="eraser") g.CompositingMode=CompositingMode.SourceCopy;
            pen.StartCap=pen.EndCap=LineCap.Round;
            bool hasDabs=false;
            foreach(var packet in batch)
                if (packet.dabs!=null && packet.dabs.Length>0) { hasDabs=true; break; }
            if (hasDabs) {
                foreach(var packet in batch) {
                    if (packet.points!=null) Count+=packet.points.Length;
                    if (packet.dabs==null) continue;
                    foreach(var dab in packet.dabs) {
                        var pt=Map(new PointF(dab.x,dab.y));
                        float r=Math.Max(0.5f,dab.radius*ratio);
                        Expand(ref dirty,pt,(int)Math.Ceiling(r)+3);
                        var c=tool=="eraser"
                            ? Color.FromArgb(0,0,0,0)
                            : Color.FromArgb((int)Math.Round(color.A*Math.Max(0,Math.Min(1,dab.opacity))),color.R,color.G,color.B);
                        using(var dot=new SolidBrush(c))
                            g.FillEllipse(dot,pt.X-r,pt.Y-r,2*r,2*r);
                    }
                }
            } else {
                if (d.op=="begin" && d.points!=null && d.points.Length>0) {
                    var p=Map(d.points[0]);
                    Expand(ref dirty,p,radius);
                    using(var brush=new SolidBrush(tool=="eraser" ? Color.FromArgb(0,0,0,0) : color))
                        g.FillEllipse(brush,p.X-width/2,p.Y-width/2,width,width);
                }
                foreach(var packet in batch) {
                    if (packet.points!=null) Count+=packet.points.Length;
                    if (packet.cubics==null) continue;
                    foreach(var curve in packet.cubics) {
                        var a=Map(curve[0]); var c1=Map(curve[1]);
                        var c2=Map(curve[2]); var b=Map(curve[3]);
                        Expand(ref dirty,a,radius); Expand(ref dirty,c1,radius);
                        Expand(ref dirty,c2,radius); Expand(ref dirty,b,radius);
                        if (tool=="eraser") pen.Color=Color.FromArgb(0,0,0,0);
                        g.DrawBezier(pen,a,c1,c2,b);
                    }
                }
            }
        }
        if (dirty.IsEmpty) return false;
        dirty.Intersect(new Rectangle(Point.Empty,box.Size));
        affected=affected.IsEmpty ? dirty : Rectangle.Union(affected,dirty);
        Flush(dirty,d.seq.Value);
        return true;
    }

    static void Expand(ref Rectangle r,PointF p,int margin) {
        var part=new Rectangle((int)Math.Floor(p.X)-margin,(int)Math.Floor(p.Y)-margin,margin*2+2,margin*2+2);
        r=r.IsEmpty ? part : Rectangle.Union(r,part);
    }

    // Read only our DIB at explicit diagnostic locations. A probe can be
    // transparent after rollback. A real HWND underneath must receive hits.
    internal void Probe(Point[] probes,ulong seq,string operation) {
        foreach(var p in probes) {
            if (!box.Contains(p)) throw new InvalidOperationException("Probe outside stream clip");
            var pixel=pixels.Bitmap.GetPixel(p.X-box.X,p.Y-box.Y);
            uint pid;
            IntPtr hit=Native.WindowFromPoint(p);
            Native.GetWindowThreadProcessId(hit,out pid);
            Audit.Write("stream_probe",new {seq,operation,p.X,p.Y,alpha=pixel.A,
                rgb=(pixel.ToArgb() & 0xffffff).ToString("X6"),recipient_pid=pid});
            if (pid==0 || pid==Audit.Pid) throw new InvalidOperationException("Stream hit blocked");
        }
    }

    public void Dispose() {
        try {overlay.Dispose();}
        finally {pixels.Dispose();}
    }
}
