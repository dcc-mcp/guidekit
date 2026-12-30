using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Windows.Forms;

// Separate, intentionally clickable controls. No global hooks or shortcuts.
internal class PassiveForm : Form {
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams {
        get {
            var cp=base.CreateParams;
            cp.ExStyle |= Native.NoActivate;
            return cp;
        }
    }
    protected override void WndProc(ref Message m) {
        if (m.Msg==0x21) { m.Result=new IntPtr(3); return; }
        base.WndProc(ref m);
    }
}

internal sealed class ControlsWindow : PassiveForm {
    readonly Screen display;
    readonly uint dpi;
    readonly Session sample, story;
    Session session;
    readonly Overlay ink;
    readonly Point[] probes;
    readonly bool exclude;
    bool sketch;
    readonly bool fit;
    double speed;
    Button pause, replay, mode, rate;
    Sketch animation;
    readonly int seconds;
    readonly Timer timer = new Timer { Interval=500 };
    readonly Stopwatch age = new Stopwatch();
    readonly Label status = new Label();
    Frame last;

    int Px(int dip) { return (int)Math.Round(dip*dpi/96.0); }

    internal ControlsWindow(Screen display, string path, int seconds, bool exclude, Point[] probes, bool sketch,string drawing,double speed) {
        this.display=display;
        this.seconds=seconds;
        this.exclude=exclude;
        this.sketch=sketch;
        this.speed=speed;
        fit=drawing==null;
        this.probes=probes;
        dpi=Native.Dpi(display);
        sample=new Session(path,dpi);
        if (sketch) story=new Session(drawing ?? Path.Combine(Audit.Folder,"sketch.json"),dpi);
        session=sketch ? story : sample;
        ink=new Overlay(exclude);
        Text="GuideKit · Windows";
        AutoScaleMode=AutoScaleMode.None;
        TopMost=true;
        ShowInTaskbar=true;
        StartPosition=FormStartPosition.Manual;
        FormBorderStyle=FormBorderStyle.None;
        BackColor=Color.FromArgb(21,30,43);
        ForeColor=Color.White;
        var work=display.WorkingArea;
        ClientSize=new Size(Px(sketch ? 652 : 436),Px(50));
        Location=new Point(work.Left+(work.Width-Width)/2,work.Bottom-Height-Px(22));
        Font=new Font("Microsoft YaHei UI",Px(13),FontStyle.Regular,GraphicsUnit.Pixel);
        status.SetBounds(Px(13),0,Px(203),Px(50));
        status.TextAlign=ContentAlignment.MiddleLeft;
        status.ForeColor=Color.FromArgb(174,229,255);
        Controls.Add(status);
        replay=AddButton(218,sketch?"重播":"显示",delegate { Send(false); });
        if (sketch) {
            pause=AddButton(290,"暂停",delegate {
                if (animation!=null) pause.Text=animation.TogglePause() ? "继续" : "暂停";
            });
            rate=AddButton(362,SpeedLabel(),delegate {
                double[] choices={.75,1,1.25,1.5,2};
                this.speed=choices.FirstOrDefault(v=>v>this.speed);
                if (this.speed==0) this.speed=choices[0];
                rate.Text=SpeedLabel();
                if (animation!=null) Send(false);
            });
            rate.AccessibleDescription="切换绘制速度，有墨迹时从头重播";
            mode=AddButton(434,"看标记",delegate {
                if (!Send(true)) return;
                this.sketch=!this.sketch;
                session=this.sketch ? story : sample;
                rate.Enabled=this.sketch;
                mode.Text=this.sketch ? "看标记" : "简笔画";
                replay.Text=this.sketch ? "重播" : "显示";
                Send(false);
            });
        }
        AddButton(sketch?506:290,"清除",delegate { Send(true); });
        AddButton(sketch?578:362,"退出",delegate { Close(); });

        Shown+=delegate {
            age.Start();
            Send(false);
            if (!IsDisposed) timer.Start();
        };
        timer.Tick+=delegate {
            try {
                var now=Screen.AllScreens.FirstOrDefault(s=>s.DeviceName==display.DeviceName);
                if (age.Elapsed.TotalSeconds>=seconds || now==null || now.Bounds!=display.Bounds || Native.Dpi(now)!=dpi)
                    Close();
                else RefreshStatus();
            } catch(Exception ex) { Fail(ex); }
        };
    }

    string SpeedLabel() { return speed.ToString("0.##",CultureInfo.InvariantCulture)+"×"; }

    Button AddButton(int x,string label,EventHandler action) {
        var button=new Button { Text=label, FlatStyle=FlatStyle.Flat, TabStop=false, Cursor=Cursors.Hand,
            BackColor=x==218 ? Color.FromArgb(23,105,169) : Color.FromArgb(45,57,73) };
        button.FlatAppearance.BorderSize=0;
        button.SetBounds(Px(x),Px(8),Px(66),Px(34));
        button.Click+=action;
        Controls.Add(button);
        return button;
    }

    void RefreshStatus() {
        if (animation!=null && animation.Done) pause.Enabled=false;
        int left=Math.Max(0,seconds-(int)age.Elapsed.TotalSeconds);
        status.Text=String.Format("GuideKit  ·  {0}  ·  {1}  {2}:{3:00}",
          last.status=="cleared" ? "已清除" : exclude ? "排除测试" : sketch && animation!=null ? animation.Progress : "原生",last.generation,left/60,left%60);
    }

    bool Send(bool clear) {
        try {
            if (animation!=null) { animation.Dispose(); animation=null; }
            // Never depend on a second process completing in order to remove visible ink.
            if (clear) ink.Dispose();
            var f=session.Send(clear);
            Point? probe=story==null && probes.Length>0 ? (Point?)probes[0] : null;
            if (!sketch || clear) ink.Paint(f,display,probe);
            if (sketch && !clear) animation=new Sketch(display,f,ink,Fail,RefreshStatus,fit,speed,probes);
            if (pause!=null) { pause.Enabled=animation!=null; pause.Text="暂停"; }
            last=f;
            if (clear) {
                // Replay a late show through the CLI, including the host's current generation.
                ink.Paint(session.Send(false,true),display,probe);
                if (ink.Handle!=IntPtr.Zero) throw new InvalidOperationException("Stale frame restored ink");
            }
            RefreshStatus();
            return true;
        } catch(Exception ex) { Fail(ex); return false; }
    }

    void Fail(Exception ex) {
        Environment.ExitCode=2;
        try { Audit.Write("error",ex.ToString()); }
        finally { Close(); }
    }

    protected override void Dispose(bool disposing) {
        try {
            if (disposing) {
                timer.Dispose();
                if (animation!=null) animation.Dispose();
                if (ink!=null) ink.Dispose();
            }
        } finally { base.Dispose(disposing); }
    }

    [STAThread]
    static void Main(string[] args) {
        try {
            Native.InitDpi();
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            var display=Screen.PrimaryScreen;
            if(args.Length==2 && args[0]=="--stream" && args[1]=="--verify-headless") {
                LiveWindow.VerifyHidden(display);
                return;
            }
            string path=Path.Combine(Audit.Folder,"ink-demo.json");
            int seconds=600;
            bool exclude=false, sketch=false, stream=false, scenePipe=false, hud=false;
            bool dockLeft=false, allowRedraw=false, lesson=false, zoom=false, styles=false;
            IntPtr target=IntPtr.Zero;
            string drawing=null, mirrorDir=null;
            double speed=1;
            var probes=new List<Point>();
            for(int i=0;i<args.Length;i++) {
                switch(args[i]) {
                case "--request": path=Path.GetFullPath(args[++i]); break;
                case "--seconds": seconds=int.Parse(args[++i],CultureInfo.InvariantCulture); break;
                case "--monitor": display=Screen.AllScreens[int.Parse(args[++i],CultureInfo.InvariantCulture)]; break;
                case "--probe": probes.Add(new Point(int.Parse(args[++i]),int.Parse(args[++i]))); break;
                case "--exclude-test": exclude=true; break;
                case "--sketch": sketch=true; break;
                case "--stream": stream=true; break;
                case "--scene-pipe": scenePipe=true; break;
                case "--hud": hud=true; break;
                case "--controls-left": dockLeft=true; break;
                case "--allow-redraw": allowRedraw=true; break;
                case "--lesson": lesson=true; break;
                case "--zoom-controls": zoom=true; break;
                case "--style-controls": styles=true; break;
                case "--bind-window": target=new IntPtr(long.Parse(args[++i],CultureInfo.InvariantCulture)); break;
                case "--mirror": mirrorDir=Path.GetFullPath(args[++i]); break;
                case "--draw": sketch=true; drawing=Path.GetFullPath(args[++i]); break;
                case "--speed": speed=double.Parse(args[++i],CultureInfo.InvariantCulture); break;
                case "--verify": Verification.Run(); return;
                case "--verify-batches":
                    int schedules=BatchChecks.VerifyOrder();
                    BatchChecks.VerifyPointBudget();
                    Audit.Write("verified_batches",new {schedules,point_limit=1024});
                    return;
                case "--measure-boards": Verification.MeasureBoards(); return;
                case "--test-paper-for": Verification.Paper(int.Parse(args[++i],CultureInfo.InvariantCulture)); return;
                case "--screens":
                    foreach (var s in Screen.AllScreens)
                        Audit.Write("screen",new {s.DeviceName,s.Primary,rect=s.Bounds.ToString(),dpi=Native.Dpi(s)});
                    return;
                case "--preview": {
                    // --preview frame.json out.png [background.png] [seconds] [offsetX offsetY]
                    string bg=args.Length>i+3 ? args[i+3] : null;
                    if (bg=="-") bg=null;
                    double at=args.Length>i+4 ? InkPreview.ParseSeconds(args[i+4]) : double.MaxValue;
                    float ox=args.Length>i+6 ? float.Parse(args[i+5],CultureInfo.InvariantCulture) : 0;
                    float oy=args.Length>i+6 ? float.Parse(args[i+6],CultureInfo.InvariantCulture) : 0;
                    InkPreview.Run(args[i+1],args[i+2],bg,at,ox,oy);
                    return;
                }
                default: throw new ArgumentException("Unknown option");
                }
            }
            if (seconds<1 || seconds>1800) throw new ArgumentOutOfRangeException("seconds");
            if (!(speed>=.25 && speed<=3)) throw new ArgumentOutOfRangeException("speed");
            if (sketch && exclude) throw new ArgumentException("Run capture exclusion separately");
            if (!sketch && !stream && probes.Count>1) throw new ArgumentException("Use a single probe for a static frame");
            if (stream && (exclude || sketch || args.Contains("--speed") || args.Contains("--request")))
                throw new ArgumentException("Stream timing and ink come from stdin");
            if (exclude) seconds=Math.Min(seconds,60);
            Audit.Write("start",new {display.DeviceName,rect=display.Bounds.ToString(),dpi=Native.Dpi(display),seconds,exclude,
                foreground=Native.GetForegroundWindow().ToInt64()});
            IntPtr panel;
            if (scenePipe) {
                SceneDirector.Run(display, target, seconds, hud, mirrorDir);
                return;
            }
            if (allowRedraw && zoom) throw new ArgumentException("Choose one control mode");
            using(var form=stream ? (Form)new LiveWindow(display,seconds,probes.ToArray(),dockLeft,allowRedraw,lesson,target,zoom,styles) :
                    new ControlsWindow(display,path,seconds,exclude,probes.ToArray(),sketch,drawing,speed)) {
                panel=form.Handle;
                Application.Run(form);
            }
            Audit.Write("exit",new {panel_gone=!Native.IsWindow(panel)});
        } catch(Exception ex) {
            Environment.ExitCode=2;
            Audit.Write("error",ex.ToString());
        }
    }
}
