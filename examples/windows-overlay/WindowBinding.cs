using System;
using System.Diagnostics;
using System.Drawing;
using System.Runtime.InteropServices;

// Follow a single window in physical pixels. Never change its styles or
// parent, never attach input queues, and never look for another window by PID.
internal sealed class WindowBinding : IDisposable {
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
    readonly IntPtr hwnd;
    readonly uint pid;
    readonly Process process;
    readonly Rectangle display;
    readonly uint dpi;
    Size lastSize;
    Point last;
    bool blocked;
    internal WindowBinding(IntPtr hwnd,Rectangle display,uint dpi) {
        this.hwnd=hwnd;
        this.display=display;
        this.dpi=dpi;
        Native.GetWindowThreadProcessId(hwnd,out pid);
        process=Process.GetProcessById((int)pid);
        Audit.Write("bind",new {target=hwnd.ToInt64(),pid,dpi});
    }
    internal void Clear() {lastSize=Size.Empty;blocked=false;}

    internal bool Resolve(out Point origin) {
        origin=Point.Empty;
        uint current;
        Native.Edges e;
        if(blocked) return false;
        if (process.HasExited || Native.GetWindowThreadProcessId(hwnd,out current)==0 || current!=pid ||
            hwnd!=Native.GetForegroundWindow() || IsIconic(hwnd) || !Native.IsWindowVisible(hwnd) ||
            Native.GetDpiForWindow(hwnd)!=dpi || !Native.GetWindowRect(hwnd,out e)) return Block("window_or_focus");
        var size=new Size(e.right-e.left,e.bottom-e.top);
        // A maximized frame can extend several invisible border pixels outside the work area.
        var safe=display;
        safe.Inflate((int)dpi/5,(int)dpi/5);
        if (!safe.Contains(Rectangle.FromLTRB(e.left,e.top,e.right,e.bottom)) ||
            (!lastSize.IsEmpty && size!=lastSize)) return Block("extent");
        origin=new Point(e.left,e.top);
        if (lastSize.IsEmpty || last!=origin) {
            last=origin;
            lastSize=size;
            Audit.Write("follow",new {origin.X,origin.Y,size.Width,size.Height});
        }
        return true;
    }
    internal bool Block(string cause) {
        if (blocked) return false;
        blocked=true;
        Console.Error.WriteLine("guidekit:invalidate");
        Console.Error.Flush();
        Audit.Write("binding_invalid",new {cause});
        return false;
    }
    public void Dispose() {process.Dispose();}
}
