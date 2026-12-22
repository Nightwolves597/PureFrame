using System.Diagnostics;
using Microsoft.Win32;
using static PureFrame.Native.NativeMethods;

namespace PureFrame.Platform;

/// <summary>Windows' power mode slider (Settings > System > Power > Power mode).</summary>
internal static class PowerMode
{
    public static readonly Guid BestPerformance = new("ded574b5-45a0-4f42-8737-46345c09c238");

    public static Guid? Get()
    {
        try { return PowerGetActualOverlayScheme(out var g) == 0 ? g : null; }
        catch (Exception) { return null; } // not available on this Windows build
    }

    public static bool Set(Guid overlay)
    {
        try { return PowerSetActiveOverlayScheme(overlay) == 0; }
        catch (Exception) { return false; }
    }

    public static string Describe(Guid g) => g.ToString().ToLowerInvariant() switch
    {
        "ded574b5-45a0-4f42-8737-46345c09c238" => "Best performance",
        "3af9b8d9-7c97-431d-ad78-34a8bfea439f" => "Better performance",
        "961cc777-2547-4f9d-8174-7d86181b8a7a" => "Best power efficiency",
        "00000000-0000-0000-0000-000000000000" => "Balanced",
        _ => g.ToString(),
    };
}

/// <summary>Executables Windows has recorded as games (used by Game Mode and Game Bar).</summary>
internal sealed class WindowsGameList
{
    private HashSet<string> _paths = new(StringComparer.OrdinalIgnoreCase);
    private DateTime _loaded = DateTime.MinValue;

    public IReadOnlySet<string> Get()
    {
        if (DateTime.UtcNow - _loaded < TimeSpan.FromMinutes(2)) return _paths;
        _loaded = DateTime.UtcNow;
        var set = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        try
        {
            using var children = Registry.CurrentUser.OpenSubKey(@"System\GameConfigStore\Children");
            if (children is not null)
            {
                foreach (var sub in children.GetSubKeyNames())
                {
                    using var k = children.OpenSubKey(sub);
                    if (k?.GetValue("MatchedExeFullPath") is string p && p.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
                        set.Add(p);
                }
            }
        }
        catch (Exception ex)
        {
            Logger.Write($"Couldn't read Windows' game list: {ex.Message}");
        }
        _paths = set;
        return _paths;
    }
}

/// <summary>
/// "Start with Windows". Normally through the current user's Run key (no admin needed). When PureFrame runs
/// as admin, a scheduled task starts it as admin at sign-in instead, without a UAC prompt, so it can pause
/// Windows services every time.
/// </summary>
internal static class Startup
{
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    // Where Task Manager and Settings keep "disabled" for startup apps: an odd first byte means switched off.
    private const string ApprovedKey = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    private const string ValueName = "PureFrame";
    private const string TaskName = "PureFrame";

    public static bool IsEnabled() => (RunKeySet() && !DisabledInWindows()) || TaskExists();

    /// <summary>True when the exe was opened straight from a zip or another temporary folder, so it won't be there later.</summary>
    public static bool RunningFromTemp =>
        (Environment.ProcessPath ?? "").StartsWith(Path.GetTempPath(), StringComparison.OrdinalIgnoreCase);

    /// <summary>
    /// Points an existing sign-in entry at the exe that's running now. Without this, moving the exe breaks it,
    /// and after downloading a new version (its file name is different) Windows would keep starting the old one.
    /// </summary>
    public static void FollowThisExe()
    {
        if (Environment.ProcessPath is not { } exe || RunningFromTemp) return;
        string? entry;
        using (var k = Registry.CurrentUser.OpenSubKey(RunKey)) entry = k?.GetValue(ValueName) as string;
        if (entry is not null && !RunKeySet())
        {
            SetRunKey(true);
            Logger.Write("Automatic start now opens this copy of PureFrame.");
        }
        if (ProcessControl.IsElevated && RunSchtasks($"/Query /TN \"{TaskName}\" /XML", out var xml) == 0
            && !xml.Contains(System.Security.SecurityElement.Escape(exe)!, StringComparison.OrdinalIgnoreCase))
            CreateTask();
    }

    private static bool DisabledInWindows()
    {
        using var k = Registry.CurrentUser.OpenSubKey(ApprovedKey);
        return k?.GetValue(ValueName) is byte[] { Length: > 0 } b && (b[0] & 1) == 1;
    }

    public static void Set(bool enabled)
    {
        if (enabled)
        {
            if (ProcessControl.IsElevated && CreateTask())
            {
                SetRunKey(false); // one way of starting is enough
                return;
            }
            SetRunKey(true);
            using var k = Registry.CurrentUser.OpenSubKey(ApprovedKey, writable: true);
            k?.DeleteValue(ValueName, throwOnMissingValue: false); // it may have been switched off in Task Manager
        }
        else
        {
            SetRunKey(false);
            if (TaskExists()) RunSchtasks($"/Delete /TN \"{TaskName}\" /F");
        }
    }

    private static bool RunKeySet()
    {
        using var k = Registry.CurrentUser.OpenSubKey(RunKey);
        return k?.GetValue(ValueName) is string s && s.Contains($"\"{Environment.ProcessPath}\"", StringComparison.OrdinalIgnoreCase);
    }

    private static void SetRunKey(bool on)
    {
        using var k = Registry.CurrentUser.CreateSubKey(RunKey);
        if (on) k.SetValue(ValueName, $"\"{Environment.ProcessPath}\" --tray");
        else k.DeleteValue(ValueName, throwOnMissingValue: false);
    }

    private static bool TaskExists() => RunSchtasks($"/Query /TN \"{TaskName}\"") == 0;

    private static bool CreateTask()
    {
        var user = System.Security.Principal.WindowsIdentity.GetCurrent().Name;
        var exe = System.Security.SecurityElement.Escape(Environment.ProcessPath ?? "");
        // Written as XML so it also starts on battery (schtasks' own switches can't turn that off on laptops).
        var xml = $"""
            <?xml version="1.0" encoding="UTF-16"?>
            <Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
              <RegistrationInfo><Description>Starts PureFrame at sign-in.</Description></RegistrationInfo>
              <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{System.Security.SecurityElement.Escape(user)}</UserId><Delay>PT10S</Delay></LogonTrigger></Triggers>
              <Principals><Principal id="Author"><UserId>{System.Security.SecurityElement.Escape(user)}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
              <Settings>
                <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
                <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
                <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
                <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
                <Priority>7</Priority>
              </Settings>
              <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--tray</Arguments></Exec></Actions>
            </Task>
            """;
        var file = Path.Combine(Path.GetTempPath(), "pureframe-task.xml");
        try
        {
            File.WriteAllText(file, xml, System.Text.Encoding.Unicode);
            var ok = RunSchtasks($"/Create /TN \"{TaskName}\" /XML \"{file}\" /F") == 0;
            Logger.Write(ok ? "PureFrame will start as admin when you sign in." : "Couldn't create the sign-in task; using the normal startup entry.");
            return ok;
        }
        finally { try { File.Delete(file); } catch { } }
    }

    private static int RunSchtasks(string args) => RunSchtasks(args, out _);

    private static int RunSchtasks(string args, out string output)
    {
        output = "";
        try
        {
            using var p = Process.Start(new ProcessStartInfo("schtasks.exe", args)
            {
                CreateNoWindow = true, UseShellExecute = false, RedirectStandardOutput = true, RedirectStandardError = true,
            });
            if (p is null) return -1;
            var text = p.StandardOutput.ReadToEndAsync(); // read while it runs, or a full pipe would block it
            _ = p.StandardError.ReadToEndAsync();
            if (p.WaitForExit(10000) && text.Wait(2000)) output = text.Result;
            return p.HasExited ? p.ExitCode : -1;
        }
        catch { return -1; }
    }
}

internal static class AppPaths
{
    public static string ConfigDir { get; } =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "PureFrame");

    public static string DataDir { get; } =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "PureFrame");

    public static string ConfigFile => Path.Combine(ConfigDir, "config.json");
    public static string SessionFile => Path.Combine(DataDir, "session.json");
    public static string LogFile => Path.Combine(DataDir, "pureframe.log");

    public static void OpenFolder(string dir)
    {
        Directory.CreateDirectory(dir);
        Process.Start(new ProcessStartInfo("explorer.exe", $"\"{dir}\"") { UseShellExecute = true });
    }

    public static void ShowInExplorer(string? file)
    {
        if (string.IsNullOrEmpty(file) || !File.Exists(file)) return;
        Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{file}\"") { UseShellExecute = true });
    }
}

internal static class Logger
{
    private static readonly object Gate = new();
    private static readonly Queue<string> Last = new();
    public static event Action<string>? Line;

    public static string[] Recent() { lock (Gate) return Last.ToArray(); }

    public static void Write(string message)
    {
        var line = $"{DateTime.Now:HH:mm:ss}  {message}";
        lock (Gate)
        {
            Last.Enqueue(line);
            if (Last.Count > 50) Last.Dequeue();
            try
            {
                Directory.CreateDirectory(AppPaths.DataDir);
                var fi = new FileInfo(AppPaths.LogFile);
                if (fi.Exists && fi.Length > 1_000_000)
                    File.Move(AppPaths.LogFile, AppPaths.LogFile + ".old", overwrite: true);
                File.AppendAllText(AppPaths.LogFile, $"{DateTime.Now:yyyy-MM-dd} {line}{Environment.NewLine}");
            }
            catch { /* logging must never break the app */ }
        }
        try { Line?.Invoke(line); } catch { }
    }
}
