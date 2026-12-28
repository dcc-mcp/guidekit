using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Text.RegularExpressions;

// Layout in a fixed 128-unit em. Centre the Roman cap height on the optical
// middle of the Chinese body. Preserve descenders and punctuation positioning.
internal static class LetteringPath {
    static readonly Regex words=new Regex(@"\s+|[\u2e80-\uffff]+|[^\s\u2e80-\uffff]+");
    internal static string Build(GraphicsPath output,string text,bool hand) {
        var names=new List<string>();
        float advance=0;
        using(var fmt=(StringFormat)StringFormat.GenericTypographic.Clone()) {
            foreach(Match match in words.Matches(text)) {
                string part=match.Value;
                if (Char.IsWhiteSpace(part[0])) {advance+=36*part.Length;continue;}
                bool cjk=part[0]>=0x2e80;
                using(var font=Ink.Face(part,hand,128))
                using(var glyphs=new GraphicsPath())
                using(var reference=new GraphicsPath()) {
                    if (!names.Contains(font.Name)) names.Add(font.Name);
                    float em=hand && !cjk ? 113 : 128;
                    glyphs.AddString(part,font.FontFamily,0,em,PointF.Empty,fmt);
                    reference.AddString(cjk?"国":"H",font.FontFamily,0,em,PointF.Empty,fmt);
                    if(glyphs.PointCount==0) continue;
                    var b=glyphs.GetBounds();
                    var cap=reference.GetBounds();
                    using(var m=new Matrix()) {
                        m.Translate(advance-b.X,64-cap.Y-cap.Height/2);
                        glyphs.Transform(m);
                    }
                    output.AddPath(glyphs,false);
                    advance+=b.Width+7;
                }
            }
        }
        return String.Join(" + ",names);
    }
}
