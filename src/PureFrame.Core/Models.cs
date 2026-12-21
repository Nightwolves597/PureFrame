namespace PureFrame.Core;

/// <summary>What kind of process this is, as far as PureFrame is concerned.</summary>
public enum ProcessCategory
{
    /// <summary>Windows itself, services, the shell. Never touched.</summary>
    Critical,
    /// <summary>PureFrame, or a program that started it.</summary>
    Self,
    Game,
    Launcher,
    Monitoring,
    Security,
    AntiCheat,
    /// <summary>Drivers' helpers, audio, input devices, cooling and RGB control.</summary>
    Hardware,
    /// <summary>VPNs and gaming network tools.</summary>
    Network,
    Accessibility,
    Streaming,
    VoiceChat,
    Media,
    UserKeep,
    UserClose,
    UserPause,
    /// <summary>Editors, Office, IDEs, terminals: things that may hold unsaved work.</summary>
    WorkApp,
    /// <summary>Chromium browsers. Closed, then reopened with their tabs restored.</summary>
    Browser,
    /// <summary>Browsers that can't restore tabs from the command line. Paused instead.</summary>
    BrowserNoRestore,
    /// <summary>Script and developer runtimes (node, python, java...). Paused, never ended.</summary>
    Runtime,
    /// <summary>Terminals, archivers, copy tools and VMs: always paused, never closed.</summary>
    PauseOnly,
    /// <summary>Installers and updaters: paused so they can't break halfway.</summary>
    Installer,
    /// <summary>Background parts of Windows a game doesn't need (search, widgets, Phone Link). Windows restarts them on demand.</summary>
    WindowsExtra,
    /// <summary>Any other app with a visible window.</summary>
    App,
    /// <summary>Any other process with no visible window (tray apps, updaters, helpers).</summary>
    Background,
    /// <summary>A process PureFrame isn't allowed to open (usually an elevated one).</summary>
    NoAccess,
}

/// <summary>What happens to a process while a game runs.</summary>
public enum BoostAction
{
    Keep,
    Close,
    Suspend,
}

/// <summary>A point-in-time view of one running process.</summary>
public sealed class ProcessInfo
{
    public int Pid { get; init; }
    public int ParentPid { get; init; }
    /// <summary>Executable file name, for example "chrome.exe".</summary>
    public string Name { get; init; } = "";
    public string? Path { get; init; }
    public int SessionId { get; init; }
    /// <summary>Creation time as a UTC FILETIME. 0 when unknown.</summary>
    public long StartTime { get; init; }
    /// <summary>False when PureFrame couldn't open the process at all.</summary>
    public bool IsAccessible { get; init; } = true;
    public bool HasVisibleWindow { get; init; }
    public string? WindowTitle { get; init; }
    public long WorkingSetBytes { get; set; }
    public long PrivateBytes { get; set; }
    public double CpuPercent { get; set; }
    public double GpuPercent { get; set; }
    public long VramBytes { get; set; }

    public override string ToString() => $"{Name} ({Pid})";
}

/// <summary>Facts about the moment a plan is built.</summary>
public sealed class BoostContext
{
    public int CurrentSessionId { get; init; }
    public int SelfPid { get; init; }
    public ISet<int> GamePids { get; init; } = new HashSet<int>();
}

/// <summary>The decision for one process.</summary>
public sealed class PlanEntry
{
    public required ProcessInfo Process { get; init; }
    public ProcessCategory Category { get; set; }
    public BoostAction Action { get; set; }
    public string Reason { get; set; } = "";
    /// <summary>
    /// True for the top process of a group (a process plus its same-named children, like all the
    /// chrome.exe processes under the main one). Actions are applied to group roots only.
    /// </summary>
    public bool IsGroupRoot { get; set; }
    public int GroupRootPid { get; set; }
    /// <summary>Set when this process goes with an ancestor app (a work app's helpers close or pause with it).</summary>
    public int? FollowsPid { get; set; }
    /// <summary>Kept, but run in Windows' efficiency mode during the game.</summary>
    public bool Efficiency { get; set; }
    /// <summary>For a group root: every pid in the group, root first.</summary>
    public List<int> GroupPids { get; } = new();
    /// <summary>Kept, but its CPU priority is lowered while the game runs.</summary>
    public bool LowerPriority { get; set; }
}

public sealed class BoostPlan
{
    private readonly Dictionary<int, PlanEntry> _byPid;

    public BoostPlan(IReadOnlyList<PlanEntry> entries)
    {
        Entries = entries;
        _byPid = entries.ToDictionary(e => e.Process.Pid);
    }

    public IReadOnlyList<PlanEntry> Entries { get; }

    /// <summary>Group roots that will be closed or paused.</summary>
    public IEnumerable<PlanEntry> ActionRoots =>
        Entries.Where(e => e.IsGroupRoot && e.Action != BoostAction.Keep);

    public PlanEntry? Get(int pid) => _byPid.TryGetValue(pid, out var e) ? e : null;
}

/// <summary>The foreground window and whether it covers its whole monitor.</summary>
public sealed record ForegroundInfo(int Pid, bool IsFullscreen);

public sealed record DetectedGame(int Pid, long StartTime, string Name, string Reason);
