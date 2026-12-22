using System.Collections.Concurrent;
using System.Diagnostics;
using PureFrame.Core;
using PureFrame.Platform;
using static PureFrame.Native.NativeMethods;

namespace PureFrame.Engine;

/// <summary>One row in the dashboard: all processes with the same exe name, added up.</summary>
internal sealed class ProcessRow
{
    public string Name { get; init; } = "";
    public int Count { get; init; }
    public int Pid { get; init; }
    public string? Path { get; init; }
    public ProcessCategory Category { get; init; }
    public BoostAction Action { get; init; }
    public string Reason { get; init; } = "";
    public bool Paused { get; init; }
    public double Cpu { get; init; }
    public long Ram { get; init; }
    public long Vram { get; init; }
    public double Gpu { get; init; }
}

/// <summary>One program (all its processes added up) inside a <see cref="BreakdownGroup"/>.</summary>
internal sealed record BreakdownItem(string Name, int Count, BoostAction Action, double Cpu, long Ram, long Vram);

/// <summary>Everything of one kind (all games, all Windows parts, all closable apps...) added up, for the usage breakdown.</summary>
internal sealed class BreakdownGroup
{
    public ProcessCategory Category { get; init; }
    public double Cpu { get; init; }
    public long Ram { get; init; }
    public long Vram { get; init; }
    public IReadOnlyList<BreakdownItem> Items { get; init; } = Array.Empty<BreakdownItem>();
}

internal sealed class EngineSnapshot
{
    public IReadOnlyList<BreakdownGroup> Groups { get; init; } = Array.Empty<BreakdownGroup>();
    /// <summary>Memory the Windows kernel and drivers hold (not part of any app).</summary>
    public long RamKernel { get; init; }
    public int CpuThreads { get; init; }
    public IReadOnlyList<ProcessRow> Rows { get; init; } = Array.Empty<ProcessRow>();
    public double CpuPercent { get; init; }
    public long RamTotal { get; init; }
    public long RamAvailable { get; init; }
    public bool GpuAvailable { get; init; }
    public string GpuName { get; init; } = "";
    public long VramTotal { get; init; }
    public long VramUsed { get; init; }
    public double GpuPercent { get; init; }
    public bool BoostActive { get; init; }
    public bool ManualBoost { get; init; }
    public string? GameName { get; init; }
    public DateTime? BoostStartedUtc { get; init; }
    public int ClosedCount { get; init; }
    public int PausedCount { get; init; }
    public long RamFreed { get; init; }
    public long VramFreed { get; init; }
    /// <summary>VRAM held by apps (everything that isn't Windows itself).</summary>
    public long VramApps { get; init; }
    /// <summary>VRAM held by Windows: the desktop compositor (dwm.exe), Explorer, the shell.</summary>
    public long VramWindows { get; init; }
}

/// <summary>
/// The brain. Runs on its own thread: scans processes every couple of seconds, spots games, closes and
/// pauses programs when one starts, keeps them closed while it runs, and puts everything back when it exits.
/// The UI talks to it only through <see cref="Post"/>, so there's no locking.
/// </summary>
internal sealed class BoostEngine : IDisposable
{
    private readonly ProcessScanner _scanner = new();
    private readonly SystemMonitor _sys = new();
    private readonly GpuMonitor _gpu;
    private readonly WindowsGameList _windowsGames = new();
    private readonly ConcurrentQueue<Action> _commands = new();
    private readonly AutoResetEvent _wake = new(false);
    private readonly ManualResetEventSlim _stopped = new(false);
    private readonly Thread _thread;
    private readonly int _selfPid = Environment.ProcessId;
    private readonly int _sessionId = Process.GetCurrentProcess().SessionId;

    private volatile bool _stopping;
    private volatile bool _relaunchOnStop = true;
    private volatile bool _uiVisible;

    private AppConfig _cfg = new();
    private Classifier _classifier = null!;
    private PlanBuilder _planBuilder = null!;
    private GameDetector _detector = null!;

    private BoostSession? _session;
    private List<ProcessInfo> _procs = new();
    private Dictionary<int, List<WindowEntry>> _windows = new();
    private readonly HashSet<(int Pid, long Start)> _ignoredGames = new();
    private readonly Dictionary<string, int> _enforceCounts = new(StringComparer.OrdinalIgnoreCase);
    private DateTime? _gameGoneSince;
    private bool _lastScanHadGpu;
    private int _gpuReads;

    public event Action<EngineSnapshot>? SnapshotReady;
    public event Action<string, string>? Notify;
    /// <summary>Raised with the game's name when a boost starts ("" for a manual boost), and null when it ends.</summary>
    public event Action<string?>? BoostStateChanged;

    private DateTime _detectionPausedUntil = DateTime.MinValue;

    public BoostEngine(AppConfig cfg)
    {
        ApplyConfig(cfg);
        _gpu = new GpuMonitor(_sys.PrimaryDxgi?.LuidKey);
        _thread = new Thread(Run) { IsBackground = true, Name = "PureFrame engine" };
    }

    // ------------------------------------------------------------------ public API (called from the UI thread)

    public void Start() => _thread.Start();

    public AppConfig CloneConfig() => _cfg.Clone();

    public void Post(Action action)
    {
        _commands.Enqueue(action);
        _wake.Set();
    }

    public void UpdateConfig(AppConfig cfg) => Post(() =>
    {
        ApplyConfig(cfg);
        Logger.Write("Settings saved.");
    });

    public void BoostNow() => Post(() => StartManualBoost());
    public void Restore() => Post(() => UserRestore());

    /// <summary>The hotkey: restores if boosted, otherwise boosts for whatever app is in front.</summary>
    public void ToggleFromHotkey() => Post(() =>
    {
        if (_session is not null) { UserRestore(); return; }
        var fg = WindowEnumerator.GetForeground();
        var p = fg is null ? null : _procs.FirstOrDefault(x => x.Pid == fg.Pid);
        if (p is not null && p.Pid != _selfPid)
        {
            var (cat, _) = _classifier.Classify(p, new BoostContext { CurrentSessionId = _sessionId, SelfPid = _selfPid });
            if (cat is ProcessCategory.App or ProcessCategory.Background)
            {
                BeginBoost(new[] { new DetectedGame(p.Pid, p.StartTime, p.Name, "Hotkey pressed in it") }, manual: false);
                return;
            }
        }
        StartManualBoost();
    });

    /// <summary>
    /// Windows is signing out or shutting down: resume paused apps right away (so they can save and close
    /// normally), don't reopen anything, and don't start a new boost for a minute in case shutdown is cancelled.
    /// </summary>
    public void PrepareForShutdown(TimeSpan timeout)
    {
        using var done = new ManualResetEventSlim(false);
        Post(() =>
        {
            _detectionPausedUntil = DateTime.UtcNow.AddMinutes(1);
            if (_session is not null) EndBoost("Windows is shutting down", relaunch: false);
            done.Set();
        });
        done.Wait(timeout);
    }

    public void SetUiVisible(bool visible)
    {
        _uiVisible = visible;
        if (visible) _wake.Set();
    }

    /// <summary>Stops the engine. Undoes any active boost first; reopening apps is skipped on Windows shutdown.</summary>
    public void Stop(bool relaunchApps, TimeSpan timeout)
    {
        _relaunchOnStop = relaunchApps;
        _stopping = true;
        _wake.Set();
        if (_thread.IsAlive) _stopped.Wait(timeout);
    }

    public void Dispose()
    {
        Stop(true, TimeSpan.FromSeconds(15));
        _wake.Dispose();
    }

    // ------------------------------------------------------------------ engine thread

    private void ApplyConfig(AppConfig cfg)
    {
        cfg.Normalize();
        _cfg = cfg;
        _classifier = new Classifier(cfg);
        _planBuilder = new PlanBuilder(_classifier);
        _detector = new GameDetector(cfg, _classifier);
    }

    private void Run()
    {
        ProcessControl.MakeSelfLightweight();
        Safe(RecoverPreviousSession);
        while (!_stopping)
        {
            while (!_stopping && _commands.TryDequeue(out var cmd)) Safe(cmd);
            if (_stopping) break;
            Safe(Tick);
            var interval = _uiVisible ? 2000 : 3000;
            _wake.WaitOne(interval);
        }
        if (_session is not null) Safe(() => EndBoost("PureFrame is closing", _relaunchOnStop));
        _stopped.Set();
    }

    private static void Safe(Action a)
    {
        try { a(); }
        catch (Exception ex) { Logger.Write($"Error: {ex.GetType().Name}: {ex.Message}"); }
    }

    private BoostContext Context(IEnumerable<int>? games = null) => new()
    {
        CurrentSessionId = _sessionId,
        SelfPid = _selfPid,
        GamePids = new HashSet<int>(games ?? Enumerable.Empty<int>()),
    };

    private void Scan(bool withGpu, bool freshLoad = false)
    {
        _windows = WindowEnumerator.Enumerate();
        // Per-engine GPU load is the expensive counter to read, so it's refreshed every third time only.
        // Except while deciding whether a fullscreen app is a game: that needs fresh numbers.
        if (withGpu) _gpu.Update(withEngineLoad: freshLoad || _gpuReads++ % 3 == 0);
        _sys.Update();
        _procs = _scanner.Scan(_windows);
        _lastScanHadGpu = withGpu && _gpu.Available;
        if (withGpu && _gpu.Available)
        {
            foreach (var p in _procs)
            {
                p.GpuPercent = _gpu.GpuPercentByPid.GetValueOrDefault(p.Pid);
                p.VramBytes = _gpu.VramByPid.GetValueOrDefault(p.Pid);
            }
        }
    }

    private void Tick()
    {
        var now = DateTime.UtcNow;
        var fg = WindowEnumerator.GetForeground();
        // GPU counters cost a little CPU, so they're only read when needed: for the dashboard, or to check
        // whether a fullscreen app is a game. Never in the background while you play.
        var deciding = _session is null && (fg?.IsFullscreen ?? false);
        Scan(_uiVisible || deciding, freshLoad: deciding);

        PruneIgnoredGames();

        if (_session is null)
        {
            if (now < _detectionPausedUntil) { Publish(); return; }
            var found = _detector.Evaluate(_procs, Context(), fg, _windowsGames.Get(), now, IgnoredPidSet());
            if (found.Count > 0) BeginBoost(found, manual: false);
        }
        else
        {
            TrackGames(fg, now);
            if (_session is not null) Enforce(now);
        }

        Publish();
    }

    private IReadOnlySet<int> IgnoredPidSet() => _ignoredGames.Select(x => x.Pid).ToHashSet();

    private void PruneIgnoredGames()
    {
        if (_ignoredGames.Count == 0) return;
        var alive = _procs.Select(p => (p.Pid, p.StartTime)).ToHashSet();
        _ignoredGames.RemoveWhere(g => !alive.Contains(g));
    }

    // ------------------------------------------------------------------ starting a boost

    private void StartManualBoost()
    {
        if (_session is not null) return;
        Scan(withGpu: true);
        BeginBoost(Array.Empty<DetectedGame>(), manual: true);
    }

    private void BeginBoost(IReadOnlyList<DetectedGame> games, bool manual)
    {
        if (_session is not null) return;
        if (_gpu.Available && !_lastScanHadGpu) Scan(withGpu: true); // need per-app VRAM for the plan

        var name = games.Count > 0 ? games[0].Name : "manual boost";
        var session = new BoostSession
        {
            GameName = name,
            Reason = games.Count > 0 ? games[0].Reason : "Started by hand",
            Manual = manual,
            Games = games.Select(g => new ProcessRef { Pid = g.Pid, StartTime = g.StartTime, Name = g.Name }).ToList(),
        };
        _session = session;
        _gameGoneSince = null;
        _enforceCounts.Clear();
        Save();

        Logger.Write(manual
            ? "Manual boost started. Press Restore (or the hotkey) when you're done."
            : $"Game detected: {name} ({session.Reason}). Boosting...");
        BoostStateChanged?.Invoke(manual ? "" : name);

        ApplyVisualEffects();
        var plan = _planBuilder.Build(_procs, Context(games.Select(g => g.Pid)));
        var (closed, paused) = Execute(plan.ActionRoots.ToList(), recordForRelaunch: true);
        session.ClosedTotal += closed;

        ApplyPriorities(plan);
        ApplyEfficiency(plan);
        ApplyPowerMode();
        ApplyWindowsTweaks();
        Save();

        var msg = $"Closed {closed} and paused {paused} apps. Freed about {Format.Bytes(session.RamFreed)} RAM"
                  + (_gpu.Available ? $" and {Format.Bytes(session.VramFreed)} VRAM." : ".");
        Logger.Write(msg);
        if (_cfg.ShowNotifications)
            Notify?.Invoke(manual ? "PureFrame: boost on" : $"PureFrame: boosting {name}", msg);
    }

    /// <summary>Closes or pauses each group. Returns how many apps were closed and paused.</summary>
    private (int Closed, int Paused) Execute(List<PlanEntry> roots, bool recordForRelaunch)
    {
        var s = _session!;
        var byPid = _procs.ToDictionary(p => p.Pid);
        int closedCount = 0, pausedCount = 0;
        var waiting = new List<(PlanEntry Root, ClosedApp Info, long Ram, long Vram)>();

        foreach (var root in roots)
        {
            var members = root.GroupPids.Where(byPid.ContainsKey).Select(pid => byPid[pid]).ToList();
            if (members.Count == 0) continue;
            var ram = members.Sum(m => m.WorkingSetBytes);
            var vram = members.Sum(m => m.VramBytes);

            if (!ProcessControl.CanControl(root.Process.Pid, root.Process.StartTime))
            {
                if (ProcessControl.IsAlive(root.Process.Pid, root.Process.StartTime))
                    Logger.Write($"Skipped {root.Process.Name}: no permission (it probably runs as admin; restart PureFrame as admin to manage it)");
                continue;
            }

            if (root.Action == BoostAction.Suspend)
            {
                if (SuspendGroup(root, members))
                {
                    pausedCount++;
                    if (_cfg.TrimPausedAppsMemory) s.RamFreed += ram;
                    Logger.Write($"Paused {Label(root, members)} ({root.Reason})");
                }
                continue;
            }

            var info = Capture(root, members);
            var appWindows = members.SelectMany(m => _windows.GetValueOrDefault(m.Pid) ?? new List<WindowEntry>())
                                    .Where(w => w.IsAppWindow).ToList();
            if (appWindows.Count > 0)
            {
                // Ask nicely first, exactly like clicking the X.
                ProcessControl.PostClose(appWindows);
                waiting.Add((root, info, ram, vram));
            }
            else if (TerminateGroup(members))
            {
                closedCount++;
                s.RamFreed += ram;
                s.VramFreed += vram;
                if (recordForRelaunch && root.Category != ProcessCategory.WindowsExtra) s.Closed.Add(info);
                Logger.Write($"Ended {Label(root, members)}");
            }
        }

        if (waiting.Count > 0)
        {
            var deadline = DateTime.UtcNow.AddSeconds(_cfg.CloseTimeoutSeconds);
            while (DateTime.UtcNow < deadline && waiting.Any(w => ProcessControl.IsAlive(w.Root.Process.Pid, w.Root.Process.StartTime)))
                Thread.Sleep(250);

            foreach (var (root, info, ram, vram) in waiting)
            {
                var members = root.GroupPids.Where(byPid.ContainsKey).Select(pid => byPid[pid]).ToList();
                var label = Label(root, members);
                if (!ProcessControl.IsAlive(root.Process.Pid, root.Process.StartTime))
                {
                    TerminateGroup(members); // leftover helper processes, if any
                    Count(ref closedCount, ram, vram, info, recordForRelaunch);
                    Logger.Write($"Closed {label}");
                    continue;
                }

                var nowWindows = WindowEnumerator.ForPids(members.Select(m => m.Pid));
                var asking = nowWindows.Any(w => w.IsDialog) || nowWindows.Any(w => w.IsAppWindow && !w.IsEnabled);
                var stillShowing = nowWindows.Any(w => w.IsAppWindow);

                if (asking)
                {
                    // It's asking something, probably "Save changes?". Never force that closed.
                    if (SuspendGroup(root, members))
                    {
                        pausedCount++;
                        Logger.Write($"{label} is asking a question (unsaved work?), so it was paused instead");
                    }
                    else Logger.Write($"{label} is asking a question (unsaved work?), so it was left open");
                }
                else if (!stillShowing || _cfg.ForceCloseStubbornApps || root.Category == ProcessCategory.UserClose)
                {
                    // It hid to the tray instead of exiting (Discord, Steam-style apps). End it.
                    if (TerminateGroup(members))
                    {
                        Count(ref closedCount, ram, vram, info, recordForRelaunch);
                        Logger.Write($"Closed {label}" + (stillShowing ? " (forced)" : " (it was hiding in the tray)"));
                    }
                }
                else
                {
                    if (SuspendGroup(root, members))
                    {
                        pausedCount++;
                        Logger.Write($"{label} didn't close, so it was paused instead");
                    }
                    else Logger.Write($"{label} didn't close and couldn't be paused, so it was left alone");
                }
            }
        }

        return (closedCount, pausedCount);

        void Count(ref int c, long ram, long vram, ClosedApp info, bool record)
        {
            c++;
            s.RamFreed += ram;
            s.VramFreed += vram;
            if (record && info.Name.Length > 0 && !KnownProcesses.WindowsExtras.Contains(info.Name)) s.Closed.Add(info);
        }
    }

    private static string Label(PlanEntry root, List<ProcessInfo> members) =>
        members.Count > 1 ? $"{root.Process.Name} ({members.Count} processes)" : root.Process.Name;

    private ClosedApp Capture(PlanEntry root, List<ProcessInfo> members)
    {
        var hadWindow = members.Any(m => m.HasVisibleWindow);
        return new ClosedApp
        {
            Name = root.Process.Name,
            Path = root.Process.Path,
            CommandLine = ProcessControl.GetCommandLine(root.Process.Pid),
            AppUserModelId = ProcessControl.GetAppUserModelId(root.Process.Pid),
            HadWindow = hadWindow,
            RestoreBrowserSession = root.Category == ProcessCategory.Browser && hadWindow,
        };
    }

    private bool SuspendGroup(PlanEntry root, List<ProcessInfo> members)
    {
        var s = _session!;
        var any = false;
        foreach (var m in members)
        {
            if (s.Suspended.Any(x => x.Pid == m.Pid && x.StartTime == m.StartTime)) continue;
            if (!ProcessControl.Suspend(m.Pid, m.StartTime)) continue;
            any = true;
            s.Suspended.Add(new ProcessRef { Pid = m.Pid, StartTime = m.StartTime, Name = m.Name });
            if (_cfg.TrimPausedAppsMemory) ProcessControl.TrimWorkingSet(m.Pid, m.StartTime);
        }
        Save();
        return any;
    }

    private static bool TerminateGroup(List<ProcessInfo> members)
    {
        var rootDone = false;
        for (var i = 0; i < members.Count; i++)
        {
            var ok = ProcessControl.Terminate(members[i].Pid, members[i].StartTime);
            if (i == 0) rootDone = ok;
        }
        return rootDone;
    }

    private void ApplyPriorities(BoostPlan plan)
    {
        var s = _session!;
        void Change(ProcessInfo p, uint cls)
        {
            var old = ProcessControl.GetPriority(p.Pid, p.StartTime);
            if (old == 0 || old == cls) return;
            if (!ProcessControl.SetPriority(p.Pid, p.StartTime, cls)) return;
            s.Priorities.Add(new PriorityChange { Pid = p.Pid, StartTime = p.StartTime, Name = p.Name, OriginalPriorityClass = (int)old });
        }

        if (_cfg.GamePriority != GamePriority.Normal)
            foreach (var g in s.Games)
            {
                var p = _procs.FirstOrDefault(x => x.Pid == g.Pid && x.StartTime == g.StartTime);
                if (p is not null) Change(p, ProcessControl.ToPriorityClass(_cfg.GamePriority));
            }

        foreach (var e in plan.Entries.Where(e => e.LowerPriority))
            Change(e.Process, BELOW_NORMAL_PRIORITY_CLASS);
    }

    private void ApplyEfficiency(BoostPlan plan)
    {
        var s = _session!;
        foreach (var e in plan.Entries.Where(e => e.Efficiency))
        {
            if (s.Efficiency.Any(x => x.Pid == e.Process.Pid && x.StartTime == e.Process.StartTime)) continue;
            if (ProcessControl.SetEfficiencyMode(e.Process.Pid, e.Process.StartTime, true))
                s.Efficiency.Add(new ProcessRef { Pid = e.Process.Pid, StartTime = e.Process.StartTime, Name = e.Process.Name });
        }
        if (_cfg.TrimKeptToolsMemory)
            foreach (var e in plan.Entries.Where(e => e.Efficiency))
                ProcessControl.TrimWorkingSet(e.Process.Pid, e.Process.StartTime);
        if (s.Efficiency.Count > 0)
            Logger.Write($"Efficiency mode on for {s.Efficiency.Select(x => x.Name).Distinct(StringComparer.OrdinalIgnoreCase).Count()} kept tool(s) (launchers, control centers)");
    }

    /// <summary>
    /// Transparency and animations. Done before anything is paused: Windows tells every open window about the
    /// change, and a paused window can't answer.
    /// </summary>
    private void ApplyVisualEffects()
    {
        if (!_cfg.TurnOffVisualEffects) return;
        var s = _session!;
        s.OriginalTransparency = VisualEffects.DisableTransparency();
        Save();
        if (VisualEffects.DisableAnimations()) s.OriginalAnimations = true;
        Save();
        if (s.OriginalTransparency is not null || s.OriginalAnimations is not null)
            Logger.Write("Transparency and window animations off for the game");
    }

    private void ApplyWindowsTweaks()
    {
        var s = _session!;
        if (_cfg.PauseGameRecording && RegistryTweaks.PauseBackgroundRecording() is { } change)
        {
            s.RegistryChanges.Add(change);
            Save();
            Logger.Write("Game Bar background recording paused (takes effect for games started from now on)");
        }
        if (_cfg.StopWindowsServices)
        {
            if (ProcessControl.IsElevated)
                WindowsServices.StopForGame(_cfg.AlwaysClose, name => { s.StoppedServices.Add(name); Save(); });
            else Logger.Write("Windows services left running: PureFrame needs admin to pause them (Restart as admin, below)");
        }
    }

    private void ApplyPowerMode()
    {
        if (_cfg.PowerMode != PowerModeSetting.BestPerformance) return;
        var s = _session!;
        var current = PowerMode.Get();
        if (current is null || current == PowerMode.BestPerformance) return;
        if (PowerMode.Set(PowerMode.BestPerformance))
        {
            s.OriginalPowerOverlay = current;
            s.PowerChanged = true;
            Logger.Write($"Power mode: {PowerMode.Describe(current.Value)} -> Best performance");
        }
    }

    // ------------------------------------------------------------------ while the game runs

    private void TrackGames(ForegroundInfo? fg, DateTime now)
    {
        var s = _session!;
        var alive = _procs.Select(p => (p.Pid, p.StartTime)).ToHashSet();
        s.Games.RemoveAll(g => !alive.Contains((g.Pid, g.StartTime)));

        // Anything the game starts belongs to the game (a launcher stub handing over to the real exe, for example).
        var known = s.Games.Select(g => g.Pid).ToHashSet();
        var changed = false;
        if (known.Count > 0)
        {
            var ctx = Context();
            foreach (var pid in PlanBuilder.Descendants(known, _procs))
            {
                var p = _procs.First(x => x.Pid == pid);
                // Helpers that may outlive the game (launchers, anti-cheat, Windows parts) don't keep the boost alive.
                var (cat, _) = _classifier.Classify(p, ctx);
                if (cat is not (ProcessCategory.App or ProcessCategory.Background or ProcessCategory.Runtime)) continue;
                if (KnownProcesses.LooksLikeHelper(p.Name)) continue;
                s.Games.Add(new ProcessRef { Pid = p.Pid, StartTime = p.StartTime, Name = p.Name });
                changed = true;
            }
        }

        // A second game, or the real game after a launcher.
        known = s.Games.Select(g => g.Pid).ToHashSet();
        foreach (var g in _detector.Evaluate(_procs, Context(), fg, _windowsGames.Get(), now, IgnoredPidSet()))
        {
            if (known.Contains(g.Pid)) continue;
            s.Games.Add(new ProcessRef { Pid = g.Pid, StartTime = g.StartTime, Name = g.Name });
            changed = true;
            if (s.Manual)
            {
                s.Manual = false;
                s.GameName = g.Name;
                Logger.Write($"Game detected during manual boost: {g.Name}. Everything comes back when it closes.");
                BoostStateChanged?.Invoke(g.Name);
            }
            ApplyGamePriority(g);
        }
        if (changed) Save();

        if (s.Manual) return;
        if (s.Games.Count > 0) { _gameGoneSince = null; return; }

        _gameGoneSince ??= now;
        if ((now - _gameGoneSince.Value).TotalSeconds >= _cfg.GameExitGraceSeconds)
            EndBoost($"{s.GameName} closed", relaunch: true);
    }

    private void ApplyGamePriority(DetectedGame g)
    {
        if (_cfg.GamePriority == GamePriority.Normal) return;
        var cls = ProcessControl.ToPriorityClass(_cfg.GamePriority);
        var old = ProcessControl.GetPriority(g.Pid, g.StartTime);
        if (old != 0 && old != cls && ProcessControl.SetPriority(g.Pid, g.StartTime, cls))
            _session!.Priorities.Add(new PriorityChange { Pid = g.Pid, StartTime = g.StartTime, Name = g.Name, OriginalPriorityClass = (int)old });
    }

    /// <summary>Keeps things closed: programs that start up while the game runs get the same treatment.</summary>
    private void Enforce(DateTime now)
    {
        if (_cfg.Enforce == EnforceMode.Off) return;
        var s = _session!;
        var sessionStart = s.StartedFileTime;
        var minAge = now.AddSeconds(-6).ToFileTimeUtc(); // give new apps time to show their window
        var suspended = s.Suspended.Select(x => (x.Pid, x.StartTime)).ToHashSet();

        var plan = _planBuilder.Build(_procs, Context(s.Games.Select(g => g.Pid)));
        var byPid = _procs.ToDictionary(p => p.Pid);
        var windowsGames = _windowsGames.Get();
        var targets = new List<PlanEntry>();
        foreach (var root in plan.ActionRoots)
        {
            var p = root.Process;
            if (p.StartTime == 0 || p.StartTime <= sessionStart || p.StartTime > minAge) continue;
            if (suspended.Contains((p.Pid, p.StartTime))) continue;
            var hasWindow = root.GroupPids.Any(pid => plan.Get(pid)?.Process.HasVisibleWindow == true);
            if (_cfg.Enforce == EnforceMode.BackgroundOnly)
            {
                if (hasWindow) continue;
                // Things you start yourself (from Start, the desktop or Explorer) are yours, even before their
                // window shows up. So is anything that looks like a game that's still loading.
                if (PlanBuilder.TryGetValidParent(p, byPid, out var parent)
                    && parent.Name.Equals("explorer.exe", StringComparison.OrdinalIgnoreCase)) continue;
                if (KnownProcesses.IsInGameLibrary(p.Path)) continue;
                if (p.Path is not null && windowsGames.Contains(p.Path)) continue;
            }

            var n = _enforceCounts.GetValueOrDefault(p.Name);
            if (n >= 3)
            {
                if (n == 3) Logger.Write($"{p.Name} keeps restarting, so PureFrame is leaving it alone this session");
                _enforceCounts[p.Name] = 4;
                continue;
            }
            _enforceCounts[p.Name] = n + 1;
            targets.Add(root);
        }

        if (targets.Count > 0)
        {
            Logger.Write($"Keeping things clear: {targets.Count} app(s) started during the game");
            var (closedLater, _) = Execute(targets, recordForRelaunch: false);
            s.ClosedTotal += closedLater;
            Save();
        }
    }

    // ------------------------------------------------------------------ restoring

    private void UserRestore()
    {
        var s = _session;
        if (s is null) return;
        foreach (var g in s.Games) _ignoredGames.Add((g.Pid, g.StartTime)); // don't boost the same game again right away
        EndBoost("You pressed Restore", relaunch: true);
    }

    private void EndBoost(string reason, bool relaunch)
    {
        var s = _session;
        if (s is null) return;
        Logger.Write($"Restoring: {reason}.");

        var resumed = 0;
        foreach (var r in Enumerable.Reverse(s.Suspended))
            if (ProcessControl.Resume(r.Pid, r.StartTime)) resumed++;

        foreach (var pc in s.Priorities)
            ProcessControl.SetPriority(pc.Pid, pc.StartTime, (uint)pc.OriginalPriorityClass);

        foreach (var e in s.Efficiency)
            ProcessControl.SetEfficiencyMode(e.Pid, e.StartTime, false);

        foreach (var rc in Enumerable.Reverse(s.RegistryChanges)) RegistryTweaks.Restore(rc);

        if (s.OriginalTransparency is { } transparency) VisualEffects.RestoreTransparency(transparency);
        if (s.OriginalAnimations == true) VisualEffects.RestoreAnimations();

        if (s.StoppedServices.Count > 0)
        {
            var started = WindowsServices.StartAgain(s.StoppedServices);
            Logger.Write($"Started {started} Windows service(s) again");
        }

        if (s.PowerChanged && s.OriginalPowerOverlay is { } overlay)
        {
            PowerMode.Set(overlay);
            Logger.Write($"Power mode back to {PowerMode.Describe(overlay)}");
        }

        var reopened = 0;
        if (relaunch && _cfg.ReopenAppsAfterGame)
        {
            Scan(withGpu: false);
            var running = _procs.Where(p => p.Path is not null).Select(p => p.Path!).ToHashSet(StringComparer.OrdinalIgnoreCase);
            foreach (var app in RelaunchRules.Dedupe(s.Closed).Where(RelaunchRules.ShouldRelaunch))
            {
                if (app.Path is not null && running.Contains(app.Path)) continue; // it already came back by itself
                if (ProcessControl.Relaunch(app))
                {
                    reopened++;
                    Thread.Sleep(200);
                }
            }
        }

        _session = null;
        _gameGoneSince = null;
        _enforceCounts.Clear();
        try { File.Delete(AppPaths.SessionFile); } catch { }
        BoostStateChanged?.Invoke(null);

        var msg = $"Resumed {resumed} paused process(es), reopened {reopened} app(s).";
        Logger.Write(msg);
        if (_cfg.ShowNotifications) Notify?.Invoke("PureFrame: everything's back", msg);
        Publish();
    }

    private void RecoverPreviousSession()
    {
        var old = BoostSession.TryLoad(AppPaths.SessionFile);
        if (old is null) return;
        Logger.Write("PureFrame didn't shut down cleanly last time. Putting things back from that session.");
        _session = old;
        EndBoost("Recovering from an unexpected exit", relaunch: true);
    }

    private void Save()
    {
        try { _session?.Save(AppPaths.SessionFile); }
        catch (Exception ex) { Logger.Write($"Couldn't save session state: {ex.Message}"); }
    }

    // ------------------------------------------------------------------ dashboard data

    private void Publish()
    {
        var handler = SnapshotReady;
        if (handler is null || !_uiVisible) return;

        var s = _session;
        var plan = _planBuilder.Build(_procs, Context(s?.Games.Select(g => g.Pid)));
        var suspended = s?.Suspended.Select(x => (x.Pid, x.StartTime)).ToHashSet() ?? new HashSet<(int, long)>();

        var rows = new List<ProcessRow>();
        foreach (var group in plan.Entries.GroupBy(e => e.Process.Name, StringComparer.OrdinalIgnoreCase))
        {
            var items = group.ToList();
            var lead = items.FirstOrDefault(e => e.Category == ProcessCategory.Game)
                       ?? items.Where(e => e.IsGroupRoot).OrderByDescending(e => e.Process.WorkingSetBytes).FirstOrDefault()
                       ?? items.OrderByDescending(e => e.Process.WorkingSetBytes).First();
            if (!_cfg.ShowWindowsProcesses && lead.Category == ProcessCategory.Critical) continue;

            rows.Add(new ProcessRow
            {
                Name = lead.Process.Name,
                Count = items.Count,
                Pid = lead.Process.Pid,
                Path = lead.Process.Path,
                Category = lead.Category,
                Action = lead.Action,
                Reason = lead.Reason,
                Paused = items.Any(e => suspended.Contains((e.Process.Pid, e.Process.StartTime))),
                Cpu = items.Sum(e => e.Process.CpuPercent),
                Ram = items.Sum(e => e.Process.WorkingSetBytes),
                Vram = items.Sum(e => e.Process.VramBytes),
                Gpu = Math.Min(100, items.Sum(e => e.Process.GpuPercent)),
            });
        }

        long vramApps = 0, vramWindows = 0;
        foreach (var e in plan.Entries)
        {
            if (e.Category == ProcessCategory.Critical) vramWindows += e.Process.VramBytes;
            else vramApps += e.Process.VramBytes;
        }

        var groups = plan.Entries
            .GroupBy(e => e.Category)
            .Select(cg => new BreakdownGroup
            {
                Category = cg.Key,
                Cpu = cg.Sum(e => e.Process.CpuPercent),
                Ram = cg.Sum(e => e.Process.WorkingSetBytes),
                Vram = cg.Sum(e => e.Process.VramBytes),
                Items = cg.GroupBy(e => e.Process.Name, StringComparer.OrdinalIgnoreCase)
                    .Select(ng => new BreakdownItem(ng.Key, ng.Count(), ng.First().Action,
                        ng.Sum(e => e.Process.CpuPercent), ng.Sum(e => e.Process.WorkingSetBytes), ng.Sum(e => e.Process.VramBytes)))
                    .ToList(),
            })
            .ToList();

        var gpu = _sys.PrimaryGpu;
        handler(new EngineSnapshot
        {
            Groups = groups,
            RamKernel = _sys.RamKernel,
            CpuThreads = Environment.ProcessorCount,
            Rows = rows,
            CpuPercent = _sys.CpuPercent,
            RamTotal = _sys.RamTotal,
            RamAvailable = _sys.RamAvailable,
            GpuAvailable = _gpu.Available,
            GpuName = gpu?.Name ?? "Graphics",
            VramTotal = gpu?.DedicatedBytes ?? 0,
            VramUsed = _gpu.DedicatedUsedTotal,
            GpuPercent = _gpu.GpuTotalPercent,
            BoostActive = s is not null,
            ManualBoost = s?.Manual ?? false,
            GameName = s?.GameName,
            BoostStartedUtc = s?.StartedUtc,
            ClosedCount = s?.ClosedTotal ?? 0,
            PausedCount = s?.Suspended.Select(x => x.Name).Distinct(StringComparer.OrdinalIgnoreCase).Count() ?? 0,
            RamFreed = s?.RamFreed ?? 0,
            VramFreed = s?.VramFreed ?? 0,
            VramApps = vramApps,
            VramWindows = vramWindows,
        });
    }
}
