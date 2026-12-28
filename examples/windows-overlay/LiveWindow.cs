using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Windows.Forms;

internal sealed class LiveWindow : PassiveForm {
    readonly Screen screen;
    readonly uint dpi;
    readonly Point[] probes;
    readonly int seconds;
    readonly Timer timer=new Timer {Interval=150};
    readonly Timer follow=new Timer {Interval=15};
    readonly WindowBinding binding;
    WheelGuard wheel;
    readonly Stopwatch age=new Stopwatch();
    readonly Label label=new Label();
    readonly bool headless;
    LivePipe pipe;
    LiveCanvas canvas;
    ulong last;
    int batchId;
    string state="等待输入";
    float zoomFactor;
    readonly List<Button> scaleButtons=new List<Button>();
    int Px(int x) {return (int)Math.Round(x*dpi/96.0);}

    protected override void WndProc(ref Message m) {
        if(m.Msg==0xFF && wheel!=null && canvas!=null && canvas.Visible && wheel.Wheel(m.LParam)) {
            double start=Timing.Now();
            binding.Block("wheel");
            canvas.Follow();
            Audit.Write("wheel_hide",new {received_ms=start,elapsed_ms=Timing.Now()-start});
        }
        base.WndProc(ref m);
    }

    internal static void VerifyHidden(Screen display) {
        IntPtr handle;
        using(var window=new LiveWindow(display,30,new Point[0],false,false,false,IntPtr.Zero,false,false,true)) {
            handle=window.Handle;
            Audit.Write("headless_start",new {identity=Audit.Identity(Process.GetCurrentProcess()),
                ui_thread=System.Threading.Thread.CurrentThread.ManagedThreadId,
                framework=Environment.Version.ToString(),
                runtime=System.Runtime.InteropServices.RuntimeEnvironment.GetRuntimeDirectory(),
                control_visible=Native.IsWindowVisible(handle),wheel_created=window.wheel!=null});
            if(Native.IsWindowVisible(handle)) throw new InvalidOperationException("Visible verification window");
            window.BeginSession();
            Application.Run(); // message pump only, never Application.Run(window)
        }
        Audit.Write("exit",new {panel_gone=!Native.IsWindow(handle),ui_loop_ended=true,headless=true});
    }

    protected override void SetVisibleCore(bool value) {
        if(headless && value) throw new InvalidOperationException("Headless mode cannot show a control");
        base.SetVisibleCore(value);
    }

    void EndSession() {
        if(headless) Application.ExitThread();
        else Close();
    }

    void BeginSession() {
        age.Start();
        pipe=new LivePipe(Present);
        timer.Start();
    }

    internal LiveWindow(Screen screen,int seconds,Point[] probes,bool dockLeft,bool allowRedraw,bool lesson,IntPtr target,bool zoom,bool styles,bool headless=false) {
        this.headless=headless;
        this.screen=screen;
        this.seconds=seconds;
        this.probes=probes;
        dpi=Native.Dpi(screen);
        if (target!=IntPtr.Zero) {
            binding=new WindowBinding(target,screen.Bounds,dpi);
            if (lesson) wheel=new WheelGuard(target);
        }
        follow.Tick+=delegate {
            try {
                if (canvas!=null && canvas.Visible && canvas.Follow() && canvas.Typing) canvas.Reveal(last);
                if(wheel!=null) wheel.Enable(Handle,canvas!=null && canvas.Visible);
            } catch(Exception e) { Fail(e); }
        };
        follow.Start();
        Text="GuideKit · Live";
        AutoScaleMode=AutoScaleMode.None;
        TopMost=true;
        FormBorderStyle=FormBorderStyle.None;
        StartPosition=FormStartPosition.Manual;
        ClientSize=new Size(Px(styles?742:zoom?578:allowRedraw?520:444),Px(47));
        var area=screen.WorkingArea;
        Location=new Point(area.Left+(dockLeft?Px(32):(area.Width-Width)/2),area.Bottom-Height-Px(18));
        ForeColor=Color.White;
        BackColor=Color.FromArgb(21,30,43);
        Font=new Font("Microsoft YaHei UI",Px(13),FontStyle.Regular,GraphicsUnit.Pixel);
        label.SetBounds(Px(12),0,Px(zoom?253:327),Height);
        label.TextAlign=ContentAlignment.MiddleLeft;
        label.ForeColor=Color.FromArgb(174,229,255);
        Controls.Add(label);
        var close=new Button {Text="清除并退出",FlatStyle=FlatStyle.Flat,BackColor=Color.FromArgb(45,69,91)};
        if (allowRedraw) {
            var again=new Button {Text="重画",FlatStyle=FlatStyle.Flat,BackColor=Color.FromArgb(24,102,174)};
            again.SetBounds(Px(340),Px(7),Px(68),Px(33));
            again.FlatAppearance.BorderSize=0;
            again.Click+=delegate {
                // Optional control channel. Only the sender can regenerate a scene.
                Console.Error.WriteLine("guidekit:redraw");
                Console.Error.Flush();
                Audit.Write("redraw_request",new {last});
            };
            Controls.Add(again);
        }
        if(zoom) {
            foreach(string caption in new[]{"缩小","原大","放大"}) {
                var button=new Button {Text=caption,Enabled=false,FlatStyle=FlatStyle.Flat,
                    BackColor=Color.FromArgb(24,102,174)};
                button.SetBounds(Px(269+scaleButtons.Count*67),Px(7),Px(61),Px(33));
                button.FlatAppearance.BorderSize=0;
                string action=caption=="缩小"?"-":caption=="放大"?"+":"=";
                button.Click+=delegate {Console.Error.WriteLine("guidekit:zoom"+action);Console.Error.Flush();};
                scaleButtons.Add(button);Controls.Add(button);
            }
        }
        if(styles) {
            foreach (string caption in new[]{"手写体","打字回复"}) {
                var button=new Button {Text=caption,FlatStyle=FlatStyle.Flat,
                    BackColor=Color.FromArgb(39,93,94)};
                button.SetBounds(Px(caption=="手写体"?471:550),Px(7),Px(caption=="手写体"?73:81),Px(33));
                button.FlatAppearance.BorderSize=0;
                string action=caption=="手写体"?"h":"t";
                button.Click+=delegate {Console.Error.WriteLine("guidekit:zoom"+action);Console.Error.Flush();};
                Controls.Add(button);
            }
        }
        close.SetBounds(Px(styles?638:zoom?474:allowRedraw?416:340),Px(7),Px(96),Px(33));
        close.FlatAppearance.BorderSize=0;
        close.Click+=delegate { Close(); };
        Controls.Add(close);
        Shown+=delegate {
            try {
                BeginSession();
            } catch(Exception e) { Fail(e); }
        };
        timer.Tick+=delegate {
            try {
                if (pipe.Failure!=null) throw pipe.Failure;
                int left=seconds-(int)age.Elapsed.TotalSeconds;
                if (pipe.Complete || left<=0 || !DisplayValid()) {EndSession();return;}
                label.Text=String.Format("GuideKit  ·  实时  ·  {0}  ·  {1} 笔   {2}:{3:00}",
                    state,canvas==null?0:canvas.Strokes,left/60,left%60);
                if (lesson) label.Text=String.Format("GuideKit   ·   {0}     {1}:{2:00}",
                    canvas!=null && canvas.Visible ? "新手引导" : "等待目标页面",left/60,left%60);
                if (zoom) {
                    bool available=canvas!=null && canvas.Visible && zoomFactor>0;
                    foreach (var button in scaleButtons) button.Enabled=available;
                    label.Text=String.Format("GuideKit   ·   {0}   {1}:{2:00}",
                        available?String.Format("选区 {0:0.##}×",zoomFactor):"等待定位",left/60,left%60);
                }
            } catch(Exception e) { Fail(e); }
        };
    }

    bool DisplayValid() {
        foreach(var now in Screen.AllScreens)
            if (now.DeviceName==screen.DeviceName)
                return now.Bounds==screen.Bounds && Native.Dpi(now)==dpi;
        return false;
    }

    string[] Present(List<LiveDelta> batch) {
        var d=batch[0];
        if (d.status=="error")
            return new[]{Audit.Codec.Serialize(new {d.seq,d.status,d.error,d.last_seq})};
        foreach(var packet in batch) {
            if (packet.status!="ok" || !packet.seq.HasValue || packet.seq.Value<=last ||
                  (packet.seq.Value!=last+1 && packet.op!="clear"))
                throw new InvalidOperationException("Inconsistent stream sequence");
            last=packet.seq.Value;
        }
        double start=Timing.Now();
        bool changed=false;
        if (d.op=="open") {
            if (canvas!=null || d.protocol!="guidekit.ink.v1")
                throw new InvalidOperationException("Invalid stream header");
            canvas=new LiveCanvas(screen,d.surface.clip,dpi/96f,binding,headless);
            state="已连接";
        } else {
            changed=canvas.Apply(batch);
            if (d.selection!=null) zoomFactor=d.selection.factor;
            if (d.op=="clear") zoomFactor=0;
            if (d.op=="cancel") state="已撤销当前笔";
            else if (d.selection!=null) state=String.Format("选区 {0:0.##}×",d.selection.factor);
            else if (d.op=="paint") state="彩色画笔";
            else if (d.op=="write") state="手写 "+canvas.Runs+" 段";
            else if (d.op=="clear") state="已清除";
            else if (d.op=="end") state="已抬笔";
            else state="追加 "+canvas.Count+" 点";
        }
        double sent=Timing.Now();
        if (headless && (d.op=="clear" || d.selection!=null || d.op=="write")) {
            Audit.Write("offscreen_pixels",new {last,d.op,ink_pixels=canvas.CountInkPixels(),
                control_visible=Native.IsWindowVisible(Handle),ink_visible=canvas.Visible});
        }
        double work=Math.Round(sent-start,3);
        ++batchId;
        if (d.op!="append" && (d.op!="paint" || batchId%50==0)) {
            Audit.Write("stream_event",new {d.op,last,batchId,canvas.Strokes,canvas.Active,canvas.Visible,canvas.Lettering,work});
            if (d.op!="open") canvas.Probe(probes,last,d.op);
        }
        return batch.ConvertAll(packet=>Audit.Codec.Serialize(new {packet.seq,packet.op,status="applied",
            batch=batchId,changed,completed_ms=Math.Round(sent,3),work_ms=work,
            active=canvas.Active,strokes=canvas.Strokes,points=canvas.Count,visible=canvas.Visible,
            lettering=canvas.Lettering,runs=canvas.Runs,dpr=dpi/96f})).ToArray();
    }

    void Fail(Exception e) {
        Environment.ExitCode=2;
        try {Audit.Write("error",e.ToString());} finally {EndSession();}
    }
    protected override void Dispose(bool disposing) {
        try {
            if (disposing) {
                timer.Dispose();
                follow.Dispose();
                if(wheel!=null) {wheel.Dispose();wheel=null;}
                if(binding!=null) binding.Dispose();
                if (canvas!=null) {
                    canvas.Dispose();
                    Audit.Write("stream_totals",new {last,batchId,canvas.Strokes,canvas.Runs});
                    canvas=null;
                }
                if (pipe!=null) {pipe.Dispose();pipe=null;}
            }
        } finally {base.Dispose(disposing);}
    }
}
