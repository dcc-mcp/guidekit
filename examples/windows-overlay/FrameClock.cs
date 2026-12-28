using System;
using System.Diagnostics;
using System.Threading;

// Wait away from the window thread. Coalesce missed refreshes instead of
// accumulating drawing work in the same queue as Clear and Exit.
internal sealed class FrameClock : IDisposable {
    readonly SynchronizationContext ui;
    readonly SendOrPostCallback tick;
    volatile bool stopped, paused;
    int pending;
    internal FrameClock(Action action) {
        ui=SynchronizationContext.Current;
        if (ui==null) throw new InvalidOperationException("A Windows message loop is required");
        tick=delegate {
            try { if (!stopped && !paused) action(); }
            finally { Interlocked.Exchange(ref pending,0); }
        };
        new Thread(Loop) { IsBackground=true, Name="GuideKit frame clock" }.Start();
    }

    void Loop() {
        var wait=new Stopwatch();
        while(!stopped) {
            if (paused) { Thread.Sleep(25); continue; }
            wait.Restart();
            // Some virtual desktops have no usable compositor clock.
            if (Native.DwmFlush()!=0 || wait.Elapsed.TotalMilliseconds<2) Thread.Sleep(12);
            if (stopped || paused || Interlocked.Exchange(ref pending,1)!=0) continue;
            try { ui.Post(tick,null); }
            catch (InvalidOperationException) { return; } // Dispatcher left.
        }
    }
    internal void Pause(bool value) { paused=value; }
    public void Dispose() { stopped=true; }
}
