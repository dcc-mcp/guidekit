using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

// Subscribe to accessibility notifications from just the selected Chrome
// process. No mouse or keyboard hook, no injected code and no input events.
internal sealed class MotionSignals : IDisposable {
    delegate void WinEvent(IntPtr hook,uint type,IntPtr hwnd,int obj,int child,uint thread,uint time);
    [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint first,uint last,
        IntPtr module,WinEvent handler,uint pid,uint thread,uint flags);
    [DllImport("user32.dll")] static extern bool UnhookWinEvent(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsChild(IntPtr parent,IntPtr child);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();

    readonly WinEvent handler;
    readonly IntPtr window;
    readonly uint owner;
    readonly Thread pump;
    readonly ManualResetEvent ready=new ManualResetEvent(false);
    readonly List<IntPtr> hooks=new List<IntPtr>();
    static readonly object output=new object();
    Control dispatcher;

    internal static void Emit(string line) {
        lock(output) {
            Console.WriteLine(line);
            Console.Out.Flush();
        }
    }
    internal MotionSignals(IntPtr target,uint pid) {
        window=target;
        owner=pid;
        handler=Changed;
        pump=new Thread(Loop) {IsBackground=true};
        pump.SetApartmentState(ApartmentState.STA);
        pump.Start();
        ready.WaitOne();
    }

    void Listen(uint first,uint last) {
        var hook=SetWinEventHook(first,last,IntPtr.Zero,handler,owner,0,0);
        if(hook!=IntPtr.Zero) hooks.Add(hook);
    }

    void Loop() {
        using(dispatcher=new Control()) {
            dispatcher.CreateControl();
            try {
                Listen(0x8015,0x8015); // EVENT_OBJECT_CONTENTSCROLLED
                Listen(0x12,0x13);     // EVENT_SYSTEM_SCROLLINGSTART / END
                Listen(0x8001,0x8001); // exact window destruction
                Console.Error.WriteLine("GuideAnchor callbacks registered: "+hooks.Count+"/3; pump managed_id="+
                    Thread.CurrentThread.ManagedThreadId);
                ready.Set();
                Application.Run();
            } finally {
                int released=0;
                foreach(var hook in hooks) if(UnhookWinEvent(hook)) released++;
                Console.Error.WriteLine("GuideAnchor callbacks released: "+released+"/"+hooks.Count);
                ready.Set();
            }
        }
    }

    void Changed(IntPtr hook,uint type,IntPtr hwnd,int obj,int child,uint thread,uint time) {
        if (type==0x8001) {
            if (hwnd==window && obj==0 && child==0) Ended=true;
            return;
        }
        if (GetForegroundWindow()!=window || (hwnd!=window && !IsChild(window,hwnd))) return;
        double now=1000.0*Stopwatch.GetTimestamp()/Stopwatch.Frequency;
        try {
            Emit("{\"state\":\"motion\",\"code\":"+type+",\"signal_ms\":"+
                 now.ToString("F3",CultureInfo.InvariantCulture)+"}");
        } catch(System.IO.IOException) { Application.ExitThread(); }
    }

    internal static volatile bool Ended;
    public void Dispose() {
        if(pump.IsAlive && !dispatcher.IsDisposed)
            dispatcher.BeginInvoke(new Action(Application.ExitThread));
        bool joined=pump.Join(1000);
        Console.Error.WriteLine("GuideAnchor event thread stopped: "+joined);
        ready.Dispose();
    }
}
