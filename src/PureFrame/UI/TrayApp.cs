using System.ComponentModel;
using System.Diagnostics;
using Microsoft.Win32;
using PureFrame.Core;
using PureFrame.Engine;
using PureFrame.Platform;

namespace PureFrame.UI;

/// <summary>Lives in the tray: owns the engine, the dashboard, the hotkey and the tray menu.</summary>
internal sealed class TrayApp : ApplicationContext
{
    // Ctrl + Alt + Shift + B
    private const uint ModAlt = 0x1, ModControl = 0x2, ModShift = 0x4, ModNoRepeat = 0x4000, KeyB = 0x42;

    public static TrayApp? Current { get; private set; }

    private readonly BoostEngine _engine;
    private readonly MainForm _form;
    private readonly NotifyIcon _tray;
    private readonly HotkeyWindow _hotkey;
    private readonly ToolStripMenuItem _startupItem;
    private readonly ToolStripMenuItem _statusItem;
    private readonly EventWaitHandle _showSignal;
    private readonly RegisteredWaitHandle _showWait;
    private AppConfig _cfg;
    private bool _hiddenHintShown;
    private bool _exiting;

    public TrayApp(bool startHidden, bool forceShow = false)
    {
        Current = this;
        var firstRun = !File.Exists(AppPaths.ConfigFile);
        _cfg = AppConfig.Load(AppPaths.ConfigFile);
        if (firstRun) TrySave(_cfg);

        if (!startHidden)
        {
            // Opened by hand: this is the copy you want to use from now on.
            try { Startup.FollowThisExe(); } catch (Exception ex) { Logger.Write($"Couldn't update automatic start: {ex.Message}"); }
        }

        _engine = new BoostEngine(_cfg.Clone());
        _form = new MainForm(_engine, () => _cfg, SaveConfig);
        _ = _form.Handle; // create the window handle now so log lines and updates can be posted to it

        _statusItem = new ToolStripMenuItem("Watching for games") { Enabled = false };
        _startupItem = new ToolStripMenuItem("Start automatically", null, (_, _) => ToggleStartup()) { Checked = SafeStartupEnabled() };
        _form.ShowAutoStart(_startupItem.Checked);
        var menu = new ContextMenuStrip();
        menu.Items.Add(new ToolStripMenuItem("Open PureFrame", null, (_, _) => _form.ShowDashboard()) { Font = Theme.Bold });
        menu.Items.Add(_statusItem);
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Boost now", null, (_, _) => _engine.BoostNow());
        menu.Items.Add("Restore everything", null, (_, _) => _engine.Restore());
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Settings...", null, (_, _) => _form.OpenSettings());
        menu.Items.Add(_startupItem);
        menu.Items.Add("Open log folder", null, (_, _) => AppPaths.OpenFolder(AppPaths.DataDir));
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Exit", null, (_, _) => Exit());
        Theme.StyleMenu(menu);

        _tray = new NotifyIcon
        {
            Icon = Theme.TrayIcon(SystemInformation.SmallIconSize),
            Text = "PureFrame: watching for games",
            ContextMenuStrip = menu,
            Visible = true,
        };
        _tray.MouseClick += (_, e) => { if (e.Button == MouseButtons.Left) _form.ShowDashboard(); };

        _engine.Notify += (title, text) => OnUi(() => _tray.ShowBalloonTip(5000, title, text, ToolTipIcon.None));
        _engine.BoostStateChanged += game => OnUi(() => SetStatus(game switch
        {
            null => "Watching for games",
            "" => "Boost on (manual)",
            _ => $"Boosting {game}",
        }));

        _hotkey = new HotkeyWindow(ModControl | ModAlt | ModShift | ModNoRepeat, KeyB, () => _engine.ToggleFromHotkey());
        if (!_hotkey.Registered) Logger.Write("The hotkey Ctrl+Alt+Shift+B is taken by another app, so it's off.");

        // A second copy of PureFrame asks this one to show itself.
        _showSignal = SingleInstance.CreateShowEvent();
        _showWait = ThreadPool.RegisterWaitForSingleObject(_showSignal, (_, _) => OnUi(() => _form.ShowDashboard()), null, -1, false);

        SystemEvents.SessionEnding += OnSessionEnding;
        _engine.Start();

        if (forceShow || (!startHidden && (!_cfg.StartMinimized || firstRun)))
        {
            _form.ShowDashboard();
            if (!_cfg.AskedAutoStart && !_startupItem.Checked && !Startup.RunningFromTemp) OnUi(AskAutoStart);
        }
        else if (firstRun) _tray.ShowBalloonTip(5000, "PureFrame is running", "It's in the tray, watching for games.", ToolTipIcon.None);
    }

    private void OnUi(Action a)
    {
        if (_exiting || !_form.IsHandleCreated) return;
        try { _form.BeginInvoke(a); } catch (InvalidOperationException) { }
    }

    private void SetStatus(string text)
    {
        _statusItem.Text = text;
        var tip = "PureFrame: " + text;
        _tray.Text = tip.Length > 63 ? tip[..63] : tip;
    }

    private void SaveConfig(AppConfig cfg)
    {
        cfg.Normalize();
        TrySave(cfg);
        _cfg = cfg;
        _engine.UpdateConfig(cfg.Clone());
        RefreshStartup();
    }

    private void RefreshStartup()
    {
        _startupItem.Checked = SafeStartupEnabled();
        _form.ShowAutoStart(_startupItem.Checked);
    }

    private void AskAutoStart()
    {
        var yes = MessageBox.Show(_form,
            "Start PureFrame automatically?\n\n"
            + "It will open hidden in the tray when you sign in to Windows, so every game is detected and boosted without you opening anything.\n\n"
            + "You can change this any time with the checkbox in this window.",
            "PureFrame: automatic start", MessageBoxButtons.YesNo, MessageBoxIcon.Question) == DialogResult.Yes;
        _cfg.AskedAutoStart = true;
        TrySave(_cfg);
        if (yes) SetStartup(true);
    }

    private static void TrySave(AppConfig cfg)
    {
        try { cfg.Save(AppPaths.ConfigFile); }
        catch (Exception ex) { Logger.Write($"Couldn't save settings: {ex.Message}"); }
    }

    private static bool SafeStartupEnabled()
    {
        try { return Startup.IsEnabled(); } catch { return false; }
    }

    public void ToggleStartup() => SetStartup(!_startupItem.Checked);

    private void SetStartup(bool on)
    {
        try { Startup.Set(on); }
        catch (Exception ex) { Logger.Write($"Couldn't change automatic start: {ex.Message}"); }
        RefreshStartup();
        if (_startupItem.Checked == on)
            Logger.Write(on ? "PureFrame will start by itself when you sign in to Windows." : "PureFrame won't start by itself anymore.");
        else
            MessageBox.Show(on
                    ? "Windows didn't let PureFrame turn on automatic start. The log has the details."
                    : "Automatic start was set up as admin, so turning it off needs admin too. Click Restart as admin, then try again.",
                "PureFrame", MessageBoxButtons.OK, MessageBoxIcon.Warning);
    }

    public void ShowHiddenHint()
    {
        if (_hiddenHintShown) return;
        _hiddenHintShown = true;
        _tray.ShowBalloonTip(4000, "Still running", "PureFrame keeps watching from the tray. Right-click the icon to exit.", ToolTipIcon.None);
    }

    public void RestartAsAdmin()
    {
        try
        {
            // --wait: wait for this copy to close first. --show: open the window, so you can see it worked.
            Process.Start(new ProcessStartInfo(Environment.ProcessPath!, "--wait --show") { UseShellExecute = true, Verb = "runas" });
            Logger.Write("Restarting as admin...");
            Exit();
        }
        catch (Win32Exception)
        {
            // You said no to the admin prompt. Keep running as is.
            Logger.Write("Restart as admin was cancelled.");
        }
        catch (Exception ex)
        {
            Logger.Write($"Couldn't restart as admin: {ex.Message}");
            MessageBox.Show("PureFrame couldn't restart as admin. Right-click PureFrame.exe and choose Run as administrator instead.",
                "PureFrame", MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
    }

    private void OnSessionEnding(object? sender, SessionEndingEventArgs e)
    {
        // Windows is signing out or shutting down: resume paused apps so they can save and exit,
        // but don't reopen anything. If the shutdown is cancelled, PureFrame carries on.
        _engine.PrepareForShutdown(TimeSpan.FromSeconds(8));
    }

    public void Exit()
    {
        if (_exiting) return;
        _exiting = true;
        Logger.Write("PureFrame is exiting.");
        try
        {
            _engine.Stop(relaunchApps: true, TimeSpan.FromSeconds(30));
            SystemEvents.SessionEnding -= OnSessionEnding;
            _showWait.Unregister(null);
            _showSignal.Dispose();
            _hotkey.Dispose();
            _tray.Visible = false;
            _tray.Dispose();
            _form.Dispose();
        }
        catch (Exception ex) { Logger.Write($"While exiting: {ex.Message}"); }
        finally { ExitThread(); } // whatever happens above, never linger and block the next copy
    }
}
