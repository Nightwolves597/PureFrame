using System.Text.Json;
using System.Text.Json.Serialization;

namespace PureFrame.Core;

public enum EnforceMode
{
    /// <summary>While a game runs, end background programs that start up on their own.</summary>
    BackgroundOnly,
    /// <summary>While a game runs, also close apps you open yourself.</summary>
    Everything,
    Off,
}

public enum GamePriority
{
    Normal,
    AboveNormal,
    High,
}

public enum PowerModeSetting
{
    DontChange,
    BestPerformance,
}

/// <summary>User settings, stored as JSON in %APPDATA%\PureFrame\config.json.</summary>
public sealed class AppConfig
{
    public const int CurrentVersion = 2;
    public int ConfigVersion { get; set; } = CurrentVersion;

    // ---- game detection
    public bool AutoDetectGames { get; set; } = true;
    public bool UseLibraryFolders { get; set; } = true;
    public bool UseWindowsGameList { get; set; } = true;
    public bool UseLauncherChildren { get; set; } = true;
    public bool UseFullscreenHeuristic { get; set; } = true;
    public int FullscreenGpuThreshold { get; set; } = 15;
    public int DetectionDelaySeconds { get; set; } = 4;
    public int GameExitGraceSeconds { get; set; } = 8;

    // ---- what happens to other programs
    public BoostAction WindowedApps { get; set; } = BoostAction.Close;
    public BoostAction BackgroundApps { get; set; } = BoostAction.Close;
    public bool KeepVoiceChat { get; set; }
    public bool KeepMediaPlayers { get; set; }
    public bool KeepStreamingApps { get; set; } = true;
    public bool ForceCloseStubbornApps { get; set; }
    public int CloseTimeoutSeconds { get; set; } = 6;
    public bool ReopenAppsAfterGame { get; set; } = true;
    public bool TrimPausedAppsMemory { get; set; } = true;
    public EnforceMode Enforce { get; set; } = EnforceMode.BackgroundOnly;
    /// <summary>Close editors, Office and other browsers too (like clicking X). Anything that asks to save is paused instead.</summary>
    public bool CloseWorkApps { get; set; } = true;
    /// <summary>End Windows search, widgets, Phone Link and similar background parts of Windows during games.</summary>
    public bool CloseWindowsExtras { get; set; } = true;

    // ---- system tweaks during a game
    public GamePriority GamePriority { get; set; } = GamePriority.AboveNormal;
    public bool LowerLauncherPriority { get; set; } = true;
    public PowerModeSetting PowerMode { get; set; } = PowerModeSetting.BestPerformance;
    /// <summary>Stop Windows services a game doesn't need (indexing, telemetry, updates...). Needs admin. Restarted after.</summary>
    public bool StopWindowsServices { get; set; } = true;
    /// <summary>Turn off transparency and window animations during games. Put back after.</summary>
    public bool TurnOffVisualEffects { get; set; } = true;
    /// <summary>Pause Game Bar's background recording (it keeps a rolling video buffer on the GPU). Applies to games started after.</summary>
    public bool PauseGameRecording { get; set; } = true;
    /// <summary>Move the memory of kept launchers and control centers out of RAM when a game starts (Windows brings it back if needed).</summary>
    public bool TrimKeptToolsMemory { get; set; } = true;
    /// <summary>Run kept background tools (launchers, hardware utilities) in Windows' efficiency mode during games.</summary>
    public bool EfficiencyModeForKeptTools { get; set; } = true;

    // ---- app behavior
    /// <summary>Stay hidden even when you open PureFrame yourself. (Starting with Windows is always hidden.)</summary>
    public bool StartMinimized { get; set; }
    /// <summary>The "start automatically?" question is asked once, the first time the window opens.</summary>
    public bool AskedAutoStart { get; set; }
    public bool ShowNotifications { get; set; } = true;
    public bool ShowWindowsProcesses { get; set; }

    // ---- your lists (executable names, like "discord.exe")
    public List<string> Games { get; set; } = new();
    public List<string> NeverGames { get; set; } = new();
    public List<string> AlwaysKeep { get; set; } = new();
    public List<string> AlwaysClose { get; set; } = new();
    public List<string> AlwaysPause { get; set; } = new();

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
        PropertyNameCaseInsensitive = true,
        ReadCommentHandling = JsonCommentHandling.Skip,
        AllowTrailingCommas = true,
        Converters = { new JsonStringEnumConverter() },
    };

    /// <summary>Turns "Discord" or " DISCORD.EXE " into "discord.exe".</summary>
    public static string NormalizeExeName(string raw)
    {
        var s = raw.Trim().Trim('"').Trim();
        if (s.Length == 0) return "";
        var slash = s.LastIndexOfAny(new[] { '\\', '/' });
        if (slash >= 0) s = s[(slash + 1)..];
        s = s.ToLowerInvariant();
        if (!s.EndsWith(".exe", StringComparison.Ordinal) && !s.Contains('.')) s += ".exe";
        return s;
    }

    private static List<string> CleanList(IEnumerable<string>? items) =>
        (items ?? Enumerable.Empty<string>())
            .Select(NormalizeExeName)
            .Where(s => s.Length > 0)
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .OrderBy(s => s, StringComparer.OrdinalIgnoreCase)
            .ToList();

    /// <summary>Cleans lists and clamps numbers into sensible ranges.</summary>
    public void Normalize()
    {
        if (ConfigVersion < 2)
        {
            // Version 1 hid the window by default, so opening the app looked like nothing happened.
            StartMinimized = false;
            ConfigVersion = 2;
        }
        Games = CleanList(Games);
        NeverGames = CleanList(NeverGames);
        AlwaysKeep = CleanList(AlwaysKeep);
        AlwaysClose = CleanList(AlwaysClose);
        AlwaysPause = CleanList(AlwaysPause);
        FullscreenGpuThreshold = Math.Clamp(FullscreenGpuThreshold, 1, 100);
        DetectionDelaySeconds = Math.Clamp(DetectionDelaySeconds, 0, 60);
        GameExitGraceSeconds = Math.Clamp(GameExitGraceSeconds, 2, 120);
        CloseTimeoutSeconds = Math.Clamp(CloseTimeoutSeconds, 1, 30);
        if (WindowedApps == BoostAction.Keep) WindowedApps = BoostAction.Close;
        if (BackgroundApps == BoostAction.Keep) BackgroundApps = BoostAction.Close;
    }

    /// <summary>Puts an executable on exactly one of the keep / close / pause lists (or none).</summary>
    public void SetOverride(string exeName, BoostAction? action)
    {
        var n = NormalizeExeName(exeName);
        AlwaysKeep.RemoveAll(x => x.Equals(n, StringComparison.OrdinalIgnoreCase));
        AlwaysClose.RemoveAll(x => x.Equals(n, StringComparison.OrdinalIgnoreCase));
        AlwaysPause.RemoveAll(x => x.Equals(n, StringComparison.OrdinalIgnoreCase));
        switch (action)
        {
            case BoostAction.Keep: AlwaysKeep.Add(n); break;
            case BoostAction.Close: AlwaysClose.Add(n); break;
            case BoostAction.Suspend: AlwaysPause.Add(n); break;
        }
        Normalize();
    }

    /// <summary>Marks an executable as a game (true), never a game (false) or automatic (null).</summary>
    public void SetGame(string exeName, bool? isGame)
    {
        var n = NormalizeExeName(exeName);
        Games.RemoveAll(x => x.Equals(n, StringComparison.OrdinalIgnoreCase));
        NeverGames.RemoveAll(x => x.Equals(n, StringComparison.OrdinalIgnoreCase));
        if (isGame == true) Games.Add(n);
        if (isGame == false) NeverGames.Add(n);
        Normalize();
    }

    public string ToJson() => JsonSerializer.Serialize(this, JsonOptions);

    public static AppConfig FromJson(string json)
    {
        var cfg = JsonSerializer.Deserialize<AppConfig>(json, JsonOptions) ?? new AppConfig();
        cfg.Normalize();
        return cfg;
    }

    /// <summary>Loads the config, or returns defaults. A broken file is kept as .bak, never silently lost.</summary>
    public static AppConfig Load(string path)
    {
        try
        {
            if (!File.Exists(path)) return new AppConfig();
            return FromJson(File.ReadAllText(path));
        }
        catch (Exception)
        {
            try { File.Copy(path, path + ".bak", overwrite: true); } catch { /* best effort */ }
            return new AppConfig();
        }
    }

    public void Save(string path)
    {
        Normalize();
        Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
        var tmp = path + ".tmp";
        File.WriteAllText(tmp, ToJson());
        File.Move(tmp, path, overwrite: true);
    }

    public AppConfig Clone() => FromJson(ToJson());
}
