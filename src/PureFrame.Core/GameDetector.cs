namespace PureFrame.Core;

/// <summary>
/// Spots running games. Signals, strongest first:
///  1. the exe is on your games list (instant);
///  2. it's installed in a game store library (Steam, Epic, GOG, Xbox, Riot, EA, Ubisoft...);
///  3. Windows itself has recorded it as a game (Game Bar's game list);
///  4. a game launcher started it and it has a window, or it's an emulator busy on the GPU;
///  5. it's fullscreen in the foreground and busy on the GPU (waits twice as long before deciding).
/// Signals 2 to 5 must hold for a few seconds so short-lived launch screens don't trigger a boost.
/// </summary>
public sealed class GameDetector
{
    private readonly AppConfig _cfg;
    private readonly Classifier _classifier;
    private readonly HashSet<string> _games;
    private readonly HashSet<string> _neverGames;
    private readonly Dictionary<(int Pid, long Start), DateTime> _firstSeen = new();

    public GameDetector(AppConfig cfg, Classifier classifier)
    {
        _cfg = cfg;
        _classifier = classifier;
        _games = new HashSet<string>(cfg.Games, StringComparer.OrdinalIgnoreCase);
        _neverGames = new HashSet<string>(cfg.NeverGames, StringComparer.OrdinalIgnoreCase);
    }

    public IReadOnlyList<DetectedGame> Evaluate(
        IReadOnlyList<ProcessInfo> processes,
        BoostContext ctx,
        ForegroundInfo? foreground,
        IReadOnlySet<string>? windowsGamePaths,
        DateTime now,
        IReadOnlySet<int>? ignoredPids = null)
    {
        var byPid = new Dictionary<int, ProcessInfo>(processes.Count);
        foreach (var p in processes) byPid[p.Pid] = p;

        var found = new List<DetectedGame>();
        var stillCandidates = new HashSet<(int, long)>();
        var plainCtx = new BoostContext { CurrentSessionId = ctx.CurrentSessionId, SelfPid = ctx.SelfPid };

        foreach (var p in processes)
        {
            if (p.SessionId != ctx.CurrentSessionId || p.Pid == ctx.SelfPid) continue;
            if (ignoredPids is not null && ignoredPids.Contains(p.Pid)) continue;
            var listed = AppConfig.NormalizeExeName(p.Name);
            if (_neverGames.Contains(listed)) continue;

            if (_games.Contains(listed))
            {
                found.Add(new DetectedGame(p.Pid, p.StartTime, p.Name, "On your games list"));
                continue;
            }

            if (!_cfg.AutoDetectGames) continue;
            if (KnownProcesses.NeverGames.Contains(p.Name) || KnownProcesses.LooksLikeHelper(p.Name)) continue;

            var (category, _) = _classifier.Classify(p, plainCtx);
            // Script runtimes count only via a library folder or a launcher (Minecraft is javaw.exe).
            var isRuntime = category == ProcessCategory.Runtime;
            if (category is not (ProcessCategory.App or ProcessCategory.Background) && !isRuntime) continue;

            var active = p.HasVisibleWindow || p.GpuPercent >= 1.0;
            string? reason = null;
            double delay = _cfg.DetectionDelaySeconds;

            if (active && _cfg.UseLibraryFolders && KnownProcesses.IsInGameLibrary(p.Path))
            {
                reason = "Installed in a game library";
            }
            else if (!isRuntime && active && _cfg.UseWindowsGameList && p.Path is not null && windowsGamePaths is not null
                     && windowsGamePaths.Contains(p.Path))
            {
                reason = "Windows knows it's a game";
            }
            else if (p.HasVisibleWindow && p.GpuPercent >= 5 && KnownProcesses.IsEmulator(p.Name))
            {
                reason = "Emulator running a game";
            }
            else if (p.HasVisibleWindow && _cfg.UseLauncherChildren
                     && PlanBuilder.TryGetValidParent(p, byPid, out var parent)
                     && KnownProcesses.IsLauncher(parent.Name, parent.Path))
            {
                reason = $"Started by {parent.Name}";
            }
            else if (!isRuntime && _cfg.UseFullscreenHeuristic && foreground is not null && foreground.Pid == p.Pid
                     && foreground.IsFullscreen && p.GpuPercent >= _cfg.FullscreenGpuThreshold)
            {
                reason = "Fullscreen and using the GPU";
                delay *= 2;
            }

            if (reason is null) continue;

            var key = (p.Pid, p.StartTime);
            stillCandidates.Add(key);
            if (!_firstSeen.TryGetValue(key, out var first))
            {
                first = now;
                _firstSeen[key] = now;
            }
            if ((now - first).TotalSeconds >= delay)
                found.Add(new DetectedGame(p.Pid, p.StartTime, p.Name, reason));
        }

        foreach (var key in _firstSeen.Keys.ToList())
            if (!stillCandidates.Contains(key)) _firstSeen.Remove(key);

        return found;
    }
}
