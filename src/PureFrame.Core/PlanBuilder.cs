namespace PureFrame.Core;

/// <summary>
/// Turns a process list into a plan: what to keep, close or pause.
/// Works on the process tree so that:
///  - everything a game, launcher, overlay or driver helper started is kept with it;
///  - PureFrame and whatever started it are kept;
///  - processes are handled as groups (chrome.exe and all its chrome.exe children are one app).
/// </summary>
public sealed class PlanBuilder
{
    private const int MaxDepth = 64;
    private readonly Classifier _classifier;

    public PlanBuilder(Classifier classifier) => _classifier = classifier;

    public BoostPlan Build(IReadOnlyList<ProcessInfo> processes, BoostContext ctx)
    {
        var byPid = new Dictionary<int, ProcessInfo>(processes.Count);
        foreach (var p in processes) byPid[p.Pid] = p;

        // 1. Each process on its own.
        var entries = new Dictionary<int, PlanEntry>(processes.Count);
        var baseAction = new Dictionary<int, BoostAction>(processes.Count);
        foreach (var p in processes)
        {
            var (cat, reason) = _classifier.Classify(p, ctx);
            var action = _classifier.ActionFor(cat, p);
            entries[p.Pid] = new PlanEntry { Process = p, Category = cat, Action = action, Reason = reason };
            baseAction[p.Pid] = action;
        }

        // 2. Children of kept games / launchers / tools are kept too.
        foreach (var e in entries.Values)
        {
            if (e.Action == BoostAction.Keep) continue;
            foreach (var ancestor in Ancestors(e.Process, byPid))
            {
                var a = entries[ancestor.Pid];
                if (a.Category == ProcessCategory.Game)
                {
                    e.Category = ProcessCategory.Game;
                    e.Action = BoostAction.Keep;
                    e.Reason = $"Part of the game ({a.Process.Name})";
                    break;
                }
                // Your own close / pause lists win over "started by a kept app".
                if (e.Category is ProcessCategory.UserClose or ProcessCategory.UserPause) break;
                if (e.Action != BoostAction.Keep && Classifier.PassesKeepToChildren(a.Category, baseAction[ancestor.Pid]))
                {
                    e.Action = BoostAction.Keep;
                    e.Reason = $"Started by {a.Process.Name} ({Classifier.Describe(a.Category)})";
                    break;
                }
                if (baseAction[ancestor.Pid] == BoostAction.Close
                    && a.Category is ProcessCategory.WorkApp or ProcessCategory.BrowserNoRestore)
                {
                    // Helpers of an editor that's being closed (build tools, language servers) go with it:
                    // closed if it closes, paused if it asks to save and gets paused.
                    e.Action = BoostAction.Close;
                    e.Category = a.Category;
                    e.Reason = $"Goes with {a.Process.Name}";
                    e.FollowsPid = a.Process.Pid;
                    break;
                }
                if (baseAction[ancestor.Pid] == BoostAction.Suspend)
                {
                    // Helpers of a paused app (language servers, build tools, ServiceHub...) pause with it,
                    // so the app finds them exactly as it left them.
                    e.Action = BoostAction.Suspend;
                    e.Reason = $"Paused along with {a.Process.Name}";
                    break;
                }
            }
        }

        // 3. PureFrame's own parent chain (the terminal or shortcut that started it) is never touched.
        if (byPid.TryGetValue(ctx.SelfPid, out var self))
        {
            foreach (var ancestor in Ancestors(self, byPid))
            {
                var a = entries[ancestor.Pid];
                if (a.Action != BoostAction.Keep)
                {
                    a.Action = BoostAction.Keep;
                    a.Reason = "Started PureFrame";
                }
            }
        }

        // 3b. Whatever started the game (a terminal, a mod manager, a launcher script) stays as it is too.
        foreach (var gamePid in ctx.GamePids)
        {
            if (!byPid.TryGetValue(gamePid, out var game)) continue;
            foreach (var ancestor in Ancestors(game, byPid))
            {
                var a = entries[ancestor.Pid];
                if (a.Action != BoostAction.Keep)
                {
                    a.Action = BoostAction.Keep;
                    a.Reason = $"Started the game ({game.Name})";
                }
            }
        }

        // 4. Group same-named parent/child processes and pick the root of each group.
        foreach (var e in entries.Values)
        {
            if (e.Action == BoostAction.Keep) continue;
            var root = e;
            var depth = 0;
            while (depth++ < MaxDepth
                   && TryGetValidParent(root.Process, byPid, out var parent)
                   && entries.TryGetValue(parent.Pid, out var pe)
                   && pe.Action != BoostAction.Keep
                   && string.Equals(pe.Process.Name, root.Process.Name, StringComparison.OrdinalIgnoreCase))
            {
                root = pe;
            }
            e.GroupRootPid = root.Process.Pid;
        }

        // Helpers that follow an app join that app's group.
        foreach (var e in entries.Values)
        {
            if (e.FollowsPid is not { } owner || !entries.TryGetValue(owner, out var oe)) continue;
            if (oe.Action == BoostAction.Keep) { e.FollowsPid = null; continue; }
            e.GroupRootPid = oe.GroupRootPid;
        }

        foreach (var e in entries.Values)
        {
            if (e.Action == BoostAction.Keep) continue;
            var root = entries[e.GroupRootPid];
            root.IsGroupRoot = true;
            if (e.FollowsPid is not null) e.Action = root.Action;
            if (e != root && e.FollowsPid is null)
            {
                e.Action = root.Action;
                e.Category = root.Category;
                e.Reason = $"Part of {root.Process.Name}";
            }
        }

        foreach (var e in entries.Values)
        {
            if (!e.IsGroupRoot) continue;
            e.GroupPids.Add(e.Process.Pid);
        }
        foreach (var e in entries.Values)
        {
            if (e.Action == BoostAction.Keep || e.IsGroupRoot) continue;
            entries[e.GroupRootPid].GroupPids.Add(e.Process.Pid);
        }

        // 5. Launchers stay, but at a lower CPU priority.
        if (_classifier.Config.LowerLauncherPriority)
        {
            foreach (var e in entries.Values)
                if (e.Category == ProcessCategory.Launcher && e.Action == BoostAction.Keep)
                    e.LowerPriority = true;
        }

        // 6. Launchers and hardware control centers stay, in efficiency mode.
        if (_classifier.Config.EfficiencyModeForKeptTools)
        {
            foreach (var e in entries.Values)
                if (e.Action == BoostAction.Keep && !ctx.GamePids.Contains(e.Process.Pid)
                    && KnownProcesses.CanRunInEfficiencyMode(e.Category, e.Process.Name))
                    e.Efficiency = true;
        }

        var ordered = processes.Select(p => entries[p.Pid]).ToList();
        return new BoostPlan(ordered);
    }

    /// <summary>
    /// A parent is only trusted if it started before the child. Windows reuses process IDs, so a
    /// "parent" that started later is an unrelated process that got the dead parent's ID.
    /// </summary>
    public static bool TryGetValidParent(ProcessInfo child, IReadOnlyDictionary<int, ProcessInfo> byPid, out ProcessInfo parent)
    {
        parent = null!;
        if (child.ParentPid <= 0 || child.ParentPid == child.Pid) return false;
        if (!byPid.TryGetValue(child.ParentPid, out var p)) return false;
        if (child.StartTime != 0 && p.StartTime != 0 && p.StartTime > child.StartTime) return false;
        parent = p;
        return true;
    }

    public static IEnumerable<ProcessInfo> Ancestors(ProcessInfo p, IReadOnlyDictionary<int, ProcessInfo> byPid)
    {
        var seen = new HashSet<int> { p.Pid };
        var current = p;
        for (var i = 0; i < MaxDepth && TryGetValidParent(current, byPid, out var parent); i++)
        {
            if (!seen.Add(parent.Pid)) yield break;
            yield return parent;
            current = parent;
        }
    }

    /// <summary>All processes descended from any of the given roots.</summary>
    public static HashSet<int> Descendants(IEnumerable<int> roots, IReadOnlyList<ProcessInfo> processes)
    {
        var byPid = processes.ToDictionary(p => p.Pid);
        var result = new HashSet<int>();
        var rootSet = new HashSet<int>(roots);
        foreach (var p in processes)
        {
            if (rootSet.Contains(p.Pid)) continue;
            foreach (var a in Ancestors(p, byPid))
            {
                if (rootSet.Contains(a.Pid)) { result.Add(p.Pid); break; }
            }
        }
        return result;
    }
}
