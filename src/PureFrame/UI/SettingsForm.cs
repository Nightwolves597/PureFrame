using PureFrame.Core;
using PureFrame.Platform;

namespace PureFrame.UI;

internal sealed class SettingsForm : Form
{
    private readonly AppConfig _cfg;
    private readonly float _scale;
    private readonly ToolTip _tips = new() { AutoPopDelay = 15000, InitialDelay = 300 };

    // detection
    private CheckBox _autoDetect = null!, _library = null!, _winList = null!, _launcherKids = null!, _fullscreen = null!;
    private NumericUpDown _gpuThreshold = null!, _exitGrace = null!;
    // actions
    private ComboBox _windowed = null!, _background = null!, _enforce = null!;
    private CheckBox _keepVoice = null!, _keepMedia = null!, _keepStreaming = null!, _force = null!, _reopen = null!, _trim = null!;
    private NumericUpDown _closeTimeout = null!;
    // tweaks
    private ComboBox _priority = null!, _power = null!;
    private CheckBox _lowerLaunchers = null!, _closeWork = null!, _closeExtras = null!, _services = null!, _visual = null!, _eco = null!, _record = null!, _mute = null!, _trimKept = null!;
    // app
    private CheckBox _startup = null!, _startMin = null!, _notify = null!, _showWindows = null!;
    // lists
    private TextBox _games = null!, _never = null!, _keep = null!, _close = null!, _pause = null!;

    public AppConfig Result => _cfg;

    public SettingsForm(AppConfig cfg)
    {
        _cfg = cfg;
        _scale = DeviceDpi / 96f;
        Text = "PureFrame settings";
        Icon = Theme.AppIcon;
        BackColor = Theme.Bg;
        ForeColor = Theme.Text;
        Font = Theme.Body;
        AutoScaleMode = AutoScaleMode.None;
        StartPosition = FormStartPosition.CenterParent;
        Size = Theme.FitToScreen(new Size(S(980), S(820)));
        MinimumSize = Theme.FitToScreen(new Size(S(760), S(600)));
        MinimizeBox = false;
        ShowInTaskbar = false;
        Build();
        LoadValues(cfg);
    }

    private int S(int px) => (int)Math.Round(px * _scale);

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        Theme.UseDarkTitleBar(this);
    }

    // ------------------------------------------------------------------ building blocks

    private Label SectionLabel(string text) => new()
    {
        Text = text, Font = Theme.Section, ForeColor = Theme.Accent, AutoSize = true, Margin = new Padding(0, S(14), 0, S(6)),
    };

    private CheckBox Check(string text, string? tip = null)
    {
        var c = new CheckBox
        {
            Text = text, AutoSize = true, ForeColor = Theme.Text, FlatStyle = FlatStyle.Flat, Margin = new Padding(0, S(3), 0, S(3)),
        };
        c.FlatAppearance.BorderColor = Theme.Border;
        c.FlatAppearance.CheckedBackColor = Theme.Accent;
        if (tip is not null) _tips.SetToolTip(c, tip);
        return c;
    }

    private ComboBox Combo(params string[] items)
    {
        var c = new ComboBox
        {
            DropDownStyle = ComboBoxStyle.DropDownList, FlatStyle = FlatStyle.Flat, BackColor = Theme.Card, ForeColor = Theme.Text,
            Width = S(230), Margin = new Padding(0, S(2), 0, S(6)),
        };
        c.Items.AddRange(items);
        return c;
    }

    private NumericUpDown Number(int min, int max)
    {
        return new NumericUpDown
        {
            Minimum = min, Maximum = max, Width = S(70), BackColor = Theme.Card, ForeColor = Theme.Text,
            BorderStyle = BorderStyle.FixedSingle, Margin = new Padding(0, S(2), S(8), S(4)),
        };
    }

    private Control Row(string label, Control input, string? tip = null)
    {
        var p = new FlowLayoutPanel { AutoSize = true, WrapContents = false, Margin = new Padding(0) };
        var l = new Label { Text = label, AutoSize = true, ForeColor = Theme.Text, Margin = new Padding(0, S(5), S(8), 0) };
        p.Controls.Add(l);
        p.Controls.Add(input);
        if (tip is not null) { _tips.SetToolTip(l, tip); _tips.SetToolTip(input, tip); }
        return p;
    }

    private Control Labeled(string label, Control input)
    {
        var p = new FlowLayoutPanel { AutoSize = true, FlowDirection = FlowDirection.TopDown, WrapContents = false, Margin = new Padding(0, 0, 0, S(4)) };
        p.Controls.Add(new Label { Text = label, AutoSize = true, ForeColor = Theme.Muted, Font = Theme.Small, Margin = new Padding(0, S(4), 0, 0) });
        p.Controls.Add(input);
        return p;
    }

    private TextBox ListEditor() => new()
    {
        Multiline = true, ScrollBars = ScrollBars.Vertical, AcceptsReturn = true, BackColor = Theme.Card, ForeColor = Theme.Text,
        BorderStyle = BorderStyle.FixedSingle, Dock = DockStyle.Fill, Font = Theme.Small, WordWrap = false,
    };

    private FlowLayoutPanel Column() => new()
    {
        FlowDirection = FlowDirection.TopDown, WrapContents = false, AutoSize = true, Dock = DockStyle.Fill,
        Margin = new Padding(0, 0, S(24), 0),
    };

    // ------------------------------------------------------------------ layout

    private void Build()
    {
        var root = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 3, Padding = new Padding(S(20), S(6), S(20), S(14)) };
        root.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        root.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        root.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        root.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        Controls.Add(root);

        var columns = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 2, AutoSize = true };
        columns.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        columns.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));

        // Left column: detection and what happens to apps
        var left = Column();
        left.Controls.Add(SectionLabel("Finding games"));
        left.Controls.Add(_autoDetect = Check("Detect games automatically", "Off = only exes on your games list start a boost."));
        left.Controls.Add(_library = Check("Games installed by Steam, Epic, GOG, Xbox, Riot, EA, Ubisoft..."));
        left.Controls.Add(_winList = Check("Games Windows itself recognizes (Game Bar's list)"));
        left.Controls.Add(_launcherKids = Check("Apps a game launcher starts"));
        left.Controls.Add(_fullscreen = Check("Any fullscreen app working the GPU hard",
            "Catches games from anywhere. Browsers, video players and work apps are never counted."));
        left.Controls.Add(Row("GPU load needed (%)", _gpuThreshold = Number(1, 100)));
        left.Controls.Add(Row("Wait after a game closes (s)", _exitGrace = Number(2, 120),
            "So a launcher handing over to the real game doesn't end the boost."));

        left.Controls.Add(SectionLabel("While a game runs"));
        left.Controls.Add(Labeled("Apps with a window", _windowed = Combo("Close them (frees RAM + VRAM)", "Pause them (keeps their state)")));
        left.Controls.Add(Labeled("Background and tray apps", _background = Combo("Close them (frees RAM + VRAM)", "Pause them (keeps their state)")));
        left.Controls.Add(_closeWork = Check("Close editors, Office and other browsers too",
            "Like clicking X. Anything that asks to save is paused instead, so no work is lost. Off: they're paused."));
        left.Controls.Add(_closeExtras = Check("Close Windows search, widgets and Phone Link",
            "They use RAM and some VRAM. Windows starts them again the next time you open search or widgets."));
        left.Controls.Add(_keepVoice = Check("Keep voice chat (Discord, TeamSpeak...)"));
        left.Controls.Add(_keepMedia = Check("Keep music players (Spotify...)"));
        left.Controls.Add(_keepStreaming = Check("Keep streaming / recording apps (OBS...)", "Closing these would end a live stream or recording."));
        left.Controls.Add(_force = Check("Force-close apps that refuse to close",
            "Off: an app that won't close is paused instead. Apps asking to save are never forced."));
        left.Controls.Add(_reopen = Check("Reopen closed apps when the game ends", "Chrome, Edge, Brave and friends come back with their tabs."));
        left.Controls.Add(_trim = Check("Move paused apps out of RAM", "Windows brings their memory back automatically when they resume."));
        left.Controls.Add(Labeled("Programs that start during the game", _enforce = Combo(
            "Close background ones (recommended)", "Close everything, even apps I open", "Leave them alone")));
        left.Controls.Add(Row("Time an app gets to close (s)", _closeTimeout = Number(1, 30)));

        // Right column: tweaks, app, lists
        var right = Column();
        right.Controls.Add(SectionLabel("System tweaks during a game"));
        right.Controls.Add(Labeled("Game CPU priority", _priority = Combo("Normal", "Above normal (recommended)", "High")));
        right.Controls.Add(_lowerLaunchers = Check("Lower launcher priority (Steam, Epic...)", "They stay running (games need them) but get less CPU time."));
        right.Controls.Add(Labeled("Windows power mode", _power = Combo("Don't change it", "Best performance (back after the game)")));
        right.Controls.Add(_services = Check("Pause Windows services a game doesn't need (needs admin)",
            "Search indexing, SysMain, telemetry, Windows Update, printing and more. Started again after the game."
            + (ProcessControl.IsElevated ? "" : " PureFrame isn't running as admin right now, so this is skipped.")));
        right.Controls.Add(_visual = Check("Turn off transparency and animations",
            "Less work for the desktop compositor (dwm.exe) on your GPU. Put back after the game."));
        right.Controls.Add(_record = Check("Pause Game Bar background recording",
            "It keeps a rolling video buffer on your GPU. Takes effect for games started after the boost. Put back after."));
        right.Controls.Add(_mute = Check("Hide Windows pop-up notifications during the game",
            "Nothing is lost, they just don't appear. Put back after."));
        right.Controls.Add(_trimKept = Check("Move kept launchers' memory out of RAM",
            "Steam, control centers and similar stay running, but their idle memory goes to the page file. Windows brings it back if needed."));
        right.Controls.Add(_eco = Check("Efficiency mode for launchers and control centers",
            "They keep running but on low-power CPU time, so they can't cause spikes. Never audio, input or overlays."));

        right.Controls.Add(SectionLabel("PureFrame"));
        right.Controls.Add(_startup = Check("Start with Windows",
            "When PureFrame runs as admin, this also starts it as admin at sign-in (no prompt), so services can be paused."));
        right.Controls.Add(_startMin = Check("Start hidden in the tray"));
        right.Controls.Add(_notify = Check("Show notifications"));
        right.Controls.Add(_showWindows = Check("Show Windows' own processes in the list"));

        right.Controls.Add(SectionLabel("Your lists"));
        right.Controls.Add(new Label
        {
            Text = "One exe per line, like discord.exe. These win over the built-in rules\n(except security software and anti-cheat, which are always kept).",
            ForeColor = Theme.Muted, Font = Theme.Small, AutoSize = true, Margin = new Padding(0, 0, 0, S(6)),
        });

        columns.Controls.Add(left, 0, 0);
        columns.Controls.Add(right, 1, 0);

        var lists = new TableLayoutPanel { Dock = DockStyle.Top, ColumnCount = 5, RowCount = 2, Height = S(170), Margin = new Padding(0, S(8), 0, 0) };
        for (var i = 0; i < 5; i++) lists.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 20));
        lists.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        lists.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        var titles = new[] { "Games", "Never games", "Always keep", "Always close", "Always pause" };
        var boxes = new[] { _games = ListEditor(), _never = ListEditor(), _keep = ListEditor(), _close = ListEditor(), _pause = ListEditor() };
        for (var i = 0; i < 5; i++)
        {
            lists.Controls.Add(new Label { Text = titles[i], ForeColor = Theme.Muted, Font = Theme.Small, AutoSize = true, Margin = new Padding(0, 0, 0, S(3)) }, i, 0);
            boxes[i].Margin = new Padding(0, 0, i < 4 ? S(8) : 0, 0);
            lists.Controls.Add(boxes[i], i, 1);
        }

        var scroll = new Panel { Dock = DockStyle.Fill, AutoScroll = true };
        var stack = new TableLayoutPanel { Dock = DockStyle.Top, ColumnCount = 1, AutoSize = true };
        stack.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        stack.Controls.Add(columns, 0, 0);
        stack.Controls.Add(lists, 0, 1);
        scroll.Controls.Add(stack);
        root.Controls.Add(new Label { Text = "Settings", Font = Theme.Title, ForeColor = Theme.Text, AutoSize = true, Margin = new Padding(0, S(6), 0, 0) }, 0, 0);
        root.Controls.Add(scroll, 0, 1);

        // Buttons
        var buttons = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 2, AutoSize = true, Margin = new Padding(0, S(12), 0, 0) };
        buttons.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        buttons.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        var folders = new FlowLayoutPanel { AutoSize = true, WrapContents = false, Margin = new Padding(0) };
        var openCfg = Theme.MakeButton("Open settings folder");
        openCfg.Margin = new Padding(0, 0, S(6), 0);
        openCfg.Click += (_, _) => AppPaths.OpenFolder(AppPaths.ConfigDir);
        var openLog = Theme.MakeButton("Open log folder");
        openLog.Click += (_, _) => AppPaths.OpenFolder(AppPaths.DataDir);
        folders.Controls.Add(openCfg);
        folders.Controls.Add(openLog);

        var actions = new FlowLayoutPanel { AutoSize = true, WrapContents = false, Anchor = AnchorStyles.Right, Margin = new Padding(0) };
        var cancel = Theme.MakeButton("Cancel");
        cancel.DialogResult = DialogResult.Cancel;
        var save = Theme.MakeButton("Save", primary: true);
        save.Click += (_, _) => { Store(); DialogResult = DialogResult.OK; Close(); };
        actions.Controls.Add(cancel);
        actions.Controls.Add(save);
        buttons.Controls.Add(folders, 0, 0);
        buttons.Controls.Add(actions, 1, 0);
        root.Controls.Add(buttons, 0, 2);

        AcceptButton = save;
        CancelButton = cancel;
        _autoDetect.CheckedChanged += (_, _) => UpdateEnabled();
        _fullscreen.CheckedChanged += (_, _) => UpdateEnabled();
    }

    private void UpdateEnabled()
    {
        foreach (var c in new Control[] { _library, _winList, _launcherKids, _fullscreen }) c.Enabled = _autoDetect.Checked;
        _gpuThreshold.Enabled = _autoDetect.Checked && _fullscreen.Checked;
    }

    // ------------------------------------------------------------------ load / store

    private static string Lines(IEnumerable<string> items) => string.Join(Environment.NewLine, items);

    private static List<string> FromLines(TextBox box) =>
        box.Lines.Select(l => l.Trim()).Where(l => l.Length > 0 && !l.StartsWith('#')).ToList();

    private void LoadValues(AppConfig c)
    {
        _autoDetect.Checked = c.AutoDetectGames;
        _library.Checked = c.UseLibraryFolders;
        _winList.Checked = c.UseWindowsGameList;
        _launcherKids.Checked = c.UseLauncherChildren;
        _fullscreen.Checked = c.UseFullscreenHeuristic;
        _gpuThreshold.Value = Math.Clamp(c.FullscreenGpuThreshold, 1, 100);
        _exitGrace.Value = Math.Clamp(c.GameExitGraceSeconds, 2, 120);

        _windowed.SelectedIndex = c.WindowedApps == BoostAction.Suspend ? 1 : 0;
        _background.SelectedIndex = c.BackgroundApps == BoostAction.Suspend ? 1 : 0;
        _keepVoice.Checked = c.KeepVoiceChat;
        _keepMedia.Checked = c.KeepMediaPlayers;
        _keepStreaming.Checked = c.KeepStreamingApps;
        _force.Checked = c.ForceCloseStubbornApps;
        _reopen.Checked = c.ReopenAppsAfterGame;
        _trim.Checked = c.TrimPausedAppsMemory;
        _enforce.SelectedIndex = c.Enforce switch { EnforceMode.Everything => 1, EnforceMode.Off => 2, _ => 0 };
        _closeTimeout.Value = Math.Clamp(c.CloseTimeoutSeconds, 1, 30);

        _priority.SelectedIndex = (int)c.GamePriority;
        _lowerLaunchers.Checked = c.LowerLauncherPriority;
        _power.SelectedIndex = c.PowerMode == PowerModeSetting.BestPerformance ? 1 : 0;
        _closeWork.Checked = c.CloseWorkApps;
        _closeExtras.Checked = c.CloseWindowsExtras;
        _services.Checked = c.StopWindowsServices;
        _visual.Checked = c.TurnOffVisualEffects;
        _eco.Checked = c.EfficiencyModeForKeptTools;
        _record.Checked = c.PauseGameRecording;
        _mute.Checked = c.MuteNotifications;
        _trimKept.Checked = c.TrimKeptToolsMemory;

        _startup.Checked = Startup.IsEnabled();
        _startMin.Checked = c.StartMinimized;
        _notify.Checked = c.ShowNotifications;
        _showWindows.Checked = c.ShowWindowsProcesses;

        _games.Text = Lines(c.Games);
        _never.Text = Lines(c.NeverGames);
        _keep.Text = Lines(c.AlwaysKeep);
        _close.Text = Lines(c.AlwaysClose);
        _pause.Text = Lines(c.AlwaysPause);
        UpdateEnabled();
    }

    private void Store()
    {
        var c = _cfg;
        c.AutoDetectGames = _autoDetect.Checked;
        c.UseLibraryFolders = _library.Checked;
        c.UseWindowsGameList = _winList.Checked;
        c.UseLauncherChildren = _launcherKids.Checked;
        c.UseFullscreenHeuristic = _fullscreen.Checked;
        c.FullscreenGpuThreshold = (int)_gpuThreshold.Value;
        c.GameExitGraceSeconds = (int)_exitGrace.Value;

        c.WindowedApps = _windowed.SelectedIndex == 1 ? BoostAction.Suspend : BoostAction.Close;
        c.BackgroundApps = _background.SelectedIndex == 1 ? BoostAction.Suspend : BoostAction.Close;
        c.KeepVoiceChat = _keepVoice.Checked;
        c.KeepMediaPlayers = _keepMedia.Checked;
        c.KeepStreamingApps = _keepStreaming.Checked;
        c.ForceCloseStubbornApps = _force.Checked;
        c.ReopenAppsAfterGame = _reopen.Checked;
        c.TrimPausedAppsMemory = _trim.Checked;
        c.Enforce = _enforce.SelectedIndex switch { 1 => EnforceMode.Everything, 2 => EnforceMode.Off, _ => EnforceMode.BackgroundOnly };
        c.CloseTimeoutSeconds = (int)_closeTimeout.Value;

        c.GamePriority = (GamePriority)Math.Max(0, _priority.SelectedIndex);
        c.LowerLauncherPriority = _lowerLaunchers.Checked;
        c.PowerMode = _power.SelectedIndex == 1 ? PowerModeSetting.BestPerformance : PowerModeSetting.DontChange;
        c.CloseWorkApps = _closeWork.Checked;
        c.CloseWindowsExtras = _closeExtras.Checked;
        c.StopWindowsServices = _services.Checked;
        c.TurnOffVisualEffects = _visual.Checked;
        c.EfficiencyModeForKeptTools = _eco.Checked;
        c.PauseGameRecording = _record.Checked;
        c.MuteNotifications = _mute.Checked;
        c.TrimKeptToolsMemory = _trimKept.Checked;

        c.StartMinimized = _startMin.Checked;
        c.ShowNotifications = _notify.Checked;
        c.ShowWindowsProcesses = _showWindows.Checked;
        try { Startup.Set(_startup.Checked); }
        catch (Exception ex) { Logger.Write($"Couldn't change 'Start with Windows': {ex.Message}"); }

        c.Games = FromLines(_games);
        c.NeverGames = FromLines(_never);
        c.AlwaysKeep = FromLines(_keep);
        c.AlwaysClose = FromLines(_close);
        c.AlwaysPause = FromLines(_pause);
        c.Normalize();
    }
}
