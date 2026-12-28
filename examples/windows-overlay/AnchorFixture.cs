using System;
using System.Diagnostics;
using System.Threading;
using System.Runtime.InteropServices;
using System.Windows.Automation;
using System.Windows.Forms;

// Isolated pipe/provider tests. No caller-supplied HWND, browser, desktop
// enumeration, input registration, files, or live page data in this mode.
internal static class AnchorFixture {
    [DllImport("user32.dll")] static extern bool IsWindow(IntPtr window);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    static readonly ManualResetEvent ready=new ManualResetEvent(false);
    static readonly ManualResetEvent release=new ManualResetEvent(false);
    static IntPtr hwnd;
    static int arm;
    static volatile bool delayed;
    static Control control;
    static void Record(string message) {
        Console.Error.WriteLine(DateTime.UtcNow.ToString("o")+" fixture "+message);
        Console.Error.Flush();
    }

    sealed class Hidden : Control {
        protected override void SetVisibleCore(bool visible) {
            if (visible) throw new InvalidOperationException("Fixture cannot become visible");
            base.SetVisibleCore(false);
        }
        protected override void WndProc(ref Message m) {
            if (m.Msg==0x003d && Interlocked.Exchange(ref arm,0)==1) { // WM_GETOBJECT
                delayed=true;
                Record("provider_enter");
                if(!release.WaitOne(8000)) Record("provider_safety_timeout");
                Record("provider_leave");
            }
            base.WndProc(ref m);
        }
    }

    static void Pump() {
        using(control=new Hidden()) {
            control.Visible=false;
            hwnd=control.Handle;
            Record("hidden_control visible="+IsWindowVisible(hwnd)+" managed_id="+Thread.CurrentThread.ManagedThreadId);
            ready.Set();
            Application.Run();
        }
        Record("hidden_control_disposed gone="+!IsWindow(hwnd));
    }

    static bool Query() {
        Record("uia_call_start");
        Interlocked.Exchange(ref arm,1);
        var origin=AutomationElement.FromHandle(hwnd);
        var result=origin.GetCurrentPropertyValue(AutomationElement.NameProperty,true);
        Record("uia_call_return delayed="+delayed+" property_read="+(result!=null));
        return delayed;
    }

    static void Send(int x) {
        // Synthetic document geometry only. Never publish the hidden provider
        // as a real Chrome target.
        MotionSignals.Emit("{\"state\":\"matched\",\"step\":\"choose\",\"disclosure\":false,"+
            "\"page\":[0,0,720,480],\"extent\":[720,480],\"box\":["+x+",220,120,24]}");
    }

    static bool TestVerification() {
        var gate=new GuideAnchor.VerificationGate();
        var timer=Stopwatch.StartNew();
        gate.Begin(1,Query);
        while(gate.Allows(1) && gate.Busy && timer.ElapsedMilliseconds<1500) Thread.Sleep(4);
        bool quarantined=gate.Busy && delayed && !gate.Allows(1) && !gate.Allows(2);
        Record("background_timeout elapsed_ms="+timer.ElapsedMilliseconds+" quarantined="+quarantined);
        release.Set();
        if(!gate.Join(3000)) return false;
        bool discarded=!gate.Allows(2);
        Record("background_late_discarded="+discarded);
        return quarantined && discarded && !gate.Busy;
    }

    internal static int Run() {
        var thread=new Thread(Pump) {IsBackground=true};
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        if(!ready.WaitOne(2000)) return 3;
        try {
            using(var current=Process.GetCurrentProcess())
            using(var signals=new MotionSignals(hwnd,(uint)current.Id)) {
                Record("ready pid="+current.Id+" created="+current.StartTime.ToUniversalTime().ToString("o"));
                string request;
                int position=70;
                while ((request=Console.ReadLine())!=null) {
                    switch (request) {
                    case "observe": Send(position); break;
                    case "quiet":
                    case "stubborn":
                        // Keep stdout open. The client must expire ink while
                        // readline blocks, then close our input independently.
                        Record("quiet_start");
                        if(Console.ReadLine()!=null) return 4;
                        Record("stdin_eof");
                        if (request=="stubborn") {
                            Record("ignore_eof");
                            Thread.Sleep(15000);
                        }
                        return 0;
                    case "late":
                    case "late-motion":
                        bool motion=request=="late-motion";
                        var unblock=new Thread(delegate() {
                            if(motion) {
                                Thread.Sleep(45);
                                MotionSignals.Emit("{\"state\":\"motion\",\"code\":19}");
                            }
                            Thread.Sleep(650);
                            Record("release_provider");
                            release.Set();
                        }) {IsBackground=true};
                        unblock.Start();
                        bool seen=Query();
                        if(!unblock.Join(2000) || !seen) return 5;
                        Record("emit_late_old_box");
                        Send(position);
                        position=240;
                        break;
                    case "hang-uia":
                        Query(); // Only the eight-second safety cap can unblock it.
                        Record("unexpected_completion");
                        return 6;
                    case "async":
                        if(!TestVerification()) return 7;
                        position=240;
                        Send(position);
                        break;
                    default: return 2;
                    }
                }
                Record("stdin_eof");
            }
        } finally {
            release.Set();
            control.BeginInvoke(new Action(Application.ExitThread));
            Record("provider_join="+thread.Join(1500));
            ready.Dispose();
            release.Dispose();
        }
        return 0;
    }
}
