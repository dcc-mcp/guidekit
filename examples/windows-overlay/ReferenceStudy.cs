// Reference-only colour analysis in a separate sender. Windows Imaging
// Component decodes the reference. The overlay receives only JSON pen marks.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Media;
using System.Windows.Media.Imaging;

internal sealed class ReferenceStudy {
    readonly int w,h,stride;
    readonly int[][] sums;
    readonly int[] estimate;
    Random rng;
    volatile bool redraw;
    sealed class Restart : Exception {}
    readonly double x0,y0,k;
    readonly string host;
    readonly JavaScriptSerializer codec=new JavaScriptSerializer();
    readonly StringBuilder marks=new StringBuilder();
    readonly Stopwatch watch=new Stopwatch();
    readonly List<double> times=new List<double>();
    Process proc;
    Process paper;
    bool textured, live;
    int limit=112, moving, bundles;
    double variation;
    int lift;
    int seq,count,strokeCount,delay;
    double last;

    static int Clamp(int x,int m) { return Math.Max(0,Math.Min(m-1,x)); }
    static int R(int c) {return (c>>16)&255;}
    static int G(int c) {return (c>>8)&255;}
    static int B(int c) {return c&255;}
    static int Delta(int a,int b) {
        int r=R(a)-R(b),g=G(a)-G(b),b1=B(a)-B(b);
        return r*r+g*g+b1*b1;
    }

    ReferenceStudy(string file,int x,int y,int width) {
        host=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"GuideKitOverlay.exe");
        var theme=codec.Deserialize<Dictionary<string,object>>(File.ReadAllText(
            Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"ink-theme.json")));
        variation=Convert.ToDouble(theme["brush_variation"]);
        lift=Convert.ToInt32(theme["lift_ms"]);
        BitmapSource src;
        using (var input=File.OpenRead(file)) {
            var decoder=BitmapDecoder.Create(input,BitmapCreateOptions.PreservePixelFormat,BitmapCacheOption.OnLoad);
            src=decoder.Frames[0];
        }
        w=src.PixelWidth; h=src.PixelHeight; stride=w+1;
        if (w<16 || h<16 || (long)w*h>6000000 || width<50 || width>4096)
            throw new ArgumentException("Choose a 16px to 6 megapixel reference and a valid display width");
        x0=x; y0=y; k=width/(double)w;
        var rgb=new FormatConvertedBitmap(src,PixelFormats.Pbgra32,null,0);
        var raw=new int[w*h];
        rgb.CopyPixels(raw,w*4,0);
        estimate=new int[w*h];
        sums=new int[3][];
        for(int n=0;n<3;n++) sums[n]=new int[(w+1)*(h+1)];
        for(int j=0;j<h;j++) for(int i=0;i<w;i++) {
            int a=j*w+i, offset=(j+1)*stride+i+1;
            estimate[a]=0xffffff;
            int white=255-(int)((uint)raw[a]>>24);
            for(int n=0;n<3;n++) {
                int[] s=sums[n];
                s[offset]=((raw[a]>>(8*n))&255)+white+s[offset-1]+s[offset-stride]-s[offset-stride-1];
            }
        }
        Console.WriteLine("Reference {0} x {1}, target {2} x {3} DIP",w,h,width,Math.Ceiling(k*h));
    }

    int Sample(int x,int y,int r) {
        int left=Clamp(x-r,w),right=Clamp(x+r,w)+1,top=Clamp(y-r,h),bottom=Clamp(y+r,h)+1;
        int a=top*stride+left,b=top*stride+right,c=bottom*stride+left,d=bottom*stride+right;
        int n=(right-left)*(bottom-top),tint=0;
        for(int ch=0;ch<3;ch++) {
            int[] s=sums[ch];
            tint|=((s[d]-s[c]-s[b]+s[a]+n/2)/n)<<(8*ch);
        }
        return tint;
    }

    // Gradient tensor over a brush-sized neighbourhood. The minor axis follows
    // the local contour. Quieter areas receive loose diagonal hatching.
    double Direction(int x,int y,int r) {
        double xx=0,xy=0,yy=0;
        int m=Math.Max(1,r);
        for(int u=-1;u<=1;u++) for(int v=-1;v<=1;v++) {
            int a=x+u*m,b=y+v*m;
            int p=Sample(a-m,b,r/2),q=Sample(a+m,b,r/2);
            int f=Sample(a,b-m,r/2),g=Sample(a,b+m,r/2);
            xx+=Delta(p,q); yy+=Delta(f,g);
            xy+=(R(p)-R(q))*(R(f)-R(g))+(G(p)-G(q))*(G(f)-G(g))+(B(p)-B(q))*(B(f)-B(g));
        }
        if (xx+yy<7500) return -.65+(rng.NextDouble()-.5)*.68;
        return .5*Math.Atan2(2*xy,xx-yy)+Math.PI/2;
    }

    double Reach(int x,int y,double vx,double vy,int tone,double diameter,int r,int tolerance) {
        double step=Math.Max(1,diameter*.32),length=.31*diameter;
        for(int i=1;i<=9;i++) {
            int a=(int)Math.Round(x+vx*step*i),b=(int)Math.Round(y+vy*step*i);
            if (a<0||b<0||a>=w||b>=h||Delta(tone,Sample(a,b,r))>tolerance) break;
            length=step*i;
        }
        return length;
    }

    static string F(double d) { return d.ToString("0.###",CultureInfo.InvariantCulture); }
    void Point(StringBuilder output,double x,double y) {
        output.Append("{\"x\":").Append(F(x0+k*Math.Min(w,Math.Max(0,x+.5))))
            .Append(",\"y\":").Append(F(y0+k*Math.Min(h,Math.Max(0,y+.5)))).Append('}');
    }

    void Mark(double ax,double ay,double bx,double by,double width,int tone) {
        if (count>0) marks.Append(',');
        marks.Append("{\"from\":"); Point(marks,ax,ay); marks.Append(",\"to\":"); Point(marks,bx,by);
        marks.Append(",\"width\":").Append(F(Math.Min(256,width*k))).Append(",\"color\":\"#")
            .Append(tone.ToString("X6")).Append("\"}");
        strokeCount++;
        if (++count>=limit) Submit();
    }

    // Let the user see the tip travelling on broad strokes. The next point
    // is sent only after the previous one has been submitted by the host.
    void Drag(double ax,double ay,double bx,double by,double width,int tone) {
        Submit();
        int n=4;
        for(int i=0;i<=n;i++) {
            double t=i/(double)n;
            var sample=new StringBuilder();
            Point(sample,ax+t*(bx-ax),ay+t*(by-ay));
            string style=i==0 ? ",\"width\":"+F(Math.Min(256,width*k))+",\"color\":\"#"+tone.ToString("X6")+"\"" : "";
            Exchange("{\"op\":\""+(i==0?"begin":"append")+"\",\"seq\":"+(++seq)+",\"id\":\"wash\""+style+",\"points\":["+sample+"]}");
        }
        strokeCount++;
        moving++;
        Exchange("{\"op\":\"end\",\"seq\":"+(++seq)+",\"id\":\"wash\"}");
        Thread.Sleep(lift);
    }

    // Approximate coverage only to decide where a later pass needs more ink.
    // No frame or reference pixels are sent to the renderer.
    void Sweep(double ax,double ay,double bx,double by,double width,int tone) {
        if (live) Drag(ax,ay,bx,by,width,tone);
        else Mark(ax,ay,bx,by,width,tone);
        double r=width/2,dx=bx-ax,dy=by-ay,s=Math.Max(.00001,dx*dx+dy*dy);
        int l=Clamp((int)Math.Floor(Math.Min(ax,bx)-r),w),t=Clamp((int)Math.Floor(Math.Min(ay,by)-r),h);
        int right=Clamp((int)Math.Ceiling(Math.Max(ax,bx)+r),w),bottom=Clamp((int)Math.Ceiling(Math.Max(ay,by)+r),h);
        for(int y=t;y<=bottom;y++) for(int x=l;x<=right;x++) {
            double u=Math.Max(0,Math.Min(1,((x-ax)*dx+(y-ay)*dy)/s));
            double ex=ax+u*dx-x,ey=ay+u*dy-y;
            if (ex*ex+ey*ey<=r*r) estimate[y*w+x]=tone;
        }
    }

    static int Tint(int color,int light,int warmth) {
        return (Clamp(R(color)+light+warmth,256)<<16) |
            (Clamp(G(color)+light,256)<<8) | Clamp(B(color)+light-warmth,256);
    }

    // A dry brush leaves parallel deposits of different lengths. Protect
    // high-contrast edges by growing a bundle only through similar colours.
    void Scumble(double unit) {
        int start=strokeCount;
        int gap=Math.Max(4,(int)(unit*10));
        for (int row=0; row<h; row+=gap) for(int col=0;col<w;col+=gap) {
            int x=col+rng.Next(gap),y=row+rng.Next(gap);
            if (x>=w || y>=h) continue;
            int tone=Sample(x,y,2);
            double angle=Direction(x,y,Math.Max(2,gap/2))+.12*Math.Sin(.04*x+.01*y);
            double dx=Math.Cos(angle),dy=Math.Sin(angle);
            double a=Reach(x,y,-dx,-dy,tone,gap,2,1450);
            double b=Reach(x,y,dx,dy,tone,gap,2,1450);
            if (a+b<1.55*gap) continue;
            double radius=(.12+.29*rng.NextDouble())*gap;
            int spread=(int)Math.Ceiling(radius);
            if (Delta(tone,Sample(x+spread,y,1))>2300 || Delta(tone,Sample(x-spread,y,1))>2300 ||
                Delta(tone,Sample(x,y+spread,1))>2300 || Delta(tone,Sample(x,y-spread,1))>2300) continue;
            int value=rng.Next(2)==0 ? -rng.Next(7,20) : rng.Next(9,26);
            int warm=rng.Next(-9,10);
            double lead=a*.86,tail=b*.86;
            Mark(x-dx*lead,y-dy*lead,x+dx*tail,y+dy*tail,radius*1.35,Tint(tone,value,warm));
            for(int j=0;j<4;j++) {
                double off=radius*(j-1.5)*.57;
                double xx=x-off*dy, yy=y+off*dx;
                double l=a*(.32+.68*rng.NextDouble()),m=b*(.25+.75*rng.NextDouble());
                double flick=(rng.NextDouble()-.5)*radius*.50;
                Mark(xx-dx*l,yy-dy*l,xx+dx*m-dy*flick,yy+dy*m+dx*flick,
                    (.55+rng.NextDouble()*.85)*unit,Tint(tone,value+rng.Next(-13,16),warm));
            }
            bundles++;
        }
        Submit();
        Console.WriteLine("{0:F1}s  dry-brush bundles {1}  new {2}  total {3}",
            watch.Elapsed.TotalSeconds,bundles,strokeCount-start,strokeCount);
    }

    void Pass(double diameter,int threshold) {
        int start=strokeCount;
        int step=Math.Max(2,(int)Math.Round(.91*diameter));
        int r=(int)Math.Floor(.26*diameter);
        int tile=step*10;
        var regions=new List<int>();
        for(int y=0;y<h;y+=tile) for(int x=0;x<w;x+=tile) regions.Add(y*w+x);
        for(int j=regions.Count-1;j>0;j--) {
            int flip=rng.Next(j+1);
            int a=regions[flip];regions[flip]=regions[j];regions[j]=a;
        }
        int tolerance=3*(int)Math.Pow(Math.Min(62,19+diameter*1.6),2);
        foreach(int origin in regions) {
            int row=origin/w,col=origin%w;
            for(int y=row;y<Math.Min(row+tile,h);y+=step)
            for(int x=col;x<Math.Min(col+tile,w);x+=step) {
                int best=3*threshold*threshold,px=0,py=0,tone=-1;
                // Seek the largest remaining local colour error at this scale.
                int jump=Math.Max(1,step/3);
                for(int j=0;j<step;j+=jump) for(int i=0;i<step;i+=jump) {
                    int sx=Math.Min(w-1,x+i),sy=Math.Min(h-1,y+j);
                    int c=Sample(sx,sy,r);
                    int error=Delta(c,estimate[sy*w+sx]);
                    if (error<=best) continue;
                    best=error; px=sx; py=sy; tone=c;
                }
                if(tone<0) continue;
                double angle=Direction(px,py,r);
                double vx=Math.Cos(angle),vy=Math.Sin(angle);
                double before=Reach(px,py,-vx,-vy,tone,diameter,r,tolerance);
                double after=Reach(px,py,vx,vy,tone,diameter,r,tolerance);
                if(textured && diameter>=6) tone=Tint(tone,rng.Next(-12,13),rng.Next(-6,7));
                Sweep(px-before*vx,py-before*vy,px+after*vx,py+after*vy,
                    diameter*(textured ? .96+variation*(rng.NextDouble()*2-1) : .94+.12*rng.NextDouble()),tone);
            }
        }
        Submit();
        Console.WriteLine("{0:F1}s  brush {1:F1} DIP  new {2}  total {3}  receipts {4}",
            watch.Elapsed.TotalSeconds,k*diameter,strokeCount-start,strokeCount,seq);
    }

    void Exchange(string packet) {
        if (proc.HasExited) throw new EndOfStreamException();
        double begin=watch.Elapsed.TotalMilliseconds;
        proc.StandardInput.WriteLine(packet);
        var line=proc.StandardOutput.ReadLine();
        if (line==null) throw new EndOfStreamException();
        var ack=codec.Deserialize<Dictionary<string,object>>(line);
        if ((string)ack["status"]!="applied" || Convert.ToInt32(ack["seq"])!=seq ||
                Convert.ToInt32(ack["strokes"])!=strokeCount)
            throw new InvalidDataException("Unexpected native receipt "+line);
        if (seq>1) times.Add(watch.Elapsed.TotalMilliseconds-begin);
        if (redraw) throw new Restart();
    }

    void Submit() {
        if(count==0) return;
        double remain=last+delay-watch.Elapsed.TotalMilliseconds;
        if (remain>1) Thread.Sleep((int)remain);
        last=watch.Elapsed.TotalMilliseconds;
        Exchange("{\"op\":\"paint\",\"seq\":"+(++seq)+",\"strokes\":["+marks+"]}");
        count=0;marks.Clear();
    }

    void Run(int seconds,int cadence,bool board) {
        delay=cadence;
        using(proc=Process.Start(new ProcessStartInfo(host,"--stream --controls-left --allow-redraw --seconds "+seconds) {
            CreateNoWindow=true,UseShellExecute=false,RedirectStandardInput=true,RedirectStandardOutput=true,RedirectStandardError=true
        })) {
            Console.WriteLine("Host {0}",proc.Id);
            proc.ErrorDataReceived+=delegate(object sender,DataReceivedEventArgs e) {
                if (e.Data=="guidekit:redraw") redraw=true;
                else if (e.Data!=null) Console.Error.WriteLine(e.Data);
            };
            proc.BeginErrorReadLine();
            try {
                if(board) {
                    paper=Process.Start(new ProcessStartInfo(host,"--test-paper-for "+proc.Id) {UseShellExecute=false});
                    Console.WriteLine("Paper {0}",paper.Id);
                }
                proc.StandardInput.AutoFlush=true;
                var clip=new {x=x0,y=y0,width=Math.Ceiling(w*k),height=Math.Ceiling(h*k)};
                Exchange(codec.Serialize(new {op="open",seq=++seq,protocol="guidekit.ink.v1",
                    surface=new {id="study",scale=1,theme="light",clip}}));
                int run=0;
                while(!proc.HasExited) {
                    try {
                        redraw=false;
                        strokeCount=0;
                        if (++run>1) Exchange(codec.Serialize(new {op="clear",seq=++seq}));
                        Console.WriteLine("Painting {0}, sequence {1}",run,seq);
                        Render();
                        while(!redraw && !proc.WaitForExit(100)) {}
                    } catch (Restart) { Console.WriteLine("Restart requested at {0}",seq); }
                }
            } catch (EndOfStreamException) {
                Console.WriteLine("Host closed during painting.");
            } finally {
                try {proc.StandardInput.Close();} catch(IOException) {}
                proc.WaitForExit(3000);
                if(proc.HasExited) Console.WriteLine("Native host exited {0}",proc.ExitCode);
                if (paper!=null) {
                    Console.WriteLine("Paper closed {0}",paper.WaitForExit(3000));
                    paper.Dispose();
                }
            }
        }
    }

    void Render() {
                rng=new Random(2743);
                for(int i=0;i<estimate.Length;i++) estimate[i]=0xffffff;
                moving=bundles=count=0;
                live=false;
                last=0;limit=112;
                times.Clear();marks.Clear();
                watch.Restart();
                int ground=Sample(w/2,h/2,Math.Max(w,h));
                double baseSize=Math.Min(w/8.0,200/k);
                for(double y=0;y<=h+baseSize/2;y+=baseSize*.78) Sweep(0,y,w,y,baseSize,ground);
                Submit();
                // Scale the brush sequence by reference area, independent of
                // scene contents and aspect ratio.
                double unit=Math.Sqrt((double)w*h)/1250.0;
                double[] sizes={130,73,41,23,13,7.5,4.5,2.7,1.95};
                int[] thresholds={20,19,18,17,16,16,18,23,34};
                if (textured) {
                    sizes=new double[]{130,76,42,24,14,8,5.2,3.2,2.15};
                    thresholds=new int[]{20,19,20,21,23,27,40,60,92};
                }
                for(int i=0;i<sizes.Length;i++) {
                    live=textured && i==0 && delay>0;
                    limit=textured && i<5 ? new int[]{8,6,12,24,48}[i] : 112;
                    Pass(Math.Max(1.65,unit*sizes[i]),thresholds[i]);
                    if (textured && i==5) Scumble(unit);
                    if (delay>0 && i<5) Thread.Sleep(850);
                }
                times.Sort();
                Console.WriteLine("Completed {0} strokes in {1:F3}s, events after open {2}, RTT median {3:F3} ms p95 {4:F3} ms",
                    strokeCount,watch.Elapsed.TotalSeconds,times.Count,times[times.Count/2],times[(int)Math.Ceiling(times.Count*.95)-1]);
                Console.WriteLine("Moving strokes {0}  independent marks {1}",moving,strokeCount-moving);
    }

    [STAThread]
    static int Main(string[] args) {
        try {
            if(args.Length<6) throw new ArgumentException("reference-file x y width seconds minimum-batch-ms [--gouache] [--paper]");
            int ttl=int.Parse(args[4]),cadence=int.Parse(args[5]);
            if (ttl<1 || ttl>1800 || cadence<0 || cadence>1000) throw new ArgumentException("Invalid duration or cadence");
            var study=new ReferenceStudy(Path.GetFullPath(args[0]),int.Parse(args[1]),int.Parse(args[2]),int.Parse(args[3]));
            study.textured=Array.IndexOf(args,"--gouache",6)>=0;
            study.Run(ttl,cadence,Array.IndexOf(args,"--paper",6)>=0);
            return 0;
        } catch(Exception error) {Console.Error.WriteLine(error);return 2;}
    }
}
