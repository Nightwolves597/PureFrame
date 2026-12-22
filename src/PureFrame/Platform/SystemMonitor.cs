using System.Runtime.InteropServices;
using Microsoft.Win32;
using static PureFrame.Native.NativeMethods;

namespace PureFrame.Platform;

internal sealed record GpuAdapter(string Name, long DedicatedBytes);

/// <summary>System-wide RAM, CPU load and the installed graphics cards.</summary>
internal sealed class SystemMonitor
{
    private long _prevIdle, _prevKernel, _prevUser;

    public long RamTotal { get; private set; }
    public long RamAvailable { get; private set; }
    public double CpuPercent { get; private set; }
    /// <summary>Memory Windows itself holds for the kernel and drivers (paged + non-paged pool).</summary>
    public long RamKernel { get; private set; }
    public IReadOnlyList<GpuAdapter> Adapters { get; } = ReadAdapters();
    /// <summary>The card games run on (the one with the most memory), if DXGI could tell.</summary>
    public DxgiAdapter? PrimaryDxgi { get; } = Dxgi.Adapters().FirstOrDefault();
    public GpuAdapter? PrimaryGpu { get; }

    public SystemMonitor()
    {
        PrimaryGpu = Adapters.FirstOrDefault(a => a.Name == PrimaryDxgi?.Name && a.DedicatedBytes > 0)
                     ?? (PrimaryDxgi is { } d ? new GpuAdapter(d.Name, d.DedicatedBytes) : null)
                     ?? Adapters.OrderByDescending(a => a.DedicatedBytes).FirstOrDefault();
    }


    public void Update()
    {
        var m = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf<MEMORYSTATUSEX>() };
        if (GlobalMemoryStatusEx(ref m))
        {
            RamTotal = (long)m.ullTotalPhys;
            RamAvailable = (long)m.ullAvailPhys;
        }

        if (GetPerformanceInfo(out var perf, (uint)Marshal.SizeOf<PERFORMANCE_INFORMATION>()))
            RamKernel = (long)((ulong)perf.KernelTotal * (ulong)perf.PageSize);

        if (GetSystemTimes(out var idle, out var kernel, out var user))
        {
            var dIdle = idle - _prevIdle;
            var dTotal = (kernel - _prevKernel) + (user - _prevUser); // kernel time includes idle time
            if (_prevKernel != 0 && dTotal > 0)
                CpuPercent = Math.Clamp(100.0 * (dTotal - dIdle) / dTotal, 0, 100);
            _prevIdle = idle;
            _prevKernel = kernel;
            _prevUser = user;
        }
    }

    public static long ReadRamAvailable()
    {
        var m = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf<MEMORYSTATUSEX>() };
        return GlobalMemoryStatusEx(ref m) ? (long)m.ullAvailPhys : 0;
    }

    /// <summary>Graphics cards and their VRAM, read from the display driver's registry entries.</summary>
    private static IReadOnlyList<GpuAdapter> ReadAdapters()
    {
        var list = new List<GpuAdapter>();
        try
        {
            using var cls = Registry.LocalMachine.OpenSubKey(
                @"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}");
            if (cls is null) return list;
            foreach (var sub in cls.GetSubKeyNames())
            {
                if (sub.Length != 4 || !sub.All(char.IsDigit)) continue;
                using var k = cls.OpenSubKey(sub);
                if (k is null) continue;
                var name = k.GetValue("DriverDesc") as string;
                if (string.IsNullOrWhiteSpace(name) || name.Contains("Basic Display", StringComparison.OrdinalIgnoreCase)
                    || name.Contains("Remote", StringComparison.OrdinalIgnoreCase)) continue;
                var bytes = ReadSize(k.GetValue("HardwareInformation.qwMemorySize"))
                            ?? ReadSize(k.GetValue("HardwareInformation.MemorySize"))
                            ?? 0;
                if (list.Any(a => a.Name == name && a.DedicatedBytes == bytes)) continue;
                list.Add(new GpuAdapter(name, bytes));
            }
        }
        catch (Exception ex)
        {
            Logger.Write($"Couldn't read graphics adapters: {ex.Message}");
        }
        return list;
    }

    private static long? ReadSize(object? v) => v switch
    {
        long l when l > 0 => l,
        int i when i != 0 => (long)(uint)i,
        byte[] b when b.Length >= 8 => BitConverter.ToInt64(b, 0),
        byte[] b when b.Length >= 4 => BitConverter.ToUInt32(b, 0),
        _ => null,
    };
}
