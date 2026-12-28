using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;

// No file I/O in the frame loop. Record completed UpdateLayeredWindow calls,
// not compositor presents or monitor refreshes.
internal sealed class Timing {
    readonly List<double> intervals=new List<double>(), paints=new List<double>(), submits=new List<double>();
    readonly List<double> lifts=new List<double>(), travel=new List<double>();
    int prior=-1;
    double last;
    internal static double Now() { return Stopwatch.GetTimestamp()*1000.0/Stopwatch.Frequency; }

    internal void Add(int stroke,double begin,double rasterized,double sent,double advance) {
        if (stroke==prior) {
            intervals.Add(sent-last);
            travel.Add(advance);
        } else if (prior>=0) lifts.Add(sent-last);
        paints.Add(rasterized-begin);
        submits.Add(sent-rasterized);
        last=sent; prior=stroke;
    }

    static object Stats(List<double> values) {
        if (values.Count==0) return null;
        values.Sort();
        return new {n=values.Count,mean=Math.Round(values.Average(),3),
            median=Math.Round(values[(values.Count-1)/2],3),
            p95=Math.Round(values[(int)Math.Ceiling(values.Count*.95)-1],3),
            max=Math.Round(values.Last(),3)};
    }
    internal void Finish(double seconds,string driver,ulong generation,double delayed) {
        Audit.Write("timing",new {driver,generation,seconds,updates=submits.Count,
            stall_extension_ms=Math.Round(delayed*1000,3),
            interval_ms=Stats(intervals),draw_ms=Stats(paints),submit_ms=Stats(submits),
            between_strokes_ms=Stats(lifts),step_units=Stats(travel),
            over25=intervals.Count(v=>v>25),over40=intervals.Count(v=>v>40)});
    }
    internal void ResetInterval() { prior=-1; }
}
