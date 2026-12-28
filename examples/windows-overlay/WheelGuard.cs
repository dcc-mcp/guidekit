using System;
using System.Runtime.InteropServices;

// Optional early invalidation for an active window-bound lesson. A raw
// mouse notification cannot block or modify input. Read only the wheel flags.
// Never activate this subscription for ordinary drawing or other apps.
internal sealed class WheelGuard : IDisposable {
    [StructLayout(LayoutKind.Sequential)]
    struct Device { internal ushort page,usage; internal uint flags; internal IntPtr hwnd; }
    [DllImport("user32.dll")] static extern bool RegisterRawInputDevices(ref Device device,uint n,uint size);
    [DllImport("user32.dll")] static extern uint GetRawInputData(IntPtr h,uint cmd,IntPtr data,ref uint size,uint header);
    readonly IntPtr target;
    readonly IntPtr buffer=Marshal.AllocHGlobal(128);
    bool on;
    internal WheelGuard(IntPtr target) { this.target=target; }
    internal void Enable(IntPtr receiver,bool shown) {
        bool need=shown && Native.GetForegroundWindow()==target;
        if(need==on) return;
        var d=new Device{page=1,usage=2,flags=need?0x100u:1u,hwnd=need?receiver:IntPtr.Zero};
        bool success=RegisterRawInputDevices(ref d,1,(uint)Marshal.SizeOf(typeof(Device)));
        if (success) on=need;
        Audit.Write("wheel_subscription",new {need,on,success});
    }
    internal bool Wheel(IntPtr data) {
        if (!on || Native.GetForegroundWindow()!=target) return false;
        uint n=128;
        uint header=(uint)(8+2*IntPtr.Size);
        uint read=GetRawInputData(data,0x10000003,buffer,ref n,header);
        return read>=header+8 && read<=128 && Marshal.ReadInt32(buffer)==0 &&
            (Marshal.ReadInt16(buffer,(int)header+4)&0xC00)!=0;
    }
    public void Dispose() {
        Enable(IntPtr.Zero,false);
        Marshal.FreeHGlobal(buffer);
    }
}
