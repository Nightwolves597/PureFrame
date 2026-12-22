using PureFrame.Core;
using Xunit;

namespace PureFrame.Core.Tests;

public class ConfigAndRelaunchTests
{
    [Theory]
    [InlineData("Discord", "discord.exe")]
    [InlineData("  DISCORD.EXE ", "discord.exe")]
    [InlineData(@"C:\Program Files\Foo\Bar App.exe", "bar app.exe")]
    [InlineData("\"spotify\"", "spotify.exe")]
    public void Exe_names_are_normalized(string raw, string expected) =>
        Assert.Equal(expected, AppConfig.NormalizeExeName(raw));

    [Fact]
    public void Config_round_trips_through_json()
    {
        var cfg = new AppConfig { KeepVoiceChat = true, WindowedApps = BoostAction.Suspend, GamePriority = GamePriority.High };
        cfg.SetOverride("Spotify", BoostAction.Keep);
        cfg.SetGame("mygame", true);

        var back = AppConfig.FromJson(cfg.ToJson());
        Assert.True(back.KeepVoiceChat);
        Assert.Equal(BoostAction.Suspend, back.WindowedApps);
        Assert.Equal(GamePriority.High, back.GamePriority);
        Assert.Contains("spotify.exe", back.AlwaysKeep);
        Assert.Contains("mygame.exe", back.Games);
        Assert.Contains("\"WindowedApps\": \"Suspend\"", cfg.ToJson());
    }

    [Fact]
    public void An_exe_lives_on_only_one_override_list()
    {
        var cfg = new AppConfig();
        cfg.SetOverride("discord", BoostAction.Keep);
        cfg.SetOverride("discord", BoostAction.Close);
        Assert.DoesNotContain("discord.exe", cfg.AlwaysKeep);
        Assert.Contains("discord.exe", cfg.AlwaysClose);
        cfg.SetOverride("discord", null);
        Assert.DoesNotContain("discord.exe", cfg.AlwaysClose);
    }

    [Fact]
    public void Broken_config_falls_back_to_defaults_and_keeps_a_backup()
    {
        var dir = Path.Combine(Path.GetTempPath(), "pf-test-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        var path = Path.Combine(dir, "config.json");
        File.WriteAllText(path, "{ this is not json");

        var cfg = AppConfig.Load(path);
        Assert.True(cfg.AutoDetectGames);
        Assert.True(File.Exists(path + ".bak"));
        Directory.Delete(dir, true);
    }

    [Fact]
    public void Chromium_browsers_reopen_with_their_tabs()
    {
        var app = new ClosedApp
        {
            Name = "chrome.exe",
            Path = @"C:\Program Files\Google\Chrome\Application\chrome.exe",
            CommandLine = "\"C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe\" --profile-directory=Default",
            HadWindow = true,
            RestoreBrowserSession = true,
        };
        Assert.Equal(app.CommandLine + " --restore-last-session", RelaunchRules.BuildCommandLine(app));
    }

    [Fact]
    public void Missing_command_line_falls_back_to_quoted_path()
    {
        var app = new ClosedApp { Name = "x.exe", Path = @"C:\Program Files\X\x.exe" };
        Assert.Equal("\"C:\\Program Files\\X\\x.exe\"", RelaunchRules.BuildCommandLine(app));
    }

    [Theory]
    [InlineData("GoogleUpdate.exe", false)]
    [InlineData("OneDriveSetup.exe", false)]
    [InlineData("crashpad_handler.exe", false)]
    [InlineData("Spotify.exe", true)]
    public void Updaters_and_crash_reporters_are_not_reopened(string name, bool expected) =>
        Assert.Equal(expected, RelaunchRules.ShouldRelaunch(new ClosedApp { Name = name, Path = @"C:\x\" + name }));

    [Fact]
    public void Edge_startup_boost_background_copy_is_not_reopened()
    {
        var app = new ClosedApp
        {
            Name = "msedge.exe",
            Path = @"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            CommandLine = "\"C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe\" --no-startup-window --win-session-start",
            HadWindow = false,
        };
        Assert.False(RelaunchRules.ShouldRelaunch(app));
    }

    [Fact]
    public void Same_app_closed_twice_is_reopened_once()
    {
        var a = new ClosedApp { Name = "onedrive.exe", Path = @"C:\OneDrive\OneDrive.exe" };
        var b = new ClosedApp { Name = "OneDrive.exe", Path = @"C:\ONEDRIVE\onedrive.exe" };
        Assert.Single(RelaunchRules.Dedupe(new[] { a, b }));
    }

    [Theory]
    [InlineData("\"C:\\Program Files\\A\\a.exe\" --x", @"C:\Program Files\A\a.exe")]
    [InlineData(@"C:\Tools\b.exe /silent", @"C:\Tools\b.exe")]
    [InlineData("", null)]
    public void Executable_is_read_from_command_line(string cmd, string? expected) =>
        Assert.Equal(expected, RelaunchRules.ExecutableFromCommandLine(cmd));

    [Fact]
    public void Session_round_trips()
    {
        var s = new BoostSession { GameName = "x.exe", PowerChanged = true, OriginalPowerOverlay = Guid.Empty };
        s.Suspended.Add(new ProcessRef { Pid = 5, StartTime = 77, Name = "code.exe" });
        s.Closed.Add(new ClosedApp { Name = "discord.exe", Path = @"C:\d\discord.exe" });
        var back = BoostSession.FromJson(s.ToJson())!;
        Assert.Equal(77, back.Suspended[0].StartTime);
        Assert.Equal("discord.exe", back.Closed[0].Name);
        Assert.True(back.PowerChanged);
    }

    [Theory]
    [InlineData(0, "0 MB")]
    [InlineData(512L * 1024 * 1024, "512 MB")]
    [InlineData(3L * 1024 * 1024 * 1024 / 2, "1.5 GB")]
    public void Bytes_format(long bytes, string expected) => Assert.Equal(expected, Format.Bytes(bytes));

    [Fact]
    public void Store_apps_that_were_only_in_the_background_are_not_reopened()
    {
        var bg = new ClosedApp { Name = "PhoneExperienceHost.exe", Path = @"C:\x\PhoneExperienceHost.exe", AppUserModelId = "Microsoft.YourPhone_8wekyb3d8bbwe!App" };
        var fg = new ClosedApp { Name = "Spotify.exe", Path = @"C:\x\Spotify.exe", AppUserModelId = "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", HadWindow = true };
        Assert.False(RelaunchRules.ShouldRelaunch(bg));
        Assert.True(RelaunchRules.ShouldRelaunch(fg));
    }

    [Fact]
    public void New_tweaks_are_on_by_default_and_survive_a_save()
    {
        var cfg = AppConfig.FromJson(new AppConfig().ToJson());
        Assert.True(cfg.PauseGameRecording);
        Assert.True(cfg.TrimKeptToolsMemory);
        Assert.True(cfg.StopWindowsServices);
    }

    [Fact]
    public void Registry_changes_are_saved_with_the_session_so_a_crash_can_undo_them()
    {
        var s = new BoostSession();
        s.RegistryChanges.Add(new RegistryChange { Path = @"Software\X", Name = "A", Original = 1 });
        s.RegistryChanges.Add(new RegistryChange { Path = @"Software\X", Name = "B", Original = null });
        var back = BoostSession.FromJson(s.ToJson())!;

        Assert.Equal(2, back.RegistryChanges.Count);
        Assert.Equal(1, back.RegistryChanges[0].Original);
        Assert.Null(back.RegistryChanges[1].Original);
    }

    [Fact]
    public void Old_hidden_by_default_setting_is_dropped_once_but_your_own_choice_sticks()
    {
        Assert.False(AppConfig.FromJson("{\"ConfigVersion\":1,\"StartMinimized\":true}").StartMinimized);
        Assert.True(AppConfig.FromJson("{\"ConfigVersion\":2,\"StartMinimized\":true}").StartMinimized);
    }
}
