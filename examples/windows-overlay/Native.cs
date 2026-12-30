using System;
using System.ComponentModel;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

// The only HWNDs we modify belong to this process. All window and monitor
// coordinates below are physical pixels, including negative desktop origins.
internal static class Native
{
    internal const int Layered = 0x80000, Through = 0x20, Tool = 0x80, NoActivate = 0x08000000;
    internal const uint Exclude = 0x11;
    [StructLayout(LayoutKind.Sequential, Pack = 1)]
    internal struct Blend { public byte op, flags, alpha, format; }

    [DllImport("user32.dll", SetLastError=true)] internal static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
    [DllImport("user32.dll")] internal static extern IntPtr GetThreadDpiAwarenessContext();
    [DllImport("user32.dll")] internal static extern bool AreDpiAwarenessContextsEqual(IntPtr a, IntPtr b);
    [DllImport("user32.dll")] internal static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] internal static extern IntPtr MonitorFromPoint(Point point, uint flags);
    [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr monitor, int type, out uint x, out uint y);
    [DllImport("user32.dll")] internal static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] internal static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32.dll")] internal static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] internal static extern bool IsWindow(IntPtr hwnd);
    [DllImport("user32.dll")] internal static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] internal static extern int GetWindowLongW(IntPtr hwnd, int index);
    [DllImport("user32.dll", SetLastError=true)] internal static extern bool SetWindowDisplayAffinity(IntPtr hwnd, uint affinity);
    [DllImport("user32.dll", SetLastError=true)] internal static extern bool GetWindowDisplayAffinity(IntPtr hwnd, out uint affinity);
    [DllImport("user32.dll", SetLastError=true)] internal static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport("user32.dll", SetLastError=true)] internal static extern bool GetWindowRect(IntPtr hwnd, out Edges rect);
    [StructLayout(LayoutKind.Sequential)]
    internal struct Edges { public int left, top, right, bottom; }
    [DllImport("user32.dll", SetLastError=true)] static extern bool UpdateLayeredWindow(IntPtr hwnd, IntPtr dst,
        ref Point pos, ref Size size, IntPtr src, ref Point origin, uint key, ref Blend blend, uint flags);
    [DllImport("dwmapi.dll")] internal static extern int DwmFlush();
    [StructLayout(LayoutKind.Sequential)]
    struct LayerUpdate {
        public uint length;
        public IntPtr dst, position, size, src, origin;
        public uint key;
        public IntPtr blend;
        public uint flags;
        public IntPtr dirty;
    }
    [DllImport("user32.dll", SetLastError=true)]
    static extern bool UpdateLayeredWindowIndirect(IntPtr hwnd, ref LayerUpdate update);
    [DllImport("gdi32.dll", SetLastError=true)] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll", SetLastError=true)] static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [StructLayout(LayoutKind.Sequential)]
    struct DibHeader {
        internal int size,width,height;
        internal ushort planes,bits;
        internal int compression,imageSize,xResolution,yResolution,used,important;
    }
    [DllImport("gdi32.dll", SetLastError=true)]
    static extern IntPtr CreateDIBSection(IntPtr dc, ref DibHeader header, uint usage, out IntPtr pixels, IntPtr section, uint offset);

    // Reuse the same top-down premultiplied buffer during progressive drawing.
    internal sealed class Surface : IDisposable {
        IntPtr dc, image, old, ptr;
        IntPtr scratch;
        LayerUpdate update;
        bool full;
        internal bool Full { get { return full; } }
        internal IntPtr Bits { get { return ptr; } }
        internal readonly Bitmap Bitmap;
        internal Surface(Size size) {
            try {
                dc=CreateCompatibleDC(IntPtr.Zero);
                Require(dc!=IntPtr.Zero,"CreateCompatibleDC");
                var header=new DibHeader {size=40,width=size.Width,height=-size.Height,planes=1,bits=32};
                image=CreateDIBSection(dc,ref header,0,out ptr,IntPtr.Zero,0);
                Require(image!=IntPtr.Zero && ptr!=IntPtr.Zero,"CreateDIBSection");
                old=SelectObject(dc,image);
                Require(old!=IntPtr.Zero && old!=new IntPtr(-1),"SelectObject");
                Bitmap=new Bitmap(size.Width,size.Height,4*size.Width,
                    System.Drawing.Imaging.PixelFormat.Format32bppPArgb,ptr);
                // Stable native storage for BLENDFUNCTION, POINT, SIZE and RECT.
                scratch=Marshal.AllocHGlobal(36);
                update=new LayerUpdate {length=(uint)Marshal.SizeOf(typeof(LayerUpdate)),src=dc,
                    blend=scratch,origin=scratch+4,size=scratch+12,dirty=scratch+20,flags=2};
                Marshal.StructureToPtr(new Blend {alpha=255,format=1},scratch,false);
                Marshal.StructureToPtr(Point.Empty,update.origin,false);
                Marshal.StructureToPtr(size,update.size,false);
            } catch { Dispose(); throw; }
        }
        // Copy premultiplied bytes exactly, including antialiased edges. The
        // caller finishes its Graphics pass before committing or rolling back.
        internal void Transfer(Rectangle rect, byte[] committed, bool restore) {
            rect.Intersect(new Rectangle(Point.Empty,Bitmap.Size));
            for (int y=rect.Top; y<rect.Bottom; y++) {
                int offset=4*(y*Bitmap.Width+rect.Left);
                if (restore) Marshal.Copy(committed,offset,ptr+offset,rect.Width*4);
                else Marshal.Copy(ptr+offset,committed,offset,rect.Width*4);
            }
        }
        internal void Flush(IntPtr hwnd, Point position, Rectangle dirty) {
            // The initial full present has already established the position and extent.
            if (!full) {
                dirty.Intersect(new Rectangle(Point.Empty,Bitmap.Size));
                if (dirty.IsEmpty) return;
                var region=new Edges {left=dirty.Left,top=dirty.Top,right=dirty.Right,bottom=dirty.Bottom};
                Marshal.StructureToPtr(region,update.dirty,false);
                if (UpdateLayeredWindowIndirect(hwnd,ref update)) return;
                full=true;
                Audit.Write("full_fallback",Marshal.GetLastWin32Error());
            }
            Upload(hwnd,position);
        }
        internal void Upload(IntPtr hwnd, Point position) {
            var origin=Point.Empty;
            var size=Bitmap.Size;
            var blend=new Blend {alpha=255,format=1};
            Require(UpdateLayeredWindow(hwnd,IntPtr.Zero,ref position,ref size,dc,ref origin,0,ref blend,2),
                "UpdateLayeredWindow");
        }
        public void Dispose() {
            if (dc==IntPtr.Zero) return;
            if (Bitmap!=null) Bitmap.Dispose();
            if (scratch!=IntPtr.Zero) Marshal.FreeHGlobal(scratch);
            if (old!=IntPtr.Zero && old!=new IntPtr(-1)) SelectObject(dc,old);
            if (image!=IntPtr.Zero) DeleteObject(image);
            DeleteDC(dc); dc=IntPtr.Zero;
        }
    }

    internal static void Require(bool ok, string method)
    {
        if (!ok) throw new Win32Exception(Marshal.GetLastWin32Error(), method + " failed");
    }

    internal static void InitDpi()
    {
        IntPtr pmv2 = new IntPtr(-4);
        if (!AreDpiAwarenessContextsEqual(GetThreadDpiAwarenessContext(), pmv2))
            Require(SetProcessDpiAwarenessContext(pmv2), "Per-monitor DPI v2");
    }

    internal static uint Dpi(Screen screen)
    {
        uint x, y;
        IntPtr monitor = MonitorFromPoint(screen.Bounds.Location, 0);
        if (monitor == IntPtr.Zero || GetDpiForMonitor(monitor, 0, out x, out y) != 0 || x != y || x == 0)
            throw new InvalidOperationException("Cannot resolve display DPI");
        return x;
    }

    internal static void Present(IntPtr hwnd, Bitmap bitmap, Point pos)
    {
        IntPtr dc = CreateCompatibleDC(IntPtr.Zero);
        Require(dc != IntPtr.Zero, "CreateCompatibleDC");
        IntPtr image = IntPtr.Zero, previous = IntPtr.Zero;
        try {
            image = bitmap.GetHbitmap(Color.FromArgb(0));
            previous = SelectObject(dc, image);
            Require(previous != IntPtr.Zero && previous != new IntPtr(-1), "SelectObject");
            var blend = new Blend { alpha=255, format=1 }; // AC_SRC_OVER, AC_SRC_ALPHA
            var origin = Point.Empty;
            var size = bitmap.Size;
            Require(UpdateLayeredWindow(hwnd, IntPtr.Zero, ref pos, ref size, dc, ref origin, 0, ref blend, 2),
                "UpdateLayeredWindow");
        } finally {
            if (previous != IntPtr.Zero && previous != new IntPtr(-1)) SelectObject(dc, previous);
            if (image != IntPtr.Zero) DeleteObject(image);
            DeleteDC(dc);
        }
    }
}
