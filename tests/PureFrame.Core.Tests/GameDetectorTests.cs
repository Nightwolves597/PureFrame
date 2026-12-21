using PureFrame.Core;
using Xunit;

namespace PureFrame.Core.Tests;

public class GameDetectorTests
{
    private static readonly DateTime T0 = new(2026, 12, 21, 12, 0, 0, DateTimeKind.Utc);

    private static GameDetector Detector(AppConfig? cfg = null)
    {
        cfg ??= new AppConfig();
        return new GameDetector(cfg, new Classifier(cfg));
    }

    [Fact]
    public void Steam_game_is_detected_after_the_delay()
    {
        var sys = new FakeSystem();
        sys.Add(3000, 1000, "steam.exe", window: true);
        sys.Add(3100, 3000, "eldenring.exe", window: true, path: @"D:\SteamLibrary\steamapps\common\ELDEN RING\Game\eldenring.exe");
        var d = Detector();

        Assert.Empty(d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0));
        Assert.Empty(d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0.AddSeconds(2)));
        var found = d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0.AddSeconds(4));
        Assert.Single(found);
        Assert.Equal(3100, found[0].Pid);
    }

    [Fact]
    public void Games_list_is_instant()
    {
        var sys = new FakeSystem();
        sys.Add(3100, 1000, "mygame.exe", window: true, path: @"C:\Somewhere\mygame.exe");
        var cfg = new AppConfig();
        cfg.SetGame("MyGame", true);

        var found = Detector(cfg).Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0);
        Assert.Single(found);
        Assert.Equal("On your games list", found[0].Reason);
    }

    [Fact]
    public void Crash_handlers_installers_and_launchers_in_game_folders_are_not_games()
    {
        var sys = new FakeSystem();
        const string dir = @"C:\Program Files (x86)\Steam\steamapps\common\SomeGame\";
        sys.Add(3100, 1000, "UnityCrashHandler64.exe", window: true, path: dir + "UnityCrashHandler64.exe");
        sys.Add(3101, 1000, "vc_redist.x64.exe", window: true, path: dir + "vc_redist.x64.exe");
        sys.Add(3102, 1000, "EasyAntiCheat_EOS_Setup.exe", window: true, path: dir + "EasyAntiCheat_EOS_Setup.exe");
        sys.Add(3103, 1000, "steam.exe", window: true, path: @"C:\Program Files (x86)\Steam\steam.exe");
        var d = Detector();

        d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0);
        Assert.Empty(d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0.AddSeconds(30)));
    }

    [Fact]
    public void Child_of_a_launcher_with_a_window_is_a_game()
    {
        var sys = new FakeSystem();
        sys.Add(3000, 1000, "Battle.net.exe", window: true);
        sys.Add(3100, 3000, "Overwatch.exe", window: true, path: @"C:\Program Files (x86)\Overwatch\_retail_\Overwatch.exe");
        var d = Detector();

        d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0);
        var found = d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0.AddSeconds(5));
        Assert.Single(found);
        Assert.StartsWith("Started by", found[0].Reason);
    }

    [Fact]
    public void Fullscreen_gpu_heavy_app_is_detected_but_needs_longer()
    {
        var sys = new FakeSystem();
        sys.Add(3100, 1000, "indiegame.exe", window: true, path: @"C:\Users\me\Downloads\indiegame\indiegame.exe", gpu: 60);
        var fg = new ForegroundInfo(3100, true);
        var d = Detector();

        d.Evaluate(sys.All, FakeSystem.Ctx(), fg, null, T0);
        Assert.Empty(d.Evaluate(sys.All, FakeSystem.Ctx(), fg, null, T0.AddSeconds(5)));
        Assert.Single(d.Evaluate(sys.All, FakeSystem.Ctx(), fg, null, T0.AddSeconds(8)));
    }

    [Fact]
    public void Fullscreen_browser_video_is_not_a_game()
    {
        var sys = new FakeSystem();
        sys.Add(4000, 1000, "chrome.exe", window: true, gpu: 40);
        sys.Add(4100, 1000, "vlc.exe", window: true, gpu: 40);
        var d = Detector();

        foreach (var pid in new[] { 4000, 4100 })
        {
            var fg = new ForegroundInfo(pid, true);
            d.Evaluate(sys.All, FakeSystem.Ctx(), fg, null, T0);
            Assert.Empty(d.Evaluate(sys.All, FakeSystem.Ctx(), fg, null, T0.AddSeconds(60)));
        }
    }

    [Fact]
    public void Windows_game_list_is_used()
    {
        var sys = new FakeSystem();
        const string path = @"C:\Program Files (x86)\Overwatch\_retail_\Overwatch.exe";
        sys.Add(3100, 1000, "Overwatch.exe", window: true, path: path);
        var paths = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { path.ToUpperInvariant() };
        var d = Detector();

        d.Evaluate(sys.All, FakeSystem.Ctx(), null, paths, T0);
        Assert.Single(d.Evaluate(sys.All, FakeSystem.Ctx(), null, paths, T0.AddSeconds(4)));
    }

    [Fact]
    public void Never_games_list_and_ignored_pids_win()
    {
        var sys = new FakeSystem();
        sys.Add(3100, 1000, "mygame.exe", window: true, path: @"C:\Games\mygame.exe");
        var cfg = new AppConfig();
        cfg.SetGame("mygame.exe", false);

        Assert.Empty(Detector(cfg).Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0.AddHours(1)));

        var d = Detector();
        var ignored = new HashSet<int> { 3100 };
        d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0, ignored);
        Assert.Empty(d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0.AddSeconds(30), ignored));
    }

    [Fact]
    public void Auto_detect_off_still_honors_games_list()
    {
        var sys = new FakeSystem();
        sys.Add(3100, 1000, "eldenring.exe", window: true, path: @"D:\SteamLibrary\steamapps\common\ELDEN RING\eldenring.exe");
        sys.Add(3200, 1000, "mygame.exe", window: true);
        var cfg = new AppConfig { AutoDetectGames = false };
        cfg.SetGame("mygame.exe", true);
        var d = Detector(cfg);

        d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0);
        var found = d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0.AddSeconds(30));
        Assert.Single(found);
        Assert.Equal(3200, found[0].Pid);
    }

    [Fact]
    public void Minecraft_javaw_started_by_its_launcher_is_a_game_but_a_random_java_app_is_not()
    {
        var sys = new FakeSystem();
        sys.Add(3000, 1000, "MinecraftLauncher.exe", window: true);
        sys.Add(3100, 3000, "javaw.exe", window: true, path: @"C:\Users\me\AppData\Local\Packages\Microsoft.4297127D64EC6_8wekyb3d8bbwe\LocalCache\runtime\java-runtime-gamma\bin\javaw.exe");
        sys.Add(3200, 1000, "javaw.exe", window: true, path: @"C:\Tools\someide\javaw.exe", gpu: 50);
        var d = Detector();
        var fg = new ForegroundInfo(3200, true);

        d.Evaluate(sys.All, FakeSystem.Ctx(), fg, null, T0);
        var found = d.Evaluate(sys.All, FakeSystem.Ctx(), fg, null, T0.AddSeconds(30));
        Assert.Single(found);
        Assert.Equal(3100, found[0].Pid);
    }

    [Fact]
    public void Wallpaper_engine_from_steam_is_not_a_game()
    {
        var sys = new FakeSystem();
        sys.Add(3100, 1000, "wallpaper64.exe", window: true, gpu: 20,
            path: @"C:\Program Files (x86)\Steam\steamapps\common\wallpaper_engine\wallpaper64.exe");
        var d = Detector();
        d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0);
        Assert.Empty(d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0.AddSeconds(30)));
    }

    [Fact]
    public void Emulator_running_a_game_is_detected()
    {
        var sys = new FakeSystem();
        sys.Add(3100, 1000, "pcsx2-qt.exe", window: true, gpu: 30, path: @"C:\Emu\PCSX2\pcsx2-qt.exe");
        sys.Add(3200, 1000, "retroarch.exe", window: true, gpu: 1, path: @"C:\Emu\RetroArch\retroarch.exe");
        var d = Detector();
        d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0);
        var found = d.Evaluate(sys.All, FakeSystem.Ctx(), null, null, T0.AddSeconds(5));
        Assert.Single(found);
        Assert.Equal(3100, found[0].Pid);
    }
}
