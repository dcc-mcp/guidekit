using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Globalization;
using System.Windows.Forms;

// Plain DTOs for guidekit mark stdout. The host never interprets markup.
public sealed class Frame {
    public string protocol, status, surface_id, guide_id, step_id, operation, cancel_reason;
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
public sealed class Mark {
    public string id, kind, text, heading, body, placement, font, color, stroke_color, cap, join;
    public float stroke_width, font_size, opacity = 1;
    public float? max_width;
    public PointF[][] segments;
    public PointF anchor, position, from, to;
    public PointF? ghost_pointer;
    public RectangleF bounds;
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
        using (var font=Face(m.text,m.font=="handwriting",m.font_size))
        using (var ink=new SolidBrush(ColorOf(m.color)))
        using (var fmt=(StringFormat)StringFormat.GenericTypographic.Clone()) {
            var box=new RectangleF(m.position.X,m.position.Y,w,f.clip.Bottom-m.position.Y);
            g.DrawString(m.text,font,ink,box,fmt);
        }
    }

    static void Stroke(Graphics g, Mark m, Frame f) {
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

    static void Draw(Graphics g, Mark m, Frame f) {
        switch (m.kind) {
        case "text": Label(g,m,f); return;
        case "note": Note(g,m,f); return;
        case "brush": case "freehand": case "polyline": Stroke(g,m,f); return;
        }
        using (var pen=new Pen(ColorOf(f.tokens.accent),m.stroke_width)) {
            pen.StartCap=pen.EndCap=LineCap.Round;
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
            case "gesture":
                pen.DashStyle=DashStyle.Dash;
                g.DrawLine(pen,m.from,m.to);
                if (m.ghost_pointer.HasValue) {
                    var p=m.ghost_pointer.Value;
                    float r=5*f.scale;
                    using(var brush=new SolidBrush(ColorOf(f.tokens.ghost_pointer)))
                        g.FillEllipse(brush,p.X-r,p.Y-r,2*r,2*r);
                }
                return;
            default: throw new InvalidOperationException("Unexpected mark kind");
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
