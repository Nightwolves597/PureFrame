using System.Diagnostics;
using System.Globalization;

namespace PureFrame.Platform;

/// <summary>
/// Per-process GPU load and dedicated VRAM from Windows' own GPU performance counters
/// (the same data Task Manager shows). Works with any WDDM 2.x driver: NVIDIA, AMD and Intel alike.
/// </summary>
internal sealed class GpuMonitor
{
    private PerformanceCounterCategory? _engine;
    private PerformanceCounterCategory? _processMemory;
    private PerformanceCounterCategory? _adapterMemory;
    private Dictionary<string, CounterSample> _prevEngine = new();
    private int _failures;

    private string? _primaryLuid;

    /// <summary>Count only this graphics card's memory and load (null: all of them together).</summary>
    public GpuMonitor(string? primaryLuid = null) => _primaryLuid = primaryLuid;

    private bool OnPrimary(string instance) =>
        _primaryLuid is null || instance.Contains(_primaryLuid, StringComparison.OrdinalIgnoreCase);

    public bool Available { get; private set; } = true;
    public IReadOnlyDictionary<int, double> GpuPercentByPid { get; private set; } = new Dictionary<int, double>();
    public IReadOnlyDictionary<int, long> VramByPid { get; private set; } = new Dictionary<int, long>();
    public long DedicatedUsedTotal { get; private set; }
    public double GpuTotalPercent { get; private set; }

    public void Update(bool withEngineLoad = true)
    {
        if (!Available) return;
        try
        {
            _engine ??= new PerformanceCounterCategory("GPU Engine");
            _processMemory ??= new PerformanceCounterCategory("GPU Process Memory");
            _adapterMemory ??= new PerformanceCounterCategory("GPU Adapter Memory");

            if (withEngineLoad) ReadEngineLoad();
            ReadMemory();
            _failures = 0;
        }
        catch (Exception ex)
        {
            // Old Windows builds or broken counters: keep working without GPU numbers.
            if (++_failures >= 3)
            {
                Available = false;
                Logger.Write($"GPU counters unavailable, VRAM/GPU columns disabled: {ex.Message}");
            }
        }
    }

    private void ReadEngineLoad()
    {
        {
            // GPU load: per process, per engine type, summed; the busiest engine type is the process's load.
            var engineData = _engine!.ReadCategory();
            var load = new Dictionary<(int Pid, string Engine), double>();
            var engineTotals = new Dictionary<string, double>();
            var nextPrev = new Dictionary<string, CounterSample>();
            if (engineData.Contains("Utilization Percentage"))
            {
                foreach (InstanceData d in engineData["Utilization Percentage"].Values)
                {
                    var inst = d.InstanceName;
                    nextPrev[inst] = d.Sample;
                    if (!_prevEngine.TryGetValue(inst, out var old)) continue;
                    var v = CounterSample.Calculate(old, d.Sample);
                    if (v <= 0 || double.IsNaN(v)) continue;
                    var pid = ParsePid(inst);
                    var eng = ParseEngineType(inst);
                    if (pid <= 0) continue;
                    load[(pid, eng)] = load.GetValueOrDefault((pid, eng)) + v;
                    if (OnPrimary(inst)) engineTotals[eng] = engineTotals.GetValueOrDefault(eng) + v;
                }
            }
            _prevEngine = nextPrev;

            var perPid = new Dictionary<int, double>();
            foreach (var ((pid, _), v) in load)
                perPid[pid] = Math.Min(100, Math.Max(perPid.GetValueOrDefault(pid), v));
            GpuPercentByPid = perPid;
            GpuTotalPercent = engineTotals.Count == 0 ? 0 : Math.Min(100, engineTotals.Values.Max());
        }
    }

    private void ReadMemory()
    {
        {

            var adapterData = _adapterMemory!.ReadCategory();
            var adapters = adapterData.Contains("Dedicated Usage")
                ? adapterData["Dedicated Usage"].Values.Cast<InstanceData>().ToList()
                : new List<InstanceData>();
            // A driver reset or update gives the card a new ID: look it up again, or count every card.
            if (_primaryLuid is not null && adapters.Count > 0 && !adapters.Any(d => OnPrimary(d.InstanceName)))
            {
                _primaryLuid = Dxgi.Adapters().FirstOrDefault()?.LuidKey;
                if (!adapters.Any(d => OnPrimary(d.InstanceName))) _primaryLuid = null;
            }

            // Dedicated VRAM per process.
            var vram = new Dictionary<int, long>();
            var memData = _processMemory!.ReadCategory();
            if (memData.Contains("Dedicated Usage"))
            {
                foreach (InstanceData d in memData["Dedicated Usage"].Values)
                {
                    var pid = ParsePid(d.InstanceName);
                    if (pid > 0 && OnPrimary(d.InstanceName)) vram[pid] = vram.GetValueOrDefault(pid) + d.RawValue;
                }
            }
            VramByPid = vram;

            DedicatedUsedTotal = adapters.Where(d => OnPrimary(d.InstanceName)).Sum(d => d.RawValue);
        }
    }

    /// <summary>Instance names look like "pid_1234_luid_0x0000_0x0000D1B3_phys_0_eng_0_engtype_3D".</summary>
    internal static int ParsePid(string instance)
    {
        if (!instance.StartsWith("pid_", StringComparison.OrdinalIgnoreCase)) return -1;
        var end = instance.IndexOf('_', 4);
        if (end < 0) end = instance.Length;
        return int.TryParse(instance.AsSpan(4, end - 4), NumberStyles.Integer, CultureInfo.InvariantCulture, out var pid) ? pid : -1;
    }

    internal static string ParseEngineType(string instance)
    {
        var i = instance.LastIndexOf("engtype_", StringComparison.OrdinalIgnoreCase);
        return i < 0 ? "?" : instance[(i + 8)..];
    }
}
