using System.Text.Json;

namespace PureFrame.Core;

/// <summary>Identifies a process across time (Windows reuses process IDs, the start time tells them apart).</summary>
public class ProcessRef
{
    public int Pid { get; set; }
    public long StartTime { get; set; }
    public string Name { get; set; } = "";
}

public sealed class PriorityChange : ProcessRef
{
    public int OriginalPriorityClass { get; set; }
}

/// <summary>A registry value (under HKEY_CURRENT_USER) PureFrame changed for the game. Original null: it didn't exist.</summary>
public sealed class RegistryChange
{
    public string Path { get; set; } = "";
    public string Name { get; set; } = "";
    public int? Original { get; set; }
}

/// <summary>An app PureFrame closed, with what it needs to reopen it.</summary>
public sealed class ClosedApp
{
    public string Name { get; set; } = "";
    public string? Path { get; set; }
    public string? CommandLine { get; set; }
    public string? AppUserModelId { get; set; }
    public bool HadWindow { get; set; }
    public bool RestoreBrowserSession { get; set; }
}

/// <summary>
/// Everything changed while a game runs. Saved to disk the moment a boost starts and after every change,
/// so if PureFrame or the PC crashes mid-game, the next start of PureFrame resumes paused apps and undoes
/// the rest.
/// </summary>
public sealed class BoostSession
{
    public DateTime StartedUtc { get; set; } = DateTime.UtcNow;
    public string GameName { get; set; } = "";
    public string Reason { get; set; } = "";
    /// <summary>Started by hand with no game: ends only when you press Restore (or a game you start later closes).</summary>
    public bool Manual { get; set; }
    public List<ProcessRef> Games { get; set; } = new();
    public List<ProcessRef> Suspended { get; set; } = new();
    public List<PriorityChange> Priorities { get; set; } = new();
    public List<ClosedApp> Closed { get; set; } = new();
    /// <summary>How many apps were closed in all (including ones that aren't reopened afterwards).</summary>
    public int ClosedTotal { get; set; }
    public Guid? OriginalPowerOverlay { get; set; }
    public bool PowerChanged { get; set; }
    /// <summary>Windows services PureFrame stopped (started again afterwards).</summary>
    public List<string> StoppedServices { get; set; } = new();
    /// <summary>Transparency setting before the game (null: not changed).</summary>
    public int? OriginalTransparency { get; set; }
    /// <summary>Window animation setting before the game (null: not changed).</summary>
    public bool? OriginalAnimations { get; set; }
    /// <summary>Processes put into efficiency mode (taken out again afterwards).</summary>
    public List<ProcessRef> Efficiency { get; set; } = new();
    /// <summary>Registry values changed for the game (put back afterwards).</summary>
    public List<RegistryChange> RegistryChanges { get; set; } = new();
    /// <summary>RAM used by the apps that were closed or paused (moved out of RAM), measured just before.</summary>
    public long RamFreed { get; set; }
    /// <summary>Dedicated VRAM used by the apps that were closed, measured just before.</summary>
    public long VramFreed { get; set; }

    public long StartedFileTime => StartedUtc.ToFileTimeUtc();

    private static readonly JsonSerializerOptions JsonOptions = new() { WriteIndented = true };

    public string ToJson() => JsonSerializer.Serialize(this, JsonOptions);

    public static BoostSession? FromJson(string json) => JsonSerializer.Deserialize<BoostSession>(json, JsonOptions);

    public void Save(string path)
    {
        Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
        var tmp = path + ".tmp";
        File.WriteAllText(tmp, ToJson());
        File.Move(tmp, path, overwrite: true);
    }

    public static BoostSession? TryLoad(string path)
    {
        try { return File.Exists(path) ? FromJson(File.ReadAllText(path)) : null; }
        catch { return null; }
    }
}
