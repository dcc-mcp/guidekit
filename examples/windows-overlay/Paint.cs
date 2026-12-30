using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Globalization;
using System.Windows.Forms;

// Plain DTOs for guidekit mark stdout. The host never interprets markup.
public sealed class MotionSpec {
    public string kind, preset;
    public float response = 0.34f, damping = 0.74f, omega = 7f, speed = 2600f;
}
public sealed class Frame {
    public string protocol, status, surface_id, guide_id, step_id, operation, cancel_reason, capture;
    public bool input_passthrough;
    public ulong generation;
    public float device_pixel_ratio = 1, scale;
    public RectangleF clip;
    public Palette tokens;
    public Mark[] items;
}
public sealed class Palette { public string stroke, accent, note_fg, note_bg, ghost_pointer; }
public sealed class InkTheme {
    public string[] latin,chinese;
    public double brush_variation;
    public int lift_ms;
    public static readonly InkTheme Current=new System.Web.Script.Serialization.JavaScriptSerializer()
        .Deserialize<InkTheme>(System.IO.File.ReadAllText(System.IO.Path.Combine(
        AppDomain.CurrentDomain.BaseDirectory,"ink-theme.json"),System.Text.Encoding.UTF8));
}
public sealed class Dab { public float x, y, radius, opacity = 1; }
// One hand-ink centerline sample: position, full width and pen time in seconds.
public sealed class InkPt { public float x, y, w, t; }
public sealed class GhostPoint { public float x, y; }
public sealed class Mark {
    public string id, kind, text, heading, body, placement, font, color, stroke_color, cap, join;
    public string fill, stroke, tint, foreground, state, button, label, treatment, speed_preset, text_style;
    public float stroke_width, font_size, line_height, opacity = 1;
    public float radius, padding, dim, angle, start_degrees, end_degrees, padding_x, padding_y;
    public int duration_ms;
    public bool dashed, emphasized, dismissible, animated;
    public bool? trail, smear;
    public float? max_width;
    public MotionSpec motion;
    public PointF[][] segments;
    public Dab[] dabs;
    public InkPt[][] ink;
    public PointF anchor, position, from, to, center;
    public GhostPoint ghost_pointer;
    public RectangleF bounds, hole;
}

internal static class Ink
{
    internal static Color ColorOf(string hex, double opacity = 1) {
        // Protocol format is RRGGBBAA, unlike GDI+'s AARRGGBB.
        int rgb = Int32.Parse(hex.Substring(1, 6), NumberStyles.HexNumber);
        int a = hex.Length == 9 ? Convert.ToInt32(hex.Substring(7), 16) : 255;
        return Color.FromArgb((int)Math.Round(a * opacity), Color.FromArgb(rgb));
    }

    internal static Font Face(string s, bool hand, float size) {
        bool cjk = false;
        foreach (char c in s) if (c >= 0x2e80) { cjk = true; break; }
        string[] families = hand
            ? (cjk ? InkTheme.Current.chinese : InkTheme.Current.latin)
            : (cjk ? new[]{"Microsoft YaHei UI", "Microsoft YaHei"} : new[]{"Segoe UI Semibold"});
        foreach (string family in families) {
            Font font = new Font(family, size, FontStyle.Regular, GraphicsUnit.Pixel);
            if (String.Equals(font.Name,family,StringComparison.OrdinalIgnoreCase)) return font;
            font.Dispose();
        }
        return new Font("Segoe UI", size, GraphicsUnit.Pixel);
    }

    internal static GraphicsPath Plate(RectangleF b, float radius) {
        var path = new GraphicsPath();
        if (radius<=0) {path.AddRectangle(b);return path;}
        float d = Math.Min(2 * radius, Math.Min(b.Width,b.Height));
        path.AddArc(b.Left,b.Top,d,d,180,90);
        path.AddArc(b.Right-d,b.Top,d,d,270,90);
        path.AddArc(b.Right-d,b.Bottom-d,d,d,0,90);
        path.AddArc(b.Left,b.Bottom-d,d,d,90,90);
        path.CloseFigure();
        return path;
    }

    // A requested side is preferred. Only flip at an edge, then clamp to the clip.
    internal static RectangleF Place(PointF p, string side, SizeF size, RectangleF clip, float gap) {
        float w = Math.Min(size.Width,clip.Width), h = Math.Min(size.Height,clip.Height);
        float x = p.X-w/2, y = p.Y-h/2;
        if (side=="left" || side=="right") {
            bool right = side=="right";
            if (right && p.X+gap+w>clip.Right && p.X-gap-w>=clip.Left) right=false;
            else if (!right && p.X-gap-w<clip.Left && p.X+gap+w<=clip.Right) right=true;
            x = right ? p.X+gap : p.X-gap-w;
        } else {
            bool below = side=="bottom";
            if (below && p.Y+gap+h>clip.Bottom && p.Y-gap-h>=clip.Top) below=false;
            else if (!below && p.Y-gap-h<clip.Top && p.Y+gap+h<=clip.Bottom) below=true;
            y = below ? p.Y+gap : p.Y-gap-h;
        }
        return new RectangleF(Math.Max(clip.Left,Math.Min(x,clip.Right-w)),
                              Math.Max(clip.Top,Math.Min(y,clip.Bottom-h)),w,h);
    }

    static void Note(Graphics g, Mark m, Frame f) {
        float s=f.scale, pad=15*s, space=4*s;
        float max=Math.Max(1, Math.Min(302*s,f.clip.Width-2*pad));
        using (var title=Face(m.heading ?? "",true,22*s))
        using (var body=Face(m.body,false,17*s))
        using (var format=(StringFormat)StringFormat.GenericTypographic.Clone())
        using (var paper=new SolidBrush(ColorOf(f.tokens.note_bg)))
        using (var ink=new SolidBrush(ColorOf(f.tokens.note_fg))) {
            format.Trimming=StringTrimming.EllipsisCharacter;
            var available=new SizeF(max,16384);
            var a=String.IsNullOrEmpty(m.heading) ? SizeF.Empty : g.MeasureString(m.heading,title,available,format);
            var b=g.MeasureString(m.body,body,available,format);
            float heading=a.IsEmpty?0:a.Height+space;
            var size=new SizeF((float)Math.Ceiling(Math.Max(a.Width,b.Width))+2*pad+2,heading+b.Height+20*s);
            var box=Place(m.anchor,m.placement,size,f.clip,12*s);
            float radius=a.IsEmpty ? box.Height/2 : 16*s;
            for (int i=6; i>=1; --i) {
                var rect=box; rect.Inflate(i*s,i*s); rect.Offset(0,2*s);
                using (var path=Plate(rect,radius+i*s))
                using (var shade=new SolidBrush(Color.FromArgb(2+(6-i)*2,8,25,48)))
                    g.FillPath(shade,path);
            }
            using (var path=Plate(box,radius))
            using (var edge=new Pen(Color.FromArgb(36,80,103,132),1)) {
                g.FillPath(paper,path);
                g.DrawPath(edge,path);
            }
            var saved=g.Save();
            g.SetClip(box,CombineMode.Intersect);
            float x=box.Left+pad, y=box.Top+10*s;
            if (!a.IsEmpty) g.DrawString(m.heading,title,ink,new RectangleF(x,y,max+2,a.Height+1),format);
            g.DrawString(m.body,body,ink,new RectangleF(x,y+heading,max+2,b.Height+1),format);
            g.Restore(saved);
        }
    }

    static void Label(Graphics g, Mark m, Frame f) {
        float w=Math.Min(m.max_width ?? f.clip.Width, f.clip.Right-m.position.X);
        if (w<=0 || m.position.Y>=f.clip.Bottom) return;
        using (var baseFont=Face(m.text,m.font=="handwriting",m.font_size))
        using (var font=m.emphasized ? new Font(baseFont.FontFamily,m.font_size,FontStyle.Bold,GraphicsUnit.Pixel) : (Font)baseFont.Clone())
        using (var ink=new SolidBrush(ColorOf(m.color)))
        using (var fmt=(StringFormat)StringFormat.GenericTypographic.Clone()) {
            var box=new RectangleF(m.position.X,m.position.Y,w,f.clip.Bottom-m.position.Y);
            g.DrawString(m.text,font,ink,box,fmt);
        }
    }

    static void Stroke(Graphics g, Mark m, Frame f) {
        if (m.kind=="brush" && m.dabs!=null && m.dabs.Length>0) {
            foreach (var d in m.dabs) {
                float a=Math.Max(0,Math.Min(1,m.opacity*d.opacity));
                if (a<=0.002f || d.radius<=0) continue;
                using (var dot=new SolidBrush(ColorOf(m.stroke_color ?? f.tokens.accent,a)))
                    g.FillEllipse(dot,d.x-d.radius,d.y-d.radius,2*d.radius,2*d.radius);
            }
            return;
        }
        var color=ColorOf(m.stroke_color ?? f.tokens.accent,m.opacity);
        using (var pen=new Pen(color,m.stroke_width)) {
            pen.StartCap=pen.EndCap=m.cap=="butt" ? LineCap.Flat : m.cap=="square" ? LineCap.Square : LineCap.Round;
            pen.LineJoin=m.join=="bevel" ? LineJoin.Bevel : m.join=="miter" ? LineJoin.Miter : LineJoin.Round;
            foreach (var segment in m.segments) {
                if (segment.Length==1) {
                    float r=pen.Width/2;
                    using (var dot=new SolidBrush(color))
                        g.FillEllipse(dot,segment[0].X-r,segment[0].Y-r,2*r,2*r);
                } else if (segment.Length>2 && m.kind=="brush" && pen.LineJoin==LineJoin.Round) {
                    // Smooth each visible piece independently, never bridge an excursion outside the clip.
                    g.DrawCurve(pen,segment,0.42f);
                } else g.DrawLines(pen,segment);
            }
        }
    }

    static void SpotlightMark(Graphics g, Mark m, Frame f) {
        using (var path=new GraphicsPath(FillMode.Alternate)) {
            path.AddRectangle(f.clip);
            using (var hole=Plate(m.hole,m.radius)) path.AddPath(hole,false);
            using (var scrim=new SolidBrush(Color.FromArgb((int)Math.Round(m.dim*255),0,0,0)))
                g.FillPath(scrim,path);
        }
    }

    static void RectMark(Graphics g, Mark m, Frame f) {
        if (m.bounds.Width<=0 || m.bounds.Height<=0) return;
        using (var path=Plate(m.bounds,m.radius)) {
            if (!String.IsNullOrEmpty(m.fill))
                using (var brush=new SolidBrush(ColorOf(m.fill,m.opacity))) g.FillPath(brush,path);
            if (!String.IsNullOrEmpty(m.stroke))
                using (var pen=new Pen(ColorOf(m.stroke,m.opacity),m.stroke_width)) g.DrawPath(pen,path);
        }
    }

    static void PlatterMark(Graphics g, Mark m, Frame f) {
        var box=m.bounds;
        if (box.Width<=0 || box.Height<=0) return;
        float s=f.scale, px=m.padding_x>0 ? m.padding_x : 16*s, py=m.padding_y>0 ? m.padding_y : 8*s;
        for (int i=5; i>=1; --i) {
            var sh=box; sh.Inflate(i*s,i*s); sh.Offset(0,2*s);
            using (var p=Plate(sh,m.radius+i*s))
            using (var sb=new SolidBrush(Color.FromArgb(4+(5-i)*3,6,14,28)))
                g.FillPath(sb,p);
        }
        using (var path=Plate(box,m.radius))
        using (var fill=new SolidBrush(ColorOf(m.tint ?? f.tokens.note_bg,0.92)))
        using (var rim=new Pen(Color.FromArgb(56,255,255,255),1)) {
            g.FillPath(fill,path);
            g.DrawPath(rim,path);
        }
        var saved=g.Save();
        g.SetClip(box,CombineMode.Intersect);
        float fs=m.font_size>0 ? m.font_size : 13*s;
        float lh=m.line_height>0 ? m.line_height : fs*1.25f;
        using (var fmt=(StringFormat)StringFormat.GenericTypographic.Clone())
        using (var ink=new SolidBrush(ColorOf(m.foreground ?? f.tokens.note_fg))) {
            fmt.Trimming=StringTrimming.EllipsisCharacter;
            float y=box.Top+py;
            float availW=Math.Max(1,box.Width-2*px);
            if (!String.IsNullOrEmpty(m.heading)) {
                using (var hf=new Font("Segoe UI",fs*1.12f,FontStyle.Bold,GraphicsUnit.Pixel))
                    g.DrawString(m.heading,hf,ink,new RectangleF(box.Left+px,y,availW,lh*1.3f),fmt);
                y+=lh*1.25f+2*s;
            }
            using (var bf=new Font("Segoe UI",fs,m.emphasized ? FontStyle.Bold : FontStyle.Regular,GraphicsUnit.Pixel))
                g.DrawString(m.body,bf,ink,new RectangleF(box.Left+px,y,availW,Math.Max(1,box.Bottom-y-py)),fmt);
        }
        g.Restore(saved);
    }

    static void PointerMark(Graphics g, Mark m, Frame f) {
        float s=f.scale*(m.state=="press" ? 0.91f : 1.0f);
        var saved=g.Save();
        g.TranslateTransform(m.position.X,m.position.Y);
        g.RotateTransform(m.angle);
        g.ScaleTransform(s,s);
        PointF[] arrow={ new PointF(0,0),new PointF(0,24),new PointF(6.5f,18.5f),
            new PointF(11.5f,28.5f),new PointF(16,26.5f),new PointF(11,16.5f),new PointF(19.5f,16.5f) };
        using (var fill=new SolidBrush(ColorOf(m.color ?? f.tokens.ghost_pointer)))
        using (var edge=new Pen(Color.FromArgb(230,11,13,18),1.8f)) {
            g.FillPolygon(fill,arrow);
            g.DrawPolygon(edge,arrow);
        }
        g.Restore(saved);
        if (!String.IsNullOrEmpty(m.label)) {
            using (var lf=Face(m.label,false,12*f.scale))
            using (var fmt=(StringFormat)StringFormat.GenericTypographic.Clone()) {
                var sz=g.MeasureString(m.label,lf,new SizeF(240*f.scale,40*f.scale),fmt);
                var pill=new RectangleF(m.position.X+18*f.scale,m.position.Y+22*f.scale,sz.Width+16*f.scale,sz.Height+8*f.scale);
                using (var p=Plate(pill,pill.Height/2))
                using (var bg=new SolidBrush(ColorOf(m.color ?? f.tokens.ghost_pointer)))
                using (var fg=new SolidBrush(Color.FromArgb(255,11,13,18))) {
                    g.FillPath(bg,p);
                    g.DrawString(m.label,lf,fg,pill.Left+8*f.scale,pill.Top+4*f.scale,fmt);
                }
            }
        }
    }

    // Fill the variable-width outline p ± n·w/2 of the first `count` samples,
    // plus an interpolated tip `tip` (0..1) toward sample `count`, with round caps.
    internal static RectangleF FillInk(Graphics g, InkPt[] s, int count, float tip, Brush brush) {
        if (s==null || s.Length==0 || count<=0) return RectangleF.Empty;
        count=Math.Min(count,s.Length);
        var pts=new List<InkPt>(count+1);
        for (int i=0;i<count;i++) pts.Add(s[i]);
        if (tip>0 && count<s.Length) {
            InkPt a=s[count-1], b=s[count];
            pts.Add(new InkPt { x=a.x+(b.x-a.x)*tip, y=a.y+(b.y-a.y)*tip, w=a.w+(b.w-a.w)*tip, t=a.t+(b.t-a.t)*tip });
        }
        return FillOutline(g,pts,brush);
    }

    internal static RectangleF FillOutline(Graphics g, List<InkPt> pts, Brush brush) {
        int n=pts.Count;
        if (n==0) return RectangleF.Empty;
        float minX=float.MaxValue,minY=float.MaxValue,maxX=float.MinValue,maxY=float.MinValue;
        foreach (var p in pts) {
            float r=p.w/2+1;
            minX=Math.Min(minX,p.x-r); minY=Math.Min(minY,p.y-r);
            maxX=Math.Max(maxX,p.x+r); maxY=Math.Max(maxY,p.y+r);
        }
        var bounds=RectangleF.FromLTRB(minX,minY,maxX,maxY);
        if (n==1 || bounds.Width<1.2f && bounds.Height<1.2f) {
            var p=pts[0]; float r=Math.Max(0.3f,p.w/2);
            g.FillEllipse(brush,p.x-r,p.y-r,2*r,2*r);
            return bounds;
        }
        var left=new PointF[n]; var right=new PointF[n];
        float tx0=0,ty0=0,txn=0,tyn=0;
        for (int i=0;i<n;i++) {
            var a=pts[Math.Max(0,i-1)]; var b=pts[Math.Min(n-1,i+1)];
            float dx=b.x-a.x, dy=b.y-a.y, len=(float)Math.Sqrt(dx*dx+dy*dy);
            if (len<1e-4f) { dx=1; dy=0; len=1; }
            dx/=len; dy/=len;
            if (i==0) { tx0=dx; ty0=dy; }
            if (i==n-1) { txn=dx; tyn=dy; }
            float h=Math.Max(0.15f,pts[i].w/2);
            left[i]=new PointF(pts[i].x-dy*h,pts[i].y+dx*h);
            right[i]=new PointF(pts[i].x+dy*h,pts[i].y-dx*h);
        }
        using (var path=new GraphicsPath(FillMode.Winding)) {
            path.AddLines(left);
            AddCap(path,pts[n-1],txn,tyn,true);
            Array.Reverse(right);
            path.AddLines(right);
            AddCap(path,pts[0],-tx0,-ty0,true);
            path.CloseFigure();
            g.FillPath(brush,path);
        }
        return bounds;
    }

    // Half-disc from the left side, through the travel direction, to the right side.
    static void AddCap(GraphicsPath path, InkPt p, float tx, float ty, bool forward) {
        float h=Math.Max(0.15f,p.w/2);
        float nx=-ty, ny=tx;
        var cap=new PointF[7];
        for (int k=0;k<7;k++) {
            double phi=Math.PI*k/6.0;
            float c=(float)Math.Cos(phi), s=(float)Math.Sin(phi);
            cap[k]=new PointF(p.x+h*(nx*c+tx*s), p.y+h*(ny*c+ty*s));
        }
        path.AddLines(cap);
    }

    // Total pen time of a mark's ink, in seconds.
    internal static float InkDuration(Mark m) {
        float end=0;
        if (m.ink==null) return 0;
        foreach (var stroke in m.ink) if (stroke!=null && stroke.Length>0) end=Math.Max(end,stroke[stroke.Length-1].t);
        return end;
    }

    internal static Color InkColor(Mark m, Frame f) {
        switch (m.kind) {
        case "brush": return ColorOf(m.stroke_color ?? f.tokens.accent,m.opacity);
        case "rect": return ColorOf(m.stroke ?? f.tokens.accent,m.opacity);
        case "line": case "arc": return ColorOf(m.color ?? f.tokens.accent,m.opacity);
        case "freehand": case "polyline": return ColorOf(m.stroke_color ?? f.tokens.accent);
        default: return ColorOf(m.color ?? f.tokens.accent);
        }
    }

    // Draw a mark's hand ink as the pen has laid it down `elapsed` seconds after pen-down.
    internal static void DrawInk(Graphics g, Mark m, Frame f, double elapsed) {
        if (m.kind=="rect" && !String.IsNullOrEmpty(m.fill) && m.bounds.Width>0 && m.bounds.Height>0) {
            using (var path=Plate(m.bounds,m.radius))
            using (var fill=new SolidBrush(ColorOf(m.fill,m.opacity))) g.FillPath(fill,path);
        }
        using (var brush=new SolidBrush(InkColor(m,f))) {
            foreach (var stroke in m.ink) {
                if (stroke==null || stroke.Length==0 || stroke[0].t>elapsed) continue;
                int count=0;
                while (count<stroke.Length && stroke[count].t<=elapsed) count++;
                float tip=0;
                if (count<stroke.Length) {
                    float t0=stroke[count-1].t, t1=stroke[count].t;
                    tip=t1>t0 ? (float)Math.Min(1,Math.Max(0,(elapsed-t0)/(t1-t0))) : 0;
                }
                FillInk(g,stroke,count,tip,brush);
            }
        }
    }

    internal static void Draw(Graphics g, Mark m, Frame f) {
        if (m.ink!=null && m.ink.Length>0) { DrawInk(g,m,f,double.MaxValue); return; }
        switch (m.kind) {
        case "text": Label(g,m,f); return;
        case "note": Note(g,m,f); return;
        case "brush": case "freehand": case "polyline": Stroke(g,m,f); return;
        case "spotlight": SpotlightMark(g,m,f); return;
        case "rect": RectMark(g,m,f); return;
        case "platter": PlatterMark(g,m,f); return;
        case "pointer": PointerMark(g,m,f); return;
        }
        var col=ColorOf(m.color ?? f.tokens.accent,m.opacity);
        using (var pen=new Pen(col,m.stroke_width)) {
            pen.StartCap=pen.EndCap=m.cap=="butt" ? LineCap.Flat : m.cap=="square" ? LineCap.Square : LineCap.Round;
            switch(m.kind) {
            case "circle":
                if (m.bounds.Width>0 && m.bounds.Height>0) g.DrawEllipse(pen,m.bounds);
                return;
            case "arrow":
                using (var head=new AdjustableArrowCap(4,5,true)) {
                    pen.CustomEndCap=head;
                    g.DrawLine(pen,m.from,m.to);
                }
                return;
            case "underline": g.DrawLine(pen,m.from,m.to); return;
            case "line":
                if (m.dashed) pen.DashStyle=DashStyle.Dash;
                g.DrawLine(pen,m.from,m.to);
                return;
            case "arc": {
                float r=m.radius;
                if (r>0) g.DrawArc(pen,m.center.X-r,m.center.Y-r,2*r,2*r,m.start_degrees,m.end_degrees-m.start_degrees);
                return;
            }
            case "ripple": {
                float r=m.radius;
                if (r>0) {
                    using (var outer=new Pen(ColorOf(m.color ?? f.tokens.accent,0.55),m.stroke_width))
                        g.DrawEllipse(outer,m.center.X-r,m.center.Y-r,2*r,2*r);
                    float inner=r*0.55f;
                    g.DrawEllipse(pen,m.center.X-inner,m.center.Y-inner,2*inner,2*inner);
                }
                return;
            }
            case "gesture":
                pen.DashStyle=DashStyle.Dash;
                g.DrawLine(pen,m.from,m.to);
                if (m.ghost_pointer!=null) {
                    var p=m.ghost_pointer;
                    float r=5*f.scale;
                    using(var brush=new SolidBrush(ColorOf(f.tokens.ghost_pointer)))
                        g.FillEllipse(brush,p.x-r,p.y-r,2*r,2*r);
                }
                return;
            default: throw new InvalidOperationException("Unexpected mark kind: "+m.kind);
            }
        }
    }

    internal static Rectangle Pixels(RectangleF clip, Rectangle monitor, float ratio) {
        if (!(ratio>=0.25 && ratio<=8 && clip.X>=0 && clip.Y>=0 && clip.Width>0 && clip.Height>0
               && clip.Right*ratio<=monitor.Width+0.01 && clip.Bottom*ratio<=monitor.Height+0.01))
            throw new ArgumentException("Clip must fit one monitor in display-local DIPs");
        // Only whole pixels inside the authorized clip can enter the layered window.
        var r=Rectangle.FromLTRB((int)Math.Ceiling(clip.X*ratio),(int)Math.Ceiling(clip.Y*ratio),
                                 (int)Math.Floor(clip.Right*ratio),(int)Math.Floor(clip.Bottom*ratio));
        if (r.Width<1 || r.Height<1 || (long)r.Width*r.Height>16777216)
            throw new ArgumentException("Empty or oversized overlay");
        r.Offset(monitor.Location);
        return r;
    }

    internal static Bitmap Raster(Frame frame, Rectangle monitor, Rectangle dest) {
        var bmp=new Bitmap(dest.Width,dest.Height,PixelFormat.Format32bppPArgb);
        try {
            using(var g=Graphics.FromImage(bmp)) {
                g.Clear(Color.Transparent);
                g.PageUnit=GraphicsUnit.Pixel;
                g.TextRenderingHint=TextRenderingHint.AntiAliasGridFit;
                g.SmoothingMode=SmoothingMode.AntiAlias;
                float k=frame.device_pixel_ratio;
                using (var map=new Matrix(k,0,0,k,monitor.X-dest.X,monitor.Y-dest.Y))
                    g.Transform=map;
                foreach (var mark in frame.items) Draw(g,mark,frame);
            }
            return bmp;
        } catch { bmp.Dispose(); throw; }
    }
}
