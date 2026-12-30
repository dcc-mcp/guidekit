using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Globalization;
using System.IO;
using System.Text;

// Offline still of a guidekit frame for visual review: the same Paint.cs code
// the live overlay uses, optionally over a screenshot and frozen at pen time `at`.
internal static class InkPreview {
    internal static void Run(string framePath, string outPath, string background, double at, float offsetX, float offsetY) {
        var frame=Audit.Codec.Deserialize<Frame>(File.ReadAllText(framePath,new UTF8Encoding(false)));
        float k=frame.device_pixel_ratio>0 ? frame.device_pixel_ratio : 1;
        Bitmap canvas;
        if (!String.IsNullOrEmpty(background)) {
            using (var bg=new Bitmap(background)) canvas=new Bitmap(bg);
        } else {
            canvas=new Bitmap((int)Math.Ceiling(frame.clip.Width*k),(int)Math.Ceiling(frame.clip.Height*k),PixelFormat.Format32bppArgb);
            using (var g=Graphics.FromImage(canvas)) g.Clear(Color.FromArgb(255,48,48,52));
        }
        using (canvas)
        using (var g=Graphics.FromImage(canvas)) {
            // Bitmap DPI must not leak into the transform: draw in device pixels.
            g.PageUnit=GraphicsUnit.Pixel;
            g.SmoothingMode=SmoothingMode.AntiAlias;
            g.PixelOffsetMode=PixelOffsetMode.HighQuality;
            g.TextRenderingHint=TextRenderingHint.AntiAliasGridFit;
            g.TranslateTransform(offsetX,offsetY);
            g.ScaleTransform(k,k);
            g.TranslateTransform(-frame.clip.X,-frame.clip.Y);
            foreach (var m in frame.items) {
                if (m.ink!=null && m.ink.Length>0) Ink.DrawInk(g,m,frame,at);
                else Ink.Draw(g,m,frame);
            }
            canvas.Save(outPath,ImageFormat.Png);
        }
        Audit.Write("preview",new {framePath,outPath,at,items=frame.items.Length});
    }

    internal static double ParseSeconds(string text) {
        return double.Parse(text,CultureInfo.InvariantCulture);
    }
}
