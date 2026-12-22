namespace PureFrame.Core;

/// <summary>Decides what each process is and what should happen to it during a game.</summary>
public sealed class Classifier
{
    private readonly AppConfig _cfg;
    private readonly HashSet<string> _keep;
    private readonly HashSet<string> _close;
    private readonly HashSet<string> _pause;

    public Classifier(AppConfig cfg)
    {
        _cfg = cfg;
        _keep = new HashSet<string>(cfg.AlwaysKeep, StringComparer.OrdinalIgnoreCase);
        _close = new HashSet<string>(cfg.AlwaysClose, StringComparer.OrdinalIgnoreCase);
        _pause = new HashSet<string>(cfg.AlwaysPause, StringComparer.OrdinalIgnoreCase);
    }

    public AppConfig Config => _cfg;

    /// <summary>The category of a process on its own, without looking at its parents.</summary>
    public (ProcessCategory Category, string Reason) Classify(ProcessInfo p, BoostContext ctx)
    {
        var n = p.Name;
        if (p.Pid is 0 or 4 || string.IsNullOrWhiteSpace(n)) return (ProcessCategory.Critical, "Windows kernel");
        if (p.Pid == ctx.SelfPid) return (ProcessCategory.Self, "PureFrame");
        if (ctx.GamePids.Contains(p.Pid)) return (ProcessCategory.Game, "Running game");
        if (p.SessionId != ctx.CurrentSessionId) return (ProcessCategory.Critical, "System service");

        // Safety lists come first and can't be overridden.
        if (KnownProcesses.Critical.Contains(n)) return (ProcessCategory.Critical, "Part of Windows");
        if (KnownProcesses.IsSecurity(n)) return (ProcessCategory.Security, "Security software");
        if (KnownProcesses.IsAntiCheat(n)) return (ProcessCategory.AntiCheat, "Anti-cheat");

        // Your own lists.
        var listed = AppConfig.NormalizeExeName(n); // a few programs have no ".exe"; the lists always do
        if (_keep.Contains(listed)) return (ProcessCategory.UserKeep, "On your keep list");
        if (_close.Contains(listed)) return (ProcessCategory.UserClose, "On your close list");
        if (_pause.Contains(listed)) return (ProcessCategory.UserPause, "On your pause list");

        // Built-in knowledge.
        if (KnownProcesses.WindowsExtras.Contains(n)) return (ProcessCategory.WindowsExtra, "Part of Windows a game doesn't need (comes back by itself)");
        if (KnownProcesses.IsLauncher(n, p.Path)) return (ProcessCategory.Launcher, "Game launcher (games need it)");
        if (KnownProcesses.IsMonitoring(n)) return (ProcessCategory.Monitoring, "Monitoring / overlay");
        if (KnownProcesses.IsHardware(n)) return (ProcessCategory.Hardware, "Hardware: audio, input, cooling or RGB");
        if (KnownProcesses.IsNetwork(n)) return (ProcessCategory.Network, "VPN / network tool");
        if (KnownProcesses.Accessibility.Contains(n)) return (ProcessCategory.Accessibility, "Accessibility");
        if (KnownProcesses.Streaming.Contains(n)) return (ProcessCategory.Streaming, "Streaming / recording");
        if (KnownProcesses.VoiceChat.Contains(n)) return (ProcessCategory.VoiceChat, "Voice chat");
        if (KnownProcesses.Media.Contains(n)) return (ProcessCategory.Media, "Music / video player");
        if (KnownProcesses.ChromiumBrowsers.Contains(n)) return (ProcessCategory.Browser, "Browser (tabs come back after)");
        if (KnownProcesses.OtherBrowsers.Contains(n))
            return _cfg.CloseWorkApps
                ? (ProcessCategory.BrowserNoRestore, "Browser (closed like clicking X; it keeps your session)")
                : (ProcessCategory.BrowserNoRestore, "Browser (paused so tabs aren't lost)");
        if (KnownProcesses.IsPauseOnly(n)) return (ProcessCategory.PauseOnly, "Terminal, copy, archive or VM: paused so nothing breaks halfway");
        if (KnownProcesses.IsWorkApp(n))
            return _cfg.CloseWorkApps
                ? (ProcessCategory.WorkApp, "Closed like clicking X; paused instead if it asks to save")
                : (ProcessCategory.WorkApp, "May have unsaved work, so it's paused");
        if (KnownProcesses.Runtimes.Contains(n)) return (ProcessCategory.Runtime, "Script / dev runtime, paused safely");
        if (KnownProcesses.LooksLikeInstaller(n)) return (ProcessCategory.Installer, "Installer / updater, paused so it can't break halfway");

        if (!p.IsAccessible) return (ProcessCategory.NoAccess, "No permission (run PureFrame as admin)");
        return p.HasVisibleWindow
            ? (ProcessCategory.App, "Open app")
            : (ProcessCategory.Background, "Background / tray app");
    }

    /// <summary>The action for a category, before looking at parents.</summary>
    public BoostAction ActionFor(ProcessCategory c, ProcessInfo p) => c switch
    {
        ProcessCategory.Streaming => _cfg.KeepStreamingApps ? BoostAction.Keep : WindowAction(p),
        ProcessCategory.VoiceChat => _cfg.KeepVoiceChat ? BoostAction.Keep : WindowAction(p),
        ProcessCategory.Media => _cfg.KeepMediaPlayers ? BoostAction.Keep : WindowAction(p),
        ProcessCategory.UserClose => BoostAction.Close,
        ProcessCategory.UserPause => BoostAction.Suspend,
        ProcessCategory.WorkApp => _cfg.CloseWorkApps ? BoostAction.Close : BoostAction.Suspend,
        ProcessCategory.BrowserNoRestore => _cfg.CloseWorkApps ? BoostAction.Close : BoostAction.Suspend,
        ProcessCategory.Runtime => BoostAction.Suspend,
        ProcessCategory.PauseOnly => BoostAction.Suspend,
        ProcessCategory.Installer => BoostAction.Suspend,
        ProcessCategory.WindowsExtra => _cfg.CloseWindowsExtras ? BoostAction.Close : BoostAction.Keep,
        ProcessCategory.Browser => _cfg.WindowedApps,
        ProcessCategory.App => _cfg.WindowedApps,
        ProcessCategory.Background => _cfg.BackgroundApps,
        _ => BoostAction.Keep,
    };

    private BoostAction WindowAction(ProcessInfo p) => p.HasVisibleWindow ? _cfg.WindowedApps : _cfg.BackgroundApps;

    /// <summary>
    /// Whether children of a kept process are kept too. Games, launchers, overlays, drivers' helpers etc.
    /// pass "keep" down to whatever they start. Windows and the shell do not (everything descends from them).
    /// </summary>
    public static bool PassesKeepToChildren(ProcessCategory c, BoostAction action) =>
        action == BoostAction.Keep && c is not (ProcessCategory.Critical or ProcessCategory.NoAccess or ProcessCategory.WindowsExtra);

    public static string Describe(ProcessCategory c) => c switch
    {
        ProcessCategory.Critical => "Windows",
        ProcessCategory.Self => "PureFrame",
        ProcessCategory.Game => "Game",
        ProcessCategory.Launcher => "Launcher",
        ProcessCategory.Monitoring => "Monitoring",
        ProcessCategory.Security => "Security",
        ProcessCategory.AntiCheat => "Anti-cheat",
        ProcessCategory.Hardware => "Hardware",
        ProcessCategory.Network => "Network",
        ProcessCategory.Accessibility => "Accessibility",
        ProcessCategory.Streaming => "Streaming",
        ProcessCategory.VoiceChat => "Voice chat",
        ProcessCategory.Media => "Media",
        ProcessCategory.UserKeep => "Your keep list",
        ProcessCategory.UserClose => "Your close list",
        ProcessCategory.UserPause => "Your pause list",
        ProcessCategory.WorkApp => "Work app",
        ProcessCategory.Browser => "Browser",
        ProcessCategory.BrowserNoRestore => "Browser",
        ProcessCategory.Runtime => "Runtime",
        ProcessCategory.PauseOnly => "Terminal / tool",
        ProcessCategory.Installer => "Updater",
        ProcessCategory.WindowsExtra => "Windows extra",
        ProcessCategory.App => "App",
        ProcessCategory.Background => "Background",
        ProcessCategory.NoAccess => "No access",
        _ => c.ToString(),
    };

    public static string Describe(BoostAction a) => a switch
    {
        BoostAction.Keep => "Keep",
        BoostAction.Close => "Close",
        BoostAction.Suspend => "Pause",
        _ => a.ToString(),
    };
}
