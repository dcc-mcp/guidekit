using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;

public sealed class Sweep {
    public PointF from,to;
    public float width;
    public string color;
}
public sealed class Selection {
    public int interval_ms;
    public bool instant;
    public RectangleF bounds;
    public float factor,radius;
    public string background,border;
    public Mark[] lines;
}

public sealed class LiveDelta {
    public string status,op,error,color,protocol,tool,id;
    public ulong? seq;
    public ulong last_seq;
    public float width;
    public string text;
    public float font_size;
    public bool interrupted;
    public PointF position;
    public PointF[] points;
    public PointF[][] cubics;
    public Dab[] dabs;
    public InkPt[] ink;
    public Sweep[] strokes;
    public Selection selection;
    public Frame surface;
}

// One Rust process for the whole session. Bound the handoff and leave the
// window thread free even if the sender stops reading acknowledgements.
internal sealed class LivePipe : IDisposable {
    readonly BlockingCollection<LiveDelta> input=new BlockingCollection<LiveDelta>(128);
    readonly Process cli;
    readonly SynchronizationContext ui;
    readonly Func<List<LiveDelta>,string[]> present;
    readonly List<Thread> workers=new List<Thread>();
    volatile bool stopped;
    internal volatile bool Complete;
    internal volatile Exception Failure;

    internal LivePipe(Func<List<LiveDelta>,string[]> present) {
        this.present=present;
        ui=SynchronizationContext.Current;
        if (ui==null) throw new InvalidOperationException("No UI dispatcher");
        cli=Process.Start(new ProcessStartInfo(Path.Combine(Audit.Folder,"guidekit.exe"),"stream") {
            CreateNoWindow=true,UseShellExecute=false,RedirectStandardInput=true,
            RedirectStandardOutput=true,StandardOutputEncoding=Encoding.UTF8
        });
        Audit.Write("stream_cli",new {cli_pid=cli.Id,identity=Audit.Identity(cli),
            parent_pid=Audit.Pid,argument="stream",cwd=Environment.CurrentDirectory});
        Worker(Feed);
        Worker(Read);
        Worker(Dispatch);
    }

    void Worker(Action action) {
        var worker=new Thread(delegate() {
            try { action(); }
            catch(Exception e) { if (!stopped) Failure=e; }
        }) {IsBackground=true,Name="GuideKit."+action.Method.Name};
        workers.Add(worker);
        worker.Start();
    }

    void Feed() {
        var data=new byte[8192];
        using(var source=Console.OpenStandardInput())
        using(var sink=cli.StandardInput.BaseStream) {
            int n;
            while(!stopped && (n=source.Read(data,0,data.Length))!=0) {
                sink.Write(data,0,n);
                sink.Flush();
            }
        }
    }

    void Read() {
        var json=new JavaScriptSerializer();
        string line;
        while(!stopped && (line=cli.StandardOutput.ReadLine())!=null)
            input.Add(json.Deserialize<LiveDelta>(line));
        if (!stopped) {
            cli.WaitForExit();
            if (cli.ExitCode!=0) throw new IOException("GuideKit stream failed");
            input.CompleteAdding();
        }
    }

    // One reader owns pending. Drain it even when the queue has completed.
    // Re-enqueuing a barrier would reorder it behind later arrivals.
    internal static IEnumerable<List<LiveDelta>> ReadBatches(
        BlockingCollection<LiveDelta> queue, Action beforeMerge) {
        LiveDelta pending=null;
        while(true) {
            LiveDelta head=pending;
            pending=null;
            if(head==null && !queue.TryTake(out head,Timeout.Infinite)) yield break;
            var batch=new List<LiveDelta>{head};
            if(head.op=="append") {
                beforeMerge();
                int n=head.points.Length;
                LiveDelta candidate;
                while(batch.Count<32 && n<1024 && queue.TryTake(out candidate)) {
                    if(candidate.op!="append" || candidate.points.Length>1024-n) {
                        pending=candidate;
                        break;
                    }
                    batch.Add(candidate);
                    n+=candidate.points.Length;
                }
            }
            yield return batch;
        }
    }

    static void WaitForDisplay() {
        if (Native.DwmFlush()!=0) Thread.Sleep(12);
    }

    void Dispatch() {
        using(var sink=new StreamWriter(Console.OpenStandardOutput(),new UTF8Encoding(false))) {
            foreach(var batch in ReadBatches(input,WaitForDisplay)) {
                if (stopped) return;
                string[] answers=null;
                ui.Send(delegate { if (!stopped) answers=present(batch); },null);
                if (answers==null) return;
                foreach(string answer in answers) sink.WriteLine(answer);
                sink.Flush();
            }
        }
        Complete=true;
    }

    public void Dispose() {
        if (stopped) return;
        stopped=true;
        input.CompleteAdding();
        try { cli.StandardInput.BaseStream.Close(); } catch (ObjectDisposedException) {}
        bool forced=!cli.WaitForExit(750);
        if (forced) {
            // Only our own child, after giving EOF a chance to drain.
            cli.Kill();
            if(!cli.WaitForExit(1500)) throw new TimeoutException("Owned CLI did not exit");
        }
        var states=workers.ConvertAll(t=>new {name=t.Name,managed_id=t.ManagedThreadId,
            joined=t.Join(Complete?250:0),alive=t.IsAlive});
        Audit.Write("stream_closed",new {cli_pid=cli.Id,code=cli.ExitCode,forced,
            exited_utc=cli.ExitTime.ToUniversalTime().ToString("o"),workers=states});
        cli.Dispose();
    }
}
