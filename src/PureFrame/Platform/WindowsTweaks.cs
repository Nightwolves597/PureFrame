using System.ServiceProcess;
using Microsoft.Win32;
using static PureFrame.Native.NativeMethods;

namespace PureFrame.Platform;

/// <summary>
/// Windows services a game never needs. Stopped while you play (only if they were running) and started
/// again when the game closes. Needs PureFrame to run as admin; without it this is skipped.
/// Anything to do with audio, network, Bluetooth, input, the display, Xbox sign-in or anti-cheat is never here.
/// </summary>
internal static class WindowsServices
{
    /// <summary>Service name, and what it does in plain words (for the log).</summary>
    public static readonly (string Name, string What)[] BuiltIn =
    {
        ("SysMain", "SysMain (preloading apps into RAM)"),
        ("WSearch", "Windows Search indexing"),
        ("DiagTrack", "Telemetry"),
        ("dmwappushservice", "Telemetry push"),
        ("DoSvc", "Delivery Optimization (sharing updates with other PCs)"),
        ("wuauserv", "Windows Update"),
        ("UsoSvc", "Update Orchestrator"),
        ("BITS", "Background downloads"),
        ("WerSvc", "Error reporting"),
        ("PcaSvc", "Program Compatibility Assistant"),
        ("MapsBroker", "Offline maps downloads"),
        ("Spooler", "Printing"),
        ("Fax", "Fax"),
        ("TrkWks", "Shortcut link tracking"),
        ("WMPNetworkSvc", "Media sharing"),
        ("RetailDemo", "Store demo mode"),
        ("wisvc", "Windows Insider"),
        ("SSDPSRV", "Network device discovery"),
        ("PhoneSvc", "Phone service"),
        ("edgeupdate", "Edge updater"),
        ("edgeupdatem", "Edge updater"),
        ("MicrosoftEdgeElevationService", "Edge helper"),
        ("gupdate", "Google updater"),
        ("gupdatem", "Google updater"),
        ("PrintNotify", "Printer notifications"),
        ("CDPSvc", "Connected Devices Platform (nearby sharing)"),
        ("DusmSvc", "Data usage tracking"),
        ("lfsvc", "Location service"),
        ("WalletService", "Wallet"),
        ("WpcMonSvc", "Parental controls"),
        ("diagnosticshub.standardcollector.service", "Diagnostics collector"),
        ("SharedRealitySvc", "Spatial data (mixed reality)"),
        ("ClickToRunSvc", "Office updates"),
        ("AdobeARMservice", "Adobe updater"),
        ("AGMService", "Adobe licensing check"),
        ("AGSService", "Adobe licensing check"),
    };

    /// <summary>
    /// Stops what's running from the built-in list plus the services behind exes on your close list
    /// (nvcontainer.exe on the list stops the NVIDIA container services, for example).
    /// Returns the names actually stopped.
    /// </summary>
    public static List<string> StopForGame(IReadOnlyCollection<string> closeListExes)
    {
        var stopped = new List<string>();
        if (!ProcessControl.IsElevated) return stopped;

        var targets = BuiltIn.Select(b => (b.Name, b.What)).ToList();
        foreach (var name in ServicesForExes(closeListExes))
            if (!targets.Any(t => t.Name.Equals(name, StringComparison.OrdinalIgnoreCase)))
                targets.Add((name, $"{name} (from your close list)"));

        foreach (var (name, what) in targets)
        {
            try
            {
                using var sc = new ServiceController(name);
                if (sc.Status != ServiceControllerStatus.Running || !sc.CanStop) continue;
                // Never take down something else with it.
                if (sc.DependentServices.Any(d => d.Status != ServiceControllerStatus.Stopped)) continue;
                sc.Stop(); // sends the stop request and returns; the service winds down on its own
                stopped.Add(name);
                Logger.Write($"Stopped service: {what}");
            }
            catch (InvalidOperationException) { /* not installed, or Windows protects it */ }
            catch (Exception ex) { Logger.Write($"Couldn't stop {name}: {ex.Message}"); }
        }
        return stopped;
    }

    public static int StartAgain(IEnumerable<string> names)
    {
        var started = 0;
        foreach (var name in names)
        {
            try
            {
                using var sc = new ServiceController(name);
                if (sc.Status == ServiceControllerStatus.StopPending)
                    sc.WaitForStatus(ServiceControllerStatus.Stopped, TimeSpan.FromSeconds(4));
                sc.Refresh();
                if (sc.Status == ServiceControllerStatus.Stopped)
                {
                    sc.Start();
                    started++;
                }
            }
            catch (Exception ex) { Logger.Write($"Couldn't start {name} again: {ex.Message}"); }
        }
        return started;
    }

    /// <summary>Services running in their own process whose exe is one of these names.</summary>
    private static IEnumerable<string> ServicesForExes(IReadOnlyCollection<string> exes)
    {
        if (exes.Count == 0) yield break;
        var wanted = new HashSet<string>(exes, StringComparer.OrdinalIgnoreCase);
        wanted.Remove("svchost.exe");
        using var root = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Services");
        if (root is null) yield break;
        foreach (var svc in root.GetSubKeyNames())
        {
            string? image;
            try
            {
                using var k = root.OpenSubKey(svc);
                image = k?.GetValue("ImagePath", null, RegistryValueOptions.DoNotExpandEnvironmentNames) as string;
            }
            catch { continue; }
            var exe = ExeName(image);
            if (exe is not null && wanted.Contains(exe)) yield return svc;
        }
    }

    internal static string? ExeName(string? imagePath)
    {
        if (string.IsNullOrWhiteSpace(imagePath)) return null;
        var s = imagePath.Trim();
        string path;
        if (s.StartsWith('"'))
        {
            var end = s.IndexOf('"', 1);
            path = end > 0 ? s[1..end] : s.Trim('"');
        }
        else
        {
            var i = s.IndexOf(".exe", StringComparison.OrdinalIgnoreCase);
            path = i > 0 ? s[..(i + 4)] : s.Split(' ')[0];
        }
        var slash = path.LastIndexOfAny(new[] { '\\', '/' });
        return slash >= 0 ? path[(slash + 1)..] : path;
    }
}

/// <summary>
/// Small per-user Windows settings that cost RAM, VRAM or attention during a game. Each change remembers the
/// old value (saved with the session, so even a crash is undone on the next start) and is put back after.
/// </summary>
internal static class RegistryTweaks
{
    private const string GameDvr = @"Software\Microsoft\Windows\CurrentVersion\GameDVR";

    /// <summary>Sets a DWORD under HKEY_CURRENT_USER. Returns what to undo, or null if nothing changed.</summary>
    public static PureFrame.Core.RegistryChange? SetDword(string subKey, string name, int value)
    {
        try
        {
            using var k = Registry.CurrentUser.CreateSubKey(subKey, writable: true);
            var existing = k.GetValue(name);
            if (existing is not null and not int) return null; // some other kind of value: leave it alone
            int? old = existing as int?;
            if (old == value) return null;
            k.SetValue(name, value, RegistryValueKind.DWord);
            return new PureFrame.Core.RegistryChange { Path = subKey, Name = name, Original = old };
        }
        catch { return null; }
    }

    public static void Restore(PureFrame.Core.RegistryChange c)
    {
        try
        {
            using var k = Registry.CurrentUser.OpenSubKey(c.Path, writable: true);
            if (k is null) return;
            if (c.Original is { } v) k.SetValue(c.Name, v, RegistryValueKind.DWord);
            else k.DeleteValue(c.Name, throwOnMissingValue: false);
        }
        catch { }
    }

    /// <summary>Game Bar's "record in the background" keeps a rolling video buffer encoded on the GPU.</summary>
    public static IEnumerable<PureFrame.Core.RegistryChange> PauseGameRecording()
    {
        foreach (var (key, name) in new[] { (GameDvr, "AppCaptureEnabled"), (GameDvr, "HistoricalCaptureEnabled"), (@"System\GameConfigStore", "GameDVR_Enabled") })
            if (SetDword(key, name, 0) is { } c) yield return c;
    }

    /// <summary>Hides pop-up notifications (nothing is lost; they just don't appear).</summary>
    public static IEnumerable<PureFrame.Core.RegistryChange> MuteNotifications()
    {
        if (SetDword(@"Software\Microsoft\Windows\CurrentVersion\PushNotifications", "ToastEnabled", 0) is { } c) yield return c;
    }
}

/// <summary>
/// See-through effects and window animations: small, but they keep the desktop compositor (dwm.exe) busy on
/// the GPU. Turned off during a game, put back after. No admin needed.
/// </summary>
internal static class VisualEffects
{
    private const string PersonalizeKey = @"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

    /// <summary>Turns transparency off. Returns the old value (null if nothing changed).</summary>
    public static int? DisableTransparency()
    {
        try
        {
            using var k = Registry.CurrentUser.OpenSubKey(PersonalizeKey, writable: true);
            if (k?.GetValue("EnableTransparency") is not int old || old == 0) return null;
            k.SetValue("EnableTransparency", 0, RegistryValueKind.DWord);
            Broadcast();
            return old;
        }
        catch { return null; }
    }

    public static void RestoreTransparency(int value)
    {
        try
        {
            using var k = Registry.CurrentUser.OpenSubKey(PersonalizeKey, writable: true);
            k?.SetValue("EnableTransparency", value, RegistryValueKind.DWord);
            Broadcast();
        }
        catch { }
    }

    /// <summary>Turns window animations off. Returns true if they were on (and are now off).</summary>
    public static bool DisableAnimations()
    {
        try
        {
            var on = 0;
            if (!SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, ref on, 0) || on == 0) return false;
            return SystemParametersInfoSet(SPI_SETCLIENTAREAANIMATION, 0, IntPtr.Zero, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
        }
        catch { return false; }
    }

    public static void RestoreAnimations()
    {
        try { SystemParametersInfoSet(SPI_SETCLIENTAREAANIMATION, 0, new IntPtr(1), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE); }
        catch { }
    }

    private static void Broadcast() =>
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, IntPtr.Zero, "ImmersiveColorSet", SMTO_ABORTIFHUNG, 1000, out _);
}
