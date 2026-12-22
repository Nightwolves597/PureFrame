using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using PureFrame.Core;
using static PureFrame.Native.NativeMethods;

namespace PureFrame.Platform;

/// <summary>Lists running processes with parent, path, session, start time, CPU and memory. No WMI, so it's cheap.</summary>
internal sealed class ProcessScanner
{
    private Dictionary<(int, long), long> _prevCpu = new();
    private long _prevStamp;
    private readonly int _cores = Math.Max(1, Environment.ProcessorCount);

    public List<ProcessInfo> Scan(Dictionary<int, List<WindowEntry>> windows)
    {
        var stamp = Stopwatch.GetTimestamp();
        var elapsed100ns = _prevStamp == 0 ? 0 : (stamp - _prevStamp) * 10_000_000.0 / Stopwatch.Frequency;
        var nextCpu = new Dictionary<(int, long), long>(_prevCpu.Count + 64);
        var result = new List<ProcessInfo>(400);
        var path = new StringBuilder(1024);

        var snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if (snap == INVALID_HANDLE_VALUE) return result;
        try
        {
            var e = new PROCESSENTRY32W { dwSize = (uint)Marshal.SizeOf<PROCESSENTRY32W>() };
            if (!Process32FirstW(snap, ref e)) return result;
            do
            {
                var pid = (int)e.th32ProcessID;
                var session = ProcessIdToSessionId(e.th32ProcessID, out var sid) ? (int)sid : -1;
                string? exePath = null;
                long start = 0, cpu = 0, ws = 0, priv = 0;
                var accessible = false;

                if (pid > 4)
                {
                    var h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
                    if (h != IntPtr.Zero)
                    {
                        accessible = true;
                        try
                        {
                            path.Clear();
                            path.EnsureCapacity(1024);
                            uint size = (uint)path.Capacity;
                            if (QueryFullProcessImageNameW(h, 0, path, ref size)) exePath = path.ToString();
                            if (GetProcessTimes(h, out var c, out _, out var k, out var u))
                            {
                                start = c;
                                cpu = k + u;
                            }
                            // Memory only this process uses, the number Task Manager shows. Older Windows versions
                            // don't report it, so there it's the whole working set.
                            var hasPrivate = K32GetProcessMemoryInfo(h, out var mem, (uint)Marshal.SizeOf<PROCESS_MEMORY_COUNTERS_EX>());
                            if (hasPrivate || K32GetProcessMemoryInfo(h, out mem, MemoryCountersOldSize))
                            {
                                ws = (long)(hasPrivate ? mem.PrivateWorkingSetSize : mem.WorkingSetSize).ToUInt64();
                                priv = (long)mem.PrivateUsage.ToUInt64();
                            }
                        }
                        finally { CloseHandle(h); }
                    }
                }

                double cpuPct = 0;
                var key = (pid, start);
                if (start != 0)
                {
                    nextCpu[key] = cpu;
                    if (elapsed100ns > 0 && _prevCpu.TryGetValue(key, out var prev) && cpu >= prev)
                        cpuPct = Math.Min(100, (cpu - prev) / (elapsed100ns * _cores) * 100.0);
                }

                var hasWindow = false;
                string? title = null;
                if (windows.TryGetValue(pid, out var wins))
                {
                    var w = wins.FirstOrDefault(x => x.IsAppWindow);
                    if (w is not null) { hasWindow = true; title = w.Title; }
                }

                result.Add(new ProcessInfo
                {
                    Pid = pid,
                    ParentPid = (int)e.th32ParentProcessID,
                    Name = string.IsNullOrEmpty(e.szExeFile) ? (pid == 0 ? "Idle" : "System") : e.szExeFile,
                    Path = exePath,
                    SessionId = session,
                    StartTime = start,
                    IsAccessible = accessible || pid <= 4,
                    HasVisibleWindow = hasWindow,
                    WindowTitle = title,
                    WorkingSetBytes = ws,
                    PrivateBytes = priv,
                    CpuPercent = cpuPct,
                });
            } while (Process32NextW(snap, ref e));
        }
        finally
        {
            CloseHandle(snap);
        }

        _prevCpu = nextCpu;
        _prevStamp = stamp;
        return result;
    }
}
