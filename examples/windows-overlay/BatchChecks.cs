using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;

// Same batch reader as LivePipe.Dispatch, with a deterministic production
// point at the compositor wait. No sleeps, display timing or competing readers.
internal static class BatchChecks {
    static LiveDelta Packet(string op,int n=1) {
        return new LiveDelta {op=op, status=op==null?"error":"ok",
            points=op=="append"?new PointF[n]:null};
    }

    static void Check(bool ok,string what) {
        if(!ok) throw new InvalidOperationException("Batch check: "+what);
    }

    static int Exercise(LiveDelta[] events,int cuts,bool duringWait) {
        using(var queue=new BlockingCollection<LiveDelta>()) {
            int written=0,received=0,batches=0;
            Action produce=delegate {
                if (written==events.Length) return;
                do {
                    queue.Add(events[written++]);
                } while(written<events.Length && (cuts & (1<<(written-1)))==0);
                if (written==events.Length) queue.CompleteAdding();
            };
            produce();
            foreach(var batch in LivePipe.ReadBatches(queue,delegate {if(duringWait) produce();})) {
                Check(batch.Count>=1 && batch.Count<=32,"size");
                Check(batch.Count==1 || batch.All(x=>x.op=="append"),"non-append merged");
                foreach(var d in batch) {
                    Check(received<events.Length && Object.ReferenceEquals(events[received],d),
                        "lost, duplicated or reordered event at "+received);
                    received++;
                }
                batches++;
                produce();
            }
            Check(received==events.Length && written==received && queue.IsCompleted,"unfinished input at EOF");
            return batches;
        }
    }

    internal static int VerifyOrder() {
        int runs=0;
        foreach(var next in new[]{"end","cancel","clear","write","begin","paint","panel","reply","resize",null}) {
            // Both elements queued, including the barrier, before the first
            // dequeue. The barrier may be the very last item in the pipe.
            Check(Exercise(new[]{Packet("append"),Packet(next)},0,false)==2,"trailing barrier");
            runs++;
            var events=new[]{Packet("append"),Packet("append"),Packet(next),Packet("append"),
                Packet("cancel"),Packet("append"),Packet("clear"),Packet("end")};
            for(int cuts=0;cuts<(1<<(events.Length-1));cuts++) {
                Exercise(events,cuts,false);
                Exercise(events,cuts,true);
                runs+=2;
            }
        }
        foreach(int n in new[]{31,32,33,64,65}) {
            var packets=Enumerable.Range(0,n).Select(i=>Packet("append")).Concat(new[]{Packet("end")}).ToArray();
            Check(Exercise(packets,0,false)==(n+31)/32+1,"32-event limit");
            runs++;
        }
        return runs;
    }

    internal static void VerifyPointBudget() {
        using(var queue=new BlockingCollection<LiveDelta>()) {
            foreach(int count in new[]{256,256,256,255,256,1}) queue.Add(Packet("append",count));
            queue.Add(Packet("clear"));
            queue.CompleteAdding();
            var batches=LivePipe.ReadBatches(queue,delegate {}).ToList();
            var sizes=batches.Select(b=>b.Sum(d=>d.points==null?0:d.points.Length)).ToArray();
            Check(sizes.SequenceEqual(new[]{1023,257,0}) && batches.Last().Single().op=="clear",
                "1024 point boundary: "+String.Join(",",sizes));
        }
    }
}
