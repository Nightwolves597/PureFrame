using PureFrame.Core;
using Xunit;

namespace PureFrame.Core.Tests;

public class PlanBuilderTests
{
    private static BoostPlan Build(FakeSystem sys, AppConfig? cfg = null, int self = 5000, params int[] games)
    {
        var classifier = new Classifier(cfg ?? new AppConfig());
        return new PlanBuilder(classifier).Build(sys.All, FakeSystem.Ctx(self, games));
    }

    [Fact]
    public void Windows_and_services_are_never_touched()
    {
        var sys = new FakeSystem();
        sys.Add(1100, 900, "randomservice.exe", session: 0);
        var plan = Build(sys);

        Assert.All(new[] { 4, 700, 900, 1000, 1100 }, pid => Assert.Equal(BoostAction.Keep, plan.Get(pid)!.Action));
        Assert.Equal(ProcessCategory.Critical, plan.Get(1100)!.Category);
    }

    [Fact]
    public void Your_lists_also_work_for_programs_without_an_exe_extension()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "some-agent");
        var cfg = new AppConfig();
        cfg.SetOverride("some-agent", BoostAction.Keep);

        Assert.Equal(BoostAction.Keep, Build(sys, cfg).Get(2000)!.Action);
    }

    [Fact]
    public void Ordinary_apps_and_tray_apps_are_closed()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "someapp.exe", window: true);
        sys.Add(2100, 1000, "onedrive.exe");
        var plan = Build(sys);

        Assert.Equal(BoostAction.Close, plan.Get(2000)!.Action);
        Assert.Equal(ProcessCategory.App, plan.Get(2000)!.Category);
        Assert.Equal(BoostAction.Close, plan.Get(2100)!.Action);
        Assert.Equal(ProcessCategory.Background, plan.Get(2100)!.Category);
    }

    [Fact]
    public void Game_and_everything_it_started_is_kept()
    {
        var sys = new FakeSystem();
        sys.Add(3000, 1000, "steam.exe", window: true);
        sys.Add(3100, 3000, "mygame.exe", window: true);
        sys.Add(3200, 3100, "mygame_helper_thing.exe");
        var plan = Build(sys, games: 3100);

        Assert.Equal(ProcessCategory.Game, plan.Get(3100)!.Category);
        Assert.Equal(BoostAction.Keep, plan.Get(3200)!.Action);
        Assert.Equal(ProcessCategory.Game, plan.Get(3200)!.Category);
        Assert.Equal(ProcessCategory.Launcher, plan.Get(3000)!.Category);
        Assert.Equal(BoostAction.Keep, plan.Get(3000)!.Action);
    }

    [Fact]
    public void Keep_passes_down_from_launchers_but_not_from_explorer()
    {
        var sys = new FakeSystem();
        sys.Add(3000, 1000, "battle.net.exe", window: true);
        sys.Add(3050, 3000, "someblizzardhelper.exe");
        sys.Add(3060, 1000, "someotherhelper.exe");
        var plan = Build(sys);

        Assert.Equal(BoostAction.Keep, plan.Get(3050)!.Action);
        Assert.Equal(BoostAction.Close, plan.Get(3060)!.Action);
    }

    [Fact]
    public void Monitoring_tools_security_anticheat_and_hardware_are_kept()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "MSIAfterburner.exe", window: true);
        sys.Add(2001, 1000, "RTSS.exe");
        sys.Add(2002, 1000, "HWiNFO64.exe", window: true);
        sys.Add(2003, 1000, "PresentMon-2.3.0-x64.exe");
        sys.Add(2004, 1000, "vgtray.exe");
        sys.Add(2005, 1000, "EasyAntiCheat_EOS.exe");
        sys.Add(2006, 1000, "lghub_agent.exe");
        sys.Add(2007, 1000, "Razer Synapse Service Process.exe");
        sys.Add(2008, 1000, "SecurityHealthSystray.exe");
        sys.Add(2009, 1000, "FanControl.exe", window: true);
        var plan = Build(sys);

        for (var pid = 2000; pid <= 2009; pid++)
            Assert.Equal(BoostAction.Keep, plan.Get(pid)!.Action);
        Assert.Equal(ProcessCategory.Monitoring, plan.Get(2003)!.Category);
        Assert.Equal(ProcessCategory.AntiCheat, plan.Get(2005)!.Category);
    }

    [Fact]
    public void Chrome_children_form_one_group_with_the_main_process_as_root()
    {
        var sys = new FakeSystem();
        sys.Add(4000, 1000, "chrome.exe", window: true);
        sys.Add(4001, 4000, "chrome.exe");
        sys.Add(4002, 4000, "chrome.exe");
        sys.Add(4003, 4002, "chrome.exe");
        var plan = Build(sys);

        var root = plan.Get(4000)!;
        Assert.True(root.IsGroupRoot);
        Assert.Equal(ProcessCategory.Browser, root.Category);
        Assert.Equal(new[] { 4000, 4001, 4002, 4003 }, root.GroupPids.OrderBy(x => x));
        Assert.False(plan.Get(4003)!.IsGroupRoot);
        Assert.Single(plan.ActionRoots);
    }

    [Fact]
    public void Child_with_different_name_is_its_own_group()
    {
        var sys = new FakeSystem();
        sys.Add(4000, 1000, "someapp.exe", window: true);
        sys.Add(4001, 4000, "msedgewebview2.exe");
        var plan = Build(sys);

        Assert.True(plan.Get(4000)!.IsGroupRoot);
        Assert.True(plan.Get(4001)!.IsGroupRoot);
        Assert.Equal(2, plan.ActionRoots.Count());
    }

    [Fact]
    public void Work_apps_and_browsers_are_closed_but_runtimes_terminals_and_vms_are_paused()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "WINWORD.EXE", window: true);
        sys.Add(2001, 1000, "Code.exe", window: true);
        sys.Add(2002, 1000, "firefox.exe", window: true);
        sys.Add(2003, 1000, "node.exe");
        sys.Add(2004, 1000, "vmware-vmx.exe");
        sys.Add(2005, 1000, "WindowsTerminal.exe", window: true);
        sys.Add(2006, 1000, "7zG.exe", window: true);
        var plan = Build(sys);

        for (var pid = 2000; pid <= 2002; pid++)
            Assert.Equal(BoostAction.Close, plan.Get(pid)!.Action);
        for (var pid = 2003; pid <= 2006; pid++)
            Assert.Equal(BoostAction.Suspend, plan.Get(pid)!.Action);
    }

    [Fact]
    public void With_close_work_apps_off_unsaved_work_apps_are_paused()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "WINWORD.EXE", window: true);
        sys.Add(2001, 1000, "Code.exe", window: true);
        sys.Add(2002, 1000, "firefox.exe", window: true);
        var plan = Build(sys, new AppConfig { CloseWorkApps = false });

        for (var pid = 2000; pid <= 2002; pid++)
            Assert.Equal(BoostAction.Suspend, plan.Get(pid)!.Action);
    }

    [Fact]
    public void Your_close_list_beats_being_started_by_a_launcher()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "steam.exe", window: true);
        sys.Add(2001, 2000, "steamwebhelper.exe");
        var cfg = new AppConfig();
        cfg.SetOverride("steamwebhelper.exe", BoostAction.Close);
        var plan = Build(sys, cfg);

        Assert.Equal(BoostAction.Keep, plan.Get(2000)!.Action);
        Assert.Equal(BoostAction.Close, plan.Get(2001)!.Action);
    }

    [Fact]
    public void Windows_extras_are_closed_and_windows_core_is_kept()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "SearchHost.exe");
        sys.Add(2001, 1000, "Widgets.exe");
        sys.Add(2002, 2001, "msedgewebview2.exe");
        sys.Add(2003, 1000, "dwm.exe");
        sys.Add(2004, 1000, "DefenderSessionHelper.exe");
        sys.Add(2005, 1000, "FnHotkeyCapsLKNumLK.exe");
        sys.Add(2006, 1000, "PanGPA.exe");
        var plan = Build(sys);

        Assert.Equal(ProcessCategory.WindowsExtra, plan.Get(2000)!.Category);
        Assert.Equal(BoostAction.Close, plan.Get(2000)!.Action);
        Assert.Equal(BoostAction.Close, plan.Get(2001)!.Action);
        Assert.Equal(BoostAction.Close, plan.Get(2002)!.Action);
        Assert.All(new[] { 2003, 2004, 2005, 2006 }, pid => Assert.Equal(BoostAction.Keep, plan.Get(pid)!.Action));

        var off = Build(sys, new AppConfig { CloseWindowsExtras = false });
        Assert.Equal(BoostAction.Keep, off.Get(2000)!.Action);
    }

    [Fact]
    public void PureFrame_and_the_terminal_that_started_it_are_kept()
    {
        var sys = new FakeSystem();
        sys.Add(4500, 1000, "WindowsTerminal.exe", window: true);
        sys.Add(4600, 4500, "pwsh.exe");
        sys.Add(5000, 4600, "PureFrame.exe", window: true);
        var plan = Build(sys, self: 5000);

        Assert.Equal(BoostAction.Keep, plan.Get(5000)!.Action);
        Assert.Equal(BoostAction.Keep, plan.Get(4600)!.Action);
        Assert.Equal(BoostAction.Keep, plan.Get(4500)!.Action);
    }

    [Fact]
    public void A_parent_that_started_after_the_child_is_not_trusted()
    {
        // pid 3000 is a new process that reused the ID of the child's dead parent.
        var sys = new FakeSystem();
        sys.Add(3100, 3000, "orphan.exe", start: 100);
        sys.Add(3000, 1000, "steam.exe", start: 99_999);
        var plan = Build(sys);

        Assert.Equal(BoostAction.Close, plan.Get(3100)!.Action);
    }

    [Fact]
    public void Voice_chat_media_and_streaming_follow_the_settings()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "Discord.exe", window: true);
        sys.Add(2001, 1000, "Spotify.exe", window: true);
        sys.Add(2002, 1000, "obs64.exe", window: true);

        var defaults = Build(sys);
        Assert.Equal(BoostAction.Close, defaults.Get(2000)!.Action);
        Assert.Equal(BoostAction.Close, defaults.Get(2001)!.Action);
        Assert.Equal(BoostAction.Keep, defaults.Get(2002)!.Action);

        var keepAll = Build(sys, new AppConfig { KeepVoiceChat = true, KeepMediaPlayers = true });
        Assert.Equal(BoostAction.Keep, keepAll.Get(2000)!.Action);
        Assert.Equal(BoostAction.Keep, keepAll.Get(2001)!.Action);
    }

    [Fact]
    public void Your_lists_override_built_in_rules_but_not_safety_rules()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "discord.exe", window: true);
        sys.Add(2001, 1000, "notepad.exe", window: true);
        sys.Add(2002, 1000, "vgtray.exe");
        var cfg = new AppConfig();
        cfg.SetOverride("Discord", BoostAction.Keep);
        cfg.SetOverride("notepad", BoostAction.Close);
        cfg.SetOverride("vgtray.exe", BoostAction.Close);
        var plan = Build(sys, cfg);

        Assert.Equal(BoostAction.Keep, plan.Get(2000)!.Action);
        Assert.Equal(BoostAction.Close, plan.Get(2001)!.Action);
        Assert.Equal(BoostAction.Keep, plan.Get(2002)!.Action);
    }

    [Fact]
    public void Suspend_mode_pauses_instead_of_closing()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "someapp.exe", window: true);
        sys.Add(2001, 1000, "traything.exe");
        var plan = Build(sys, new AppConfig { WindowedApps = BoostAction.Suspend, BackgroundApps = BoostAction.Suspend });

        Assert.Equal(BoostAction.Suspend, plan.Get(2000)!.Action);
        Assert.Equal(BoostAction.Suspend, plan.Get(2001)!.Action);
    }

    [Fact]
    public void Launchers_get_lower_priority()
    {
        var sys = new FakeSystem();
        sys.Add(3000, 1000, "steamwebhelper.exe");
        var plan = Build(sys);
        Assert.True(plan.Get(3000)!.LowerPriority);
    }

    [Fact]
    public void Processes_it_cannot_open_are_left_alone()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "elevatedthing.exe", accessible: false);
        var plan = Build(sys);
        Assert.Equal(BoostAction.Keep, plan.Get(2000)!.Action);
        Assert.Equal(ProcessCategory.NoAccess, plan.Get(2000)!.Category);
    }

    [Fact]
    public void Whatever_started_the_game_is_kept()
    {
        var sys = new FakeSystem();
        sys.Add(4500, 1000, "WindowsTerminal.exe", window: true);
        sys.Add(4600, 4500, "pwsh.exe");
        sys.Add(4700, 4600, "javaw.exe", window: true);
        sys.Add(4800, 1000, "WindowsTerminal.exe", window: true);
        var plan = Build(sys, games: 4700);

        Assert.Equal(BoostAction.Keep, plan.Get(4500)!.Action);
        Assert.Equal(BoostAction.Keep, plan.Get(4600)!.Action);
        Assert.StartsWith("Started the game", plan.Get(4600)!.Reason);
        Assert.Equal(BoostAction.Suspend, plan.Get(4800)!.Action);
    }

    [Fact]
    public void Screenshot_tools_and_frame_generation_tools_are_kept()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "ShareX.exe");
        sys.Add(2001, 1000, "LosslessScaling.exe", window: true);
        sys.Add(2002, 1000, "flux.exe");
        var plan = Build(sys);
        Assert.All(new[] { 2000, 2001, 2002 }, pid => Assert.Equal(BoostAction.Keep, plan.Get(pid)!.Action));
    }

    [Fact]
    public void Helpers_of_a_paused_app_are_paused_with_it_not_ended()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "devenv.exe", window: true);
        sys.Add(2001, 2000, "ServiceHub.Host.dotnet.x64.exe");
        sys.Add(2002, 2000, "MSBuild.exe");
        var plan = Build(sys, new AppConfig { CloseWorkApps = false });

        Assert.Equal(BoostAction.Suspend, plan.Get(2001)!.Action);
        Assert.Equal(BoostAction.Suspend, plan.Get(2002)!.Action);
    }

    [Fact]
    public void Helpers_of_a_closing_work_app_are_in_its_group()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "devenv.exe", window: true);
        sys.Add(2001, 2000, "ServiceHub.Host.dotnet.x64.exe");
        sys.Add(2002, 2000, "MSBuild.exe");
        var plan = Build(sys);

        var root = plan.Get(2000)!;
        Assert.True(root.IsGroupRoot);
        Assert.Equal(BoostAction.Close, root.Action);
        Assert.Contains(2001, root.GroupPids);
        Assert.Contains(2002, root.GroupPids);
        Assert.Single(plan.ActionRoots);
    }

    [Fact]
    public void Installers_and_updaters_are_paused_not_ended()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "SomeAppSetup.exe");
        sys.Add(2001, 1000, "OneDriveStandaloneUpdater.exe");
        var plan = Build(sys);

        Assert.Equal(BoostAction.Suspend, plan.Get(2000)!.Action);
        Assert.Equal(BoostAction.Suspend, plan.Get(2001)!.Action);
    }

    [Fact]
    public void Launchers_and_control_centers_get_efficiency_mode_but_audio_and_input_tools_do_not()
    {
        var sys = new FakeSystem();
        sys.Add(2000, 1000, "steam.exe", window: true);
        sys.Add(2001, 1000, "Lenovo Legion Toolkit.exe");
        sys.Add(2002, 1000, "voicemeeter8x64.exe");
        sys.Add(2003, 1000, "lghub_agent.exe");
        sys.Add(2004, 2000, "gameoverlayui64.exe");
        var plan = Build(sys);

        Assert.True(plan.Get(2000)!.Efficiency);
        Assert.True(plan.Get(2001)!.Efficiency);
        Assert.False(plan.Get(2002)!.Efficiency);
        Assert.False(plan.Get(2003)!.Efficiency);
        Assert.False(plan.Get(2004)!.Efficiency);
        Assert.False(Build(sys, new AppConfig { EfficiencyModeForKeptTools = false }).Get(2000)!.Efficiency);
    }
}
