using PureFrame.Core;

namespace PureFrame.Core.Tests;

/// <summary>Builds fake process trees for tests.</summary>
internal sealed class FakeSystem
{
    public const int Session = 1;
    private readonly List<ProcessInfo> _list = new();
    private long _clock = 1_000;

    public FakeSystem()
    {
        Add(4, 0, "System", session: 0);
        Add(700, 4, "services.exe", session: 0);
        Add(900, 700, "svchost.exe", session: 0);
        Add(1000, 900, "explorer.exe");
    }

    public IReadOnlyList<ProcessInfo> All => _list;

    public ProcessInfo Add(int pid, int parent, string name, bool window = false, string? path = null,
        int session = Session, double gpu = 0, long? start = null, bool accessible = true)
    {
        var p = new ProcessInfo
        {
            Pid = pid,
            ParentPid = parent,
            Name = name,
            Path = path ?? $@"C:\Program Files\{name.Replace(".exe", "")}\{name}",
            SessionId = session,
            StartTime = start ?? (_clock += 10),
            HasVisibleWindow = window,
            GpuPercent = gpu,
            IsAccessible = accessible,
        };
        _list.Add(p);
        return p;
    }

    public static BoostContext Ctx(int self = 5000, params int[] games) =>
        new() { CurrentSessionId = Session, SelfPid = self, GamePids = new HashSet<int>(games) };
}
