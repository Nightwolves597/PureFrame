namespace PureFrame.Core;

/// <summary>Rules for reopening apps after a game.</summary>
public static class RelaunchRules
{
    public const string ChromiumRestoreFlag = "--restore-last-session";

    public static bool ShouldRelaunch(ClosedApp app)
    {
        if (KnownProcesses.ShouldNotRelaunch(app.Name)) return false;
        if (string.IsNullOrWhiteSpace(app.Path) && string.IsNullOrWhiteSpace(app.AppUserModelId)) return false;
        // Store apps that were only running in the background start by themselves when needed;
        // opening them by app ID would pop up their window.
        if (!string.IsNullOrWhiteSpace(app.AppUserModelId) && !app.HadWindow) return false;
        // Background copies some apps leave running (Edge "startup boost" and similar) don't need reopening.
        if (!app.HadWindow && app.CommandLine is not null
            && app.CommandLine.Contains("--no-startup-window", StringComparison.OrdinalIgnoreCase)) return false;
        return true;
    }

    public static string Quote(string path) => path.Contains(' ') && !path.StartsWith('"') ? $"\"{path}\"" : path;

    /// <summary>The command line to start the app again with.</summary>
    public static string BuildCommandLine(ClosedApp app)
    {
        var cmd = string.IsNullOrWhiteSpace(app.CommandLine) ? Quote(app.Path ?? "") : app.CommandLine!.Trim();
        if (app.RestoreBrowserSession && !cmd.Contains(ChromiumRestoreFlag, StringComparison.OrdinalIgnoreCase))
            cmd += " " + ChromiumRestoreFlag;
        return cmd;
    }

    /// <summary>One entry per app: if the same app was closed twice (it restarted itself), reopen it once.</summary>
    public static List<ClosedApp> Dedupe(IEnumerable<ClosedApp> apps)
    {
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var result = new List<ClosedApp>();
        foreach (var a in apps)
        {
            var key = a.AppUserModelId ?? a.Path ?? a.Name;
            if (seen.Add(key)) result.Add(a);
        }
        return result;
    }

    /// <summary>The executable path at the start of a command line, quoted or not.</summary>
    public static string? ExecutableFromCommandLine(string? commandLine)
    {
        if (string.IsNullOrWhiteSpace(commandLine)) return null;
        var s = commandLine.TrimStart();
        if (s.StartsWith('"'))
        {
            var end = s.IndexOf('"', 1);
            return end > 1 ? s[1..end] : null;
        }
        var exe = s.IndexOf(".exe", StringComparison.OrdinalIgnoreCase);
        if (exe > 0) return s[..(exe + 4)];
        var space = s.IndexOf(' ');
        return space > 0 ? s[..space] : s;
    }
}
