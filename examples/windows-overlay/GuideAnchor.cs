// Read-only accessibility adapter for a user-selected Chrome window.
// No input, URL navigation, screen capture or writes to the target application.
using System;
using System.Diagnostics;
using System.Threading.Tasks;
using System.IO;
using System.Windows;
using System.Windows.Automation;
using System.Web.Script.Serialization;
using System.Runtime.InteropServices;

public sealed class Route {
    public string page, href, name, contains, step, scroll, disclosure;
}
internal static class GuideAnchor {
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w,out uint pid);
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w,out Edges r);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(System.Drawing.Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd,uint flags);
    [StructLayout(LayoutKind.Sequential)]
    struct Edges { internal int left,top,right,bottom; }
    static readonly JavaScriptSerializer json=new JavaScriptSerializer();
    static IntPtr window;
    static uint owner;
    static Route[] routes;
    static AutomationElement priorDoc,priorTarget,priorButton;
    static string priorUrl;
    static long nextRefresh;
    static readonly VerificationGate verification=new VerificationGate();
    static int generation;
    // There is at most one redundant document walk. Its result cannot
    // authorize a different page generation or revive an expired check.
    internal sealed class VerificationGate {
        Task<bool> task;
        long deadline;
        int epoch;
        bool timedOut;
        internal bool Busy { get {return task!=null;} }
        internal void Begin(int version,Func<bool> work) {
            if(Busy) throw new InvalidOperationException("Duplicate verification");
            epoch=version;
            deadline=Stopwatch.GetTimestamp()+Stopwatch.Frequency;
            timedOut=false;
            task=Task.Run(work);
        }
        internal bool Allows(int version) {
            if (!Busy) return true;
            if(Stopwatch.GetTimestamp()>=deadline) timedOut=true;
            if(!task.IsCompleted) return !timedOut;
            bool valid=task.Status==TaskStatus.RanToCompletion && task.Result;
            if(task.IsFaulted) Console.Error.WriteLine(task.Exception.GetBaseException().GetType().Name);
            task=null;
            return !timedOut && (version!=epoch || valid);
        }
        internal bool Join(int timeout) {return !Busy || task.Wait(timeout);}
    }
    static readonly CacheRequest properties=CreateProperties();
    static CacheRequest CreateProperties() {
        var request=new CacheRequest {TreeScope=TreeScope.Element};
        request.Add(AutomationElement.NameProperty);
        request.Add(AutomationElement.IsOffscreenProperty);
        request.Add(AutomationElement.BoundingRectangleProperty);
        request.Add(ValuePattern.ValueProperty);
        return request;
    }
    static string SnapshotUrl(AutomationElement sample) {
        return Canonical(sample.GetCachedPropertyValue(ValuePattern.ValueProperty,true) as string);
    }
    static AutomationElement FindDocument() {
        return AutomationElement.FromHandle(window).FindFirst(
            TreeScope.Descendants,TypeIs(ControlType.Document));
    }
    // A full tree walk is a redundant check of document identity. Never
    // let it stop live URL, visibility, target geometry or hit testing.
    static void CheckDocument(AutomationElement document,long now) {
        if (!verification.Busy && now>=nextRefresh) {
            nextRefresh=now+Stopwatch.Frequency;
            verification.Begin(generation,delegate {
                long t=Stopwatch.GetTimestamp();
                try {
                    if (!InScope()) return false;
                    var active=FindDocument();
                    return active!=null && Automation.Compare(document,active);
                } catch(Exception) {return false;}
                finally {
                    double duration=(Stopwatch.GetTimestamp()-t)*1000.0/Stopwatch.Frequency;
                    if(duration>=35)
                        Console.Error.WriteLine("background_lookup_ms "+Math.Round(duration,2));
                }
            });
        }
    }
    static long started,prior;
    static string slowest;
    static double worst;
    static bool rescanning;
    static void Lap(string stage) {
        long now=Stopwatch.GetTimestamp();
        double elapsed=(now-prior)*1000.0/Stopwatch.Frequency;
        if(elapsed>worst) {worst=elapsed;slowest=stage;}
        prior=now;
    }
    static void SendSample(object state) {
        Lap("window_and_hit");
        var ended=Stopwatch.GetTimestamp();
        double ms=(ended-started)*1000.0/Stopwatch.Frequency;
        MotionSignals.Emit(json.Serialize(state));
        if(ms>=35) Console.Error.WriteLine(json.Serialize(new {utc=DateTime.UtcNow.ToString("o"),
            elapsed_ms=Math.Round(ms,2),stage=slowest,stage_ms=Math.Round(worst,2),rescanning}));
    }
    static void Reset() {
        generation++;
        priorDoc=priorTarget=priorButton=null;
        priorUrl=null;
    }
    static bool InScope() {
        uint current;
        return GetForegroundWindow()==window && GetWindowThreadProcessId(window,out current)!=0 && current==owner;
    }
    static string Canonical(string value) {
        return (value??"").TrimEnd('/');
    }
    static string Link(AutomationElement element) {
        return Canonical(element.GetCurrentPropertyValue(ValuePattern.ValueProperty,true) as string);
    }
    static Condition TypeIs(ControlType t) {
        return new PropertyCondition(AutomationElement.ControlTypeProperty,t);
    }
    static bool OnScreen(Rect bounds,Rect page) {
        return !bounds.IsEmpty && bounds.Width>0 && bounds.Height>0 && page.Contains(bounds);
    }
    static object Observe() {
        if (MotionSignals.Ended) return new {state="destroyed"};
        if (IsIconic(window)) { Reset(); return new {state="minimized"}; }
        if (!InScope() || !IsWindowVisible(window)) { Reset(); return new {state="inactive"}; }
        Edges before;
        if(!GetWindowRect(window,out before)) return new {state="unsettled"};
        long now=Stopwatch.GetTimestamp();
        // Re-read live bounds on the cached element between full searches.
        // Never reuse its old rectangle. Revalidate the URL on every read.
        rescanning=priorDoc==null;
        Lap("scope");
        var doc=priorDoc ?? FindDocument();
        Lap("document_lookup");
        if(doc==null) { Reset(); return new {state="no_document"}; }
        CheckDocument(doc,now);
        var info=doc.GetUpdatedCache(properties);
        var url=SnapshotUrl(info);
        if (info.Cached.IsOffscreen) {Reset();return new {state="document_hidden"};}
        if (priorDoc==null || priorUrl!=url) {
            Reset(); priorUrl=url;priorDoc=doc;
            nextRefresh=now+Stopwatch.Frequency;
        }
        var page=info.Cached.BoundingRectangle;
        Lap("document_properties");
        var rule=Array.Find(routes,route=>String.Equals(Canonical(route.page),url,StringComparison.OrdinalIgnoreCase));
        if(rule==null || page.IsEmpty) return new {state="other_page",has_url=url.Length>0};
        var target=priorTarget;
        if (target==null) {
            var match=new AndCondition(TypeIs(ControlType.Hyperlink),
                new PropertyCondition(ValuePattern.ValueProperty,rule.href,PropertyConditionFlags.IgnoreCase));
            target=doc.FindFirst(TreeScope.Descendants,match);
        }
        if(target==null && rule.name!=null) {
            var byName=doc.FindFirst(TreeScope.Descendants,new AndCondition(TypeIs(ControlType.Hyperlink),
                new PropertyCondition(AutomationElement.NameProperty,rule.name,PropertyConditionFlags.IgnoreCase)));
            if(byName!=null && String.Equals(Link(byName),Canonical(rule.href),StringComparison.OrdinalIgnoreCase))
                target=byName;
        }
        Lap("link_lookup");
        var link=target==null?null:target.GetUpdatedCache(properties);
        if (link!=null && ((rule.name!=null &&
            !String.Equals(link.Cached.Name,rule.name,StringComparison.OrdinalIgnoreCase)) ||
            (rule.contains!=null && link.Cached.Name.IndexOf(rule.contains,StringComparison.OrdinalIgnoreCase)<0) ||
            !String.Equals(SnapshotUrl(link),Canonical(rule.href),StringComparison.OrdinalIgnoreCase)))
            target=link=null;
        priorTarget=target;
        Lap("link_identity");

        Rect box=link==null ? Rect.Empty : link.Cached.BoundingRectangle;
        string step=rule.step;
        bool visible=link!=null && !link.Cached.IsOffscreen && OnScreen(box,page);
        bool disclosure=false;
        if (!visible) {
            if (rule.scroll==null) return new {state="no_anchor",step,found=target!=null};
            step=rule.scroll;
            box=Rect.Empty;
            if (rule.disclosure!=null) {
                var button=priorButton ?? doc.FindFirst(TreeScope.Descendants,new AndCondition(TypeIs(ControlType.Button),
                    new PropertyCondition(AutomationElement.NameProperty,rule.disclosure)));
                priorButton=button;
                if (button!=null && !button.Current.IsOffscreen && OnScreen(button.Current.BoundingRectangle,page)) {
                    object exp;
                    if(button.TryGetCurrentPattern(ExpandCollapsePattern.Pattern,out exp)
                         && ((ExpandCollapsePattern)exp).Current.ExpandCollapseState==ExpandCollapseState.Collapsed) {
                        disclosure=true; box=button.Current.BoundingRectangle;
                    }
                }
            }
        }
        Lap("link_bounds");
        if (!InScope() || Link(doc)!=url) return new {state="changed"};
        Lap("document_recheck");
        // UIA screen coordinates and HWND translation can change concurrently.
        // Read the current rectangle again instead of treating translation as scrolling.
        if (visible && (Stopwatch.GetTimestamp()-started)>Stopwatch.Frequency/60) {
            box=target.Current.BoundingRectangle;
            page=doc.Current.BoundingRectangle;
        }
        Lap("bounds_recheck");
        if (!box.IsEmpty && !OnScreen(box,page)) return new {state="changed"};
        Edges r;
        if(!GetWindowRect(window,out r)) return new {state="unsettled"};
        if (r.right-r.left!=before.right-before.left || r.bottom-r.top!=before.bottom-before.top)
            return new {state="resizing"};
        // A coherent page and target can have been read anywhere along a
        // pure translation. Retry a torn read without extending its lease.
        if (r.left!=before.left || r.top!=before.top) return new {state="retry"};
        if(page.Left<r.left || page.Top<r.top || page.Right>r.right+1 || page.Bottom>r.bottom+1)
            return new {state="unsettled"};
        if(!box.IsEmpty) {
            var hit=WindowFromPoint(new System.Drawing.Point((int)(box.X+box.Width/2),(int)(box.Y+box.Height/2)));
            if(GetAncestor(hit,2)!=window) return new {state="occluded"};
        }
        return new {state="matched",step,disclosure,extent=new[]{r.right-r.left,r.bottom-r.top},
            page=new[]{page.X-r.left,page.Y-r.top,page.Width,page.Height},
            box=box.IsEmpty?null:new[]{box.X-r.left,box.Y-r.top,box.Width,box.Height}};
    }
    [MTAThread]
    static int Main(string[] args) {
        if(args.Length==1 && args[0]=="--verify-isolated") return AnchorFixture.Run();
        if (args.Length!=2) return 2;
        SetProcessDpiAwarenessContext(new IntPtr(-4));
        window=new IntPtr(long.Parse(args[0]));
        GetWindowThreadProcessId(window,out owner);
        if (owner==0 || Process.GetProcessById((int)owner).ProcessName!="chrome") return 2;
        routes=json.Deserialize<Route[]>(File.ReadAllText(args[1]));
        using(var targetProcess=Process.GetProcessById((int)owner))
        using(var signals=new MotionSignals(window,owner)) {
            while(Console.ReadLine()!=null) {
                if(targetProcess.HasExited || MotionSignals.Ended) break;
                prior=started=Stopwatch.GetTimestamp();
                worst=0;rescanning=false;
                try {
                    if (!verification.Allows(generation)) {
                        Reset();
                        SendSample(new {state="document_unverified"});
                    } else {
                        var sample=Observe();
                        if(!verification.Allows(generation)) {
                            Reset();
                            SendSample(new {state="document_unverified"});
                        } else SendSample(sample);
                    }
                }
                catch(Exception ex) {
                    Reset();
                    MotionSignals.Emit(json.Serialize(new {state="unavailable",code=ex.GetType().Name}));
                }
            }
        }
        Console.Error.WriteLine("GuideAnchor background verification completed: "+verification.Join(500));
        return 0;
    }
}
