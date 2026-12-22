using PureFrame.Core;
using PureFrame.Engine;
using PureFrame.Platform;

namespace PureFrame.UI;

/// <summary>The dashboard: live CPU / RAM / VRAM, every app and what happens to it when a game starts.</summary>
internal sealed class MainForm : Form
{
    private readonly BoostEngine _engine;
    private readonly Func<AppConfig> _getConfig;
    private readonly Action<AppConfig> _saveConfig;
    private readonly float _scale;

    private readonly StatusPill _pill = new();
    private readonly StatCard _cpuCard = new();
    private readonly StatCard _ramCard = new();
    private readonly StatCard _vramCard = new();
    private readonly StatCard _boostCard = new();
    private readonly DataGridView _grid = new();
    private readonly ListBox _log = new();
    private readonly Label _summary = new();
    private readonly Button _boostButton;
    private readonly Button _restoreButton;
    private readonly ContextMenuStrip _rowMenu = new();
    private BreakdownForm? _breakdown;

    private List<ProcessRow> _rows = new();
    private string _sortKey = "vram";
    private bool _sortDesc = true;

    private static readonly string[] Columns = { "Process", "Type", "When a game starts", "CPU", "RAM", "VRAM", "GPU" };
    private static readonly string[] SortKeys = { "name", "type", "action", "cpu", "ram", "vram", "gpu" };

    public MainForm(BoostEngine engine, Func<AppConfig> getConfig, Action<AppConfig> saveConfig)
    {
        _engine = engine;
        _getConfig = getConfig;
        _saveConfig = saveConfig;
        _scale = DeviceDpi / 96f;

        Text = "PureFrame";
        Icon = Theme.AppIcon;
        BackColor = Theme.Bg;
        ForeColor = Theme.Text;
        Font = Theme.Body;
        AutoScaleMode = AutoScaleMode.None;
        StartPosition = FormStartPosition.CenterScreen;
        Size = Theme.FitToScreen(new Size(S(1120), S(760)));
        MinimumSize = Theme.FitToScreen(new Size(S(860), S(560)));
        ShowInTaskbar = true;

        _boostButton = Theme.MakeButton("Boost now", primary: true);
        _restoreButton = Theme.MakeButton("Restore everything");
        BuildLayout();
        BuildGrid();
        BuildRowMenu();

        _boostButton.Click += (_, _) => _engine.BoostNow();
        _restoreButton.Click += (_, _) => _engine.Restore();
        _engine.SnapshotReady += s => { if (IsHandleCreated) BeginInvoke(() => Apply(s)); };
        Logger.Line += line => { if (IsHandleCreated) BeginInvoke(() => AddLog(line)); };

        SetIdleCards();
        _pill.Set("Watching for games", Theme.Success);
    }

    private readonly CheckBox _autoStart = new()
    {
        Text = "Start automatically with Windows", AutoSize = true, AutoCheck = false, FlatStyle = FlatStyle.Flat,
        ForeColor = Theme.Text, Font = Theme.Small, Anchor = AnchorStyles.Right,
    };

    public void ShowAutoStart(bool on) => _autoStart.Checked = on;

    private int S(int px) => (int)Math.Round(px * _scale);

    // ------------------------------------------------------------------ layout

    private void BuildLayout()
    {
        var root = new TableLayoutPanel
        {
            Dock = DockStyle.Fill,
            ColumnCount = 1,
            RowCount = 6,
            Padding = new Padding(S(18), S(14), S(18), S(10)),
            BackColor = Theme.Bg,
        };
        root.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        root.RowStyles.Add(new RowStyle(SizeType.AutoSize));          // header
        root.RowStyles.Add(new RowStyle(SizeType.Absolute, S(112)));  // cards
        root.RowStyles.Add(new RowStyle(SizeType.AutoSize));          // list title
        root.RowStyles.Add(new RowStyle(SizeType.Percent, 100));      // grid
        root.RowStyles.Add(new RowStyle(SizeType.Absolute, S(130)));  // log
        root.RowStyles.Add(new RowStyle(SizeType.AutoSize));          // footer
        Controls.Add(root);

        // Header: logo, name, status, buttons
        var header = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 3, AutoSize = true, Margin = new Padding(0, 0, 0, S(12)) };
        header.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        header.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        header.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));

        var logo = new PictureBox { Image = Theme.Logo, SizeMode = PictureBoxSizeMode.Zoom, Size = new Size(S(46), S(46)), Margin = new Padding(0, 0, S(12), 0) };
        var titles = new FlowLayoutPanel { FlowDirection = FlowDirection.TopDown, AutoSize = true, WrapContents = false, Margin = new Padding(0) };
        titles.Controls.Add(new Label { Text = "PureFrame", Font = Theme.Title, ForeColor = Theme.Text, AutoSize = true, Margin = new Padding(0) });
        titles.Controls.Add(new Label
        {
            Text = "Closes what your game doesn't need, brings it all back when you're done.",
            Font = Theme.Small, ForeColor = Theme.Muted, AutoSize = true, Margin = new Padding(S(2), 0, 0, 0),
        });

        var right = new FlowLayoutPanel { FlowDirection = FlowDirection.LeftToRight, AutoSize = true, WrapContents = false, Anchor = AnchorStyles.Right, Margin = new Padding(0, S(8), 0, 0) };
        var settings = Theme.MakeButton("Settings");
        settings.Click += (_, _) => OpenSettings();
        var details = Theme.MakeButton("Usage breakdown");
        details.Click += (_, _) => OpenBreakdown(BreakdownForm.Metric.Ram);
        right.Controls.Add(_pill);
        right.Controls.Add(details);
        right.Controls.Add(_boostButton);
        right.Controls.Add(_restoreButton);
        right.Controls.Add(settings);

        header.Controls.Add(logo, 0, 0);
        header.Controls.Add(titles, 1, 0);
        header.Controls.Add(right, 2, 0);
        root.Controls.Add(header, 0, 0);

        // Cards
        var cards = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 4, RowCount = 1, Margin = new Padding(0, 0, 0, S(14)) };
        for (var i = 0; i < 4; i++) cards.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 25));
        _boostCard.Margin = new Padding(0);
        foreach (var (card, metric) in new[] { (_cpuCard, BreakdownForm.Metric.Cpu), (_ramCard, BreakdownForm.Metric.Ram), (_vramCard, BreakdownForm.Metric.Vram) })
        {
            card.Cursor = Cursors.Hand;
            card.Click += (_, _) => OpenBreakdown(metric);
        }
        cards.Controls.Add(_cpuCard, 0, 0);
        cards.Controls.Add(_ramCard, 1, 0);
        cards.Controls.Add(_vramCard, 2, 0);
        cards.Controls.Add(_boostCard, 3, 0);
        root.Controls.Add(cards, 0, 1);

        // List title
        var listHeader = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 3, AutoSize = true, Margin = new Padding(0, 0, 0, S(6)) };
        listHeader.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        listHeader.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        listHeader.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        listHeader.Controls.Add(new Label { Text = "What's running", Font = Theme.Section, ForeColor = Theme.Text, AutoSize = true, Margin = new Padding(0, 0, S(12), 0) }, 0, 0);
        _summary.AutoSize = true;
        _summary.ForeColor = Theme.Muted;
        _summary.Font = Theme.Small;
        _summary.Margin = new Padding(0, S(3), 0, 0);
        _summary.Text = "Right-click an app to always keep, close or pause it, or to mark it as a game.";
        listHeader.Controls.Add(_summary, 1, 0);
        _autoStart.FlatAppearance.BorderColor = Theme.Border;
        _autoStart.FlatAppearance.CheckedBackColor = Theme.Accent;
        _autoStart.Margin = new Padding(S(12), 0, 0, 0);
        _autoStart.Click += (_, _) => TrayApp.Current?.ToggleStartup();
        listHeader.Controls.Add(_autoStart, 2, 0);
        root.Controls.Add(listHeader, 0, 2);

        root.Controls.Add(_grid, 0, 3);

        // Log
        _log.Dock = DockStyle.Fill;
        _log.BackColor = Theme.Panel;
        _log.ForeColor = Theme.Muted;
        _log.BorderStyle = BorderStyle.None;
        _log.Font = Theme.Small;
        _log.IntegralHeight = false;
        _log.HorizontalScrollbar = true;
        _log.SelectionMode = SelectionMode.None;
        Theme.DarkScrollBars(_log);
        foreach (var line in Logger.Recent()) _log.Items.Add(line); // what happened before this window existed
        var logWrap = new Panel { Dock = DockStyle.Fill, Padding = new Padding(S(10), S(8), S(10), S(6)), BackColor = Theme.Panel, Margin = new Padding(0, S(12), 0, S(8)) };
        logWrap.Controls.Add(_log);
        root.Controls.Add(logWrap, 0, 4);

        // Footer
        var footer = new FlowLayoutPanel { Dock = DockStyle.Fill, AutoSize = true, WrapContents = false, Margin = new Padding(0) };
        footer.Controls.Add(new Label
        {
            Text = "Hotkey: Ctrl+Alt+Shift+B boosts the game in front, press it again to restore.",
            ForeColor = Theme.Muted, Font = Theme.Small, AutoSize = true, Margin = new Padding(0, S(2), S(16), 0),
        });
        if (!ProcessControl.IsElevated)
        {
            footer.Controls.Add(new Label
            {
                Text = "Not running as admin: Windows services and admin apps are left alone.",
                ForeColor = Theme.Warn, Font = Theme.Small, AutoSize = true, Margin = new Padding(0, S(2), S(6), 0),
            });
            var link = new LinkLabel
            {
                Text = "Restart as admin", AutoSize = true, Font = Theme.Small, LinkColor = Theme.Accent,
                ActiveLinkColor = Theme.Text, Margin = new Padding(0, S(2), 0, 0),
            };
            link.LinkClicked += (_, _) => TrayApp.Current?.RestartAsAdmin();
            footer.Controls.Add(link);
        }
        root.Controls.Add(footer, 0, 5);
    }

    private void BuildGrid()
    {
        var g = _grid;
        g.Dock = DockStyle.Fill;
        g.VirtualMode = true;
        g.ReadOnly = true;
        g.AllowUserToAddRows = false;
        g.AllowUserToDeleteRows = false;
        g.AllowUserToResizeRows = false;
        g.AllowUserToOrderColumns = false;
        g.MultiSelect = false;
        g.SelectionMode = DataGridViewSelectionMode.FullRowSelect;
        g.RowHeadersVisible = false;
        g.BorderStyle = BorderStyle.None;
        g.CellBorderStyle = DataGridViewCellBorderStyle.SingleHorizontal;
        g.ColumnHeadersBorderStyle = DataGridViewHeaderBorderStyle.None;
        g.EnableHeadersVisualStyles = false;
        g.BackgroundColor = Theme.Panel;
        g.GridColor = Theme.Border;
        g.ShowCellToolTips = true;
        g.ColumnHeadersHeightSizeMode = DataGridViewColumnHeadersHeightSizeMode.DisableResizing;
        g.ColumnHeadersHeight = S(34);
        g.RowTemplate.Height = S(30);
        g.DefaultCellStyle.BackColor = Theme.Panel;
        g.DefaultCellStyle.ForeColor = Theme.Text;
        g.DefaultCellStyle.SelectionBackColor = Theme.Selection;
        g.DefaultCellStyle.SelectionForeColor = Theme.Text;
        g.DefaultCellStyle.Font = Theme.Body;
        g.DefaultCellStyle.Padding = new Padding(S(8), 0, S(8), 0);
        g.ColumnHeadersDefaultCellStyle.BackColor = Theme.Card;
        g.ColumnHeadersDefaultCellStyle.ForeColor = Theme.Muted;
        g.ColumnHeadersDefaultCellStyle.SelectionBackColor = Theme.Card;
        g.ColumnHeadersDefaultCellStyle.Font = Theme.Small;
        g.ColumnHeadersDefaultCellStyle.Padding = new Padding(S(8), 0, S(8), 0);
        typeof(DataGridView).GetProperty("DoubleBuffered", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)
            ?.SetValue(g, true);
        Theme.DarkScrollBars(g);

        var weights = new[] { 30f, 14f, 18f, 8f, 10f, 10f, 8f };
        for (var i = 0; i < Columns.Length; i++)
        {
            var col = new DataGridViewTextBoxColumn
            {
                HeaderText = Columns[i],
                AutoSizeMode = DataGridViewAutoSizeColumnMode.Fill,
                FillWeight = weights[i],
                SortMode = DataGridViewColumnSortMode.Programmatic,
            };
            if (i >= 3) col.DefaultCellStyle.Alignment = DataGridViewContentAlignment.MiddleRight;
            if (i >= 3) col.HeaderCell.Style.Alignment = DataGridViewContentAlignment.MiddleRight;
            g.Columns.Add(col);
        }

        g.CellValueNeeded += (_, e) =>
        {
            if (e.RowIndex < 0 || e.RowIndex >= _rows.Count) return;
            var r = _rows[e.RowIndex];
            e.Value = e.ColumnIndex switch
            {
                0 => r.Count > 1 ? $"{r.Name}  ×{r.Count}" : r.Name,
                1 => Classifier.Describe(r.Category),
                2 => ActionText(r),
                3 => Format.Percent(r.Cpu),
                4 => Format.Bytes(r.Ram),
                5 => r.Vram > 0 ? Format.Bytes(r.Vram) : "-",
                6 => r.Gpu > 0.05 ? Format.Percent(r.Gpu) : "-",
                _ => "",
            };
        };

        g.CellFormatting += (_, e) =>
        {
            if (e.RowIndex < 0 || e.RowIndex >= _rows.Count || e.CellStyle is null) return;
            var r = _rows[e.RowIndex];
            if (e.ColumnIndex == 2)
            {
                e.CellStyle.ForeColor = ActionColor(r);
                e.CellStyle.SelectionForeColor = ActionColor(r);
                e.CellStyle.Font = Theme.Bold;
            }
            else if (e.ColumnIndex == 5 && r.Vram >= 256L * 1024 * 1024)
            {
                e.CellStyle.ForeColor = Theme.Warn;
            }
            else if (e.ColumnIndex == 1)
            {
                e.CellStyle.ForeColor = Theme.Muted;
            }
        };

        g.CellToolTipTextNeeded += (_, e) =>
        {
            if (e.RowIndex < 0 || e.RowIndex >= _rows.Count) return;
            var r = _rows[e.RowIndex];
            e.ToolTipText = $"{r.Reason}\n{r.Path ?? r.Name}";
        };

        g.ColumnHeaderMouseClick += (_, e) =>
        {
            var key = SortKeys[e.ColumnIndex];
            _sortDesc = key == _sortKey ? !_sortDesc : key is not ("name" or "type" or "action");
            _sortKey = key;
            foreach (DataGridViewColumn c in g.Columns) c.HeaderCell.SortGlyphDirection = SortOrder.None;
            g.Columns[e.ColumnIndex].HeaderCell.SortGlyphDirection = _sortDesc ? SortOrder.Descending : SortOrder.Ascending;
            ShowRows(_rows);
        };

        g.CellMouseDown += (_, e) =>
        {
            if (e.Button == MouseButtons.Right && e.RowIndex >= 0 && e.RowIndex < _rows.Count)
                g.CurrentCell = g.Rows[e.RowIndex].Cells[Math.Max(0, e.ColumnIndex)];
        };
        g.ContextMenuStrip = _rowMenu;
    }

    private string ActionText(ProcessRow r)
    {
        if (r.Paused) return "Paused";
        if (r.Category == ProcessCategory.Game) return "Game (boosted)";
        return r.Action switch
        {
            BoostAction.Keep => "Keep",
            BoostAction.Close => r.Category == ProcessCategory.Browser ? "Close (tabs reopen)" : "Close",
            BoostAction.Suspend => "Pause",
            _ => "",
        };
    }

    private static Color ActionColor(ProcessRow r)
    {
        if (r.Paused) return Theme.Warn;
        if (r.Category == ProcessCategory.Game) return Theme.Accent;
        return r.Action switch
        {
            BoostAction.Close => Theme.Danger,
            BoostAction.Suspend => Theme.Warn,
            _ => Theme.Success,
        };
    }

    private void BuildRowMenu()
    {
        ProcessRow? Selected() => _grid.CurrentCell is { RowIndex: var i } && i >= 0 && i < _rows.Count ? _rows[i] : null;

        void Change(Action<AppConfig, string> edit, string message)
        {
            var row = Selected();
            if (row is null) return;
            var cfg = _getConfig().Clone();
            edit(cfg, row.Name);
            _saveConfig(cfg);
            Logger.Write(string.Format(message, row.Name));
        }

        _rowMenu.Items.Add("Always keep this", null, (_, _) => Change((c, n) => c.SetOverride(n, BoostAction.Keep), "{0} will always be kept."));
        _rowMenu.Items.Add("Always close this", null, (_, _) => Change((c, n) => c.SetOverride(n, BoostAction.Close), "{0} will always be closed during games."));
        _rowMenu.Items.Add("Always pause this", null, (_, _) => Change((c, n) => c.SetOverride(n, BoostAction.Suspend), "{0} will always be paused during games."));
        _rowMenu.Items.Add("Use the default rule", null, (_, _) => Change((c, n) => c.SetOverride(n, null), "{0} is back to the default rule."));
        _rowMenu.Items.Add(new ToolStripSeparator());
        _rowMenu.Items.Add("This is a game", null, (_, _) => Change((c, n) => c.SetGame(n, true), "{0} is on your games list."));
        _rowMenu.Items.Add("This is never a game", null, (_, _) => Change((c, n) => c.SetGame(n, false), "{0} will never be treated as a game."));
        _rowMenu.Items.Add(new ToolStripSeparator());
        _rowMenu.Items.Add("Show file location", null, (_, _) => AppPaths.ShowInExplorer(Selected()?.Path));
        _rowMenu.Opening += (_, e) =>
        {
            var row = Selected();
            if (row is null || row.Category is ProcessCategory.Critical or ProcessCategory.Self) { e.Cancel = true; return; }
            var locked = row.Category is ProcessCategory.Security or ProcessCategory.AntiCheat;
            for (var i = 0; i < 4; i++) _rowMenu.Items[i].Enabled = !locked;
        };
        Theme.StyleMenu(_rowMenu);
    }

    // ------------------------------------------------------------------ updates

    private void Apply(EngineSnapshot s)
    {
        var cores = Environment.ProcessorCount;
        _cpuCard.Set("CPU", Format.Percent(s.CpuPercent), $"{cores} threads", (float)(s.CpuPercent / 100), Theme.Accent);

        var used = s.RamTotal - s.RamAvailable;
        _ramCard.Set("Memory", $"{Format.Bytes(used)} / {Format.Bytes(s.RamTotal)}", $"{Format.Bytes(s.RamAvailable)} free",
            s.RamTotal > 0 ? (float)used / s.RamTotal : 0, Theme.Violet);

        // Where the VRAM goes: apps (what PureFrame can close), Windows itself (the desktop compositor dwm.exe,
        // Explorer: can't be closed), and memory the driver keeps for itself that no process owns.
        var reserved = Math.Max(0, s.VramUsed - s.VramApps - s.VramWindows);
        var breakdown = $"Apps {Format.Bytes(s.VramApps)}  ·  Windows {Format.Bytes(s.VramWindows)}  ·  Driver {Format.Bytes(reserved)}";
        var vramTitle = $"Video memory  ·  {ShortGpuName(s.GpuName)}  ·  GPU {Format.Percent(s.GpuPercent)}";
        if (s.GpuAvailable && s.VramTotal > 0)
            _vramCard.Set(vramTitle, $"{Format.Bytes(s.VramUsed)} / {Format.Bytes(s.VramTotal)}",
                breakdown, (float)s.VramUsed / s.VramTotal, Theme.Accent);
        else if (s.GpuAvailable)
            _vramCard.Set(vramTitle, Format.Bytes(s.VramUsed), breakdown, null, Theme.Accent);
        else
            _vramCard.Set("Video memory", "n/a", "GPU counters aren't available on this PC", null, Theme.Muted);

        if (s.BoostActive)
        {
            var since = s.BoostStartedUtc is { } t ? Format.Duration(DateTime.UtcNow - t) : "";
            var what = s.ManualBoost ? "Manual boost" : s.GameName ?? "Game";
            _boostCard.Set("Boost on", what, $"{since}  ·  closed {s.ClosedCount}, paused {s.PausedCount}  ·  ~{Format.Bytes(s.RamFreed)} RAM, {Format.Bytes(s.VramFreed)} VRAM freed", null, Theme.Accent);
            _pill.Set(s.ManualBoost ? "Boost on (manual)" : $"Boosting {s.GameName}", Theme.Accent);
            _boostButton.Enabled = false;
            _restoreButton.Enabled = true;
        }
        else
        {
            SetIdleCards();
            _pill.Set("Watching for games", Theme.Success);
            _boostButton.Enabled = true;
            _restoreButton.Enabled = false;
        }

        var closing = s.Rows.Where(r => r.Action == BoostAction.Close && r.Category != ProcessCategory.Game).ToList();
        var pausing = s.Rows.Where(r => r.Action == BoostAction.Suspend).ToList();
        _summary.Text = s.BoostActive
            ? "Game running. New background programs are closed as they start. Right-click an app to change its rule."
            : $"When a game starts: {closing.Count} {(closing.Count == 1 ? "app closes" : "apps close")} (~{Format.Bytes(closing.Sum(r => r.Ram))} RAM, {Format.Bytes(closing.Sum(r => r.Vram))} VRAM), {pausing.Count} {(pausing.Count == 1 ? "pauses" : "pause")}. Right-click to change.";

        ShowRows(s.Rows.ToList());
    }

    private void SetIdleCards() =>
        _boostCard.Set("Boost", "Watching", "Start a game and PureFrame takes over", null, Theme.Success);

    private void ShowRows(List<ProcessRow> rows)
    {
        var selected = _grid.CurrentCell is { RowIndex: var i } && i >= 0 && i < _rows.Count ? _rows[i].Name : null;
        var firstVisible = _grid.FirstDisplayedScrollingRowIndex;

        IEnumerable<ProcessRow> sorted = _sortKey switch
        {
            "name" => rows.OrderBy(r => r.Name, StringComparer.OrdinalIgnoreCase),
            "type" => rows.OrderBy(r => Classifier.Describe(r.Category)).ThenByDescending(r => r.Ram),
            "action" => rows.OrderBy(r => ActionText(r)).ThenByDescending(r => r.Ram),
            "cpu" => rows.OrderBy(r => r.Cpu),
            "ram" => rows.OrderBy(r => r.Ram),
            "gpu" => rows.OrderBy(r => r.Gpu),
            _ => rows.OrderBy(r => r.Vram).ThenBy(r => r.Ram),
        };
        if (_sortDesc) sorted = sorted.Reverse();
        _rows = sorted.ToList();

        _grid.RowCount = _rows.Count;
        _grid.Invalidate();

        if (selected is not null)
        {
            var idx = _rows.FindIndex(r => r.Name == selected);
            if (idx >= 0 && _grid.CurrentCell?.RowIndex != idx)
                _grid.CurrentCell = _grid.Rows[idx].Cells[_grid.CurrentCell?.ColumnIndex ?? 0];
        }
        if (firstVisible >= 0 && firstVisible < _rows.Count)
        {
            try { _grid.FirstDisplayedScrollingRowIndex = firstVisible; } catch (InvalidOperationException) { }
        }
    }

    private void AddLog(string line)
    {
        _log.Items.Add(line);
        while (_log.Items.Count > 400) _log.Items.RemoveAt(0);
        _log.TopIndex = Math.Max(0, _log.Items.Count - 1);
    }

    // ------------------------------------------------------------------ window behaviour

    /// <summary>The "where is it all going" window: CPU, RAM or video memory, kind by kind and program by program.</summary>
    public void OpenBreakdown(BreakdownForm.Metric metric)
    {
        _breakdown ??= new BreakdownForm(_engine);
        _breakdown.ShowFor(metric, this);
        _engine.SetUiVisible(true); // refresh right away
    }

    public void OpenSettings()
    {
        using var dlg = new SettingsForm(_getConfig().Clone());
        if (dlg.ShowDialog(Visible ? this : null) == DialogResult.OK) _saveConfig(dlg.Result);
    }

    public void ShowDashboard()
    {
        if (!Visible) Show();
        if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
        Activate();
        _engine.SetUiVisible(true);
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        Theme.UseDarkTitleBar(this);
    }

    protected override void OnVisibleChanged(EventArgs e)
    {
        base.OnVisibleChanged(e);
        if (!Visible) _breakdown?.Hide(); // its numbers stop updating when the dashboard is hidden
        _engine.SetUiVisible(Visible && WindowState != FormWindowState.Minimized);
    }

    protected override void OnResize(EventArgs e)
    {
        base.OnResize(e);
        _engine.SetUiVisible(Visible && WindowState != FormWindowState.Minimized);
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        // The X hides the dashboard; PureFrame keeps watching from the tray. Use Exit in the tray menu to quit.
        if (e.CloseReason == CloseReason.UserClosing)
        {
            e.Cancel = true;
            Hide();
            TrayApp.Current?.ShowHiddenHint();
            return;
        }
        _breakdown?.Dispose();
        base.OnFormClosing(e);
    }

    private static string ShortGpuName(string name)
    {
        foreach (var prefix in new[] { "NVIDIA GeForce ", "NVIDIA ", "AMD Radeon(TM) ", "AMD Radeon ", "AMD ", "Intel(R) ", "Intel " })
            if (name.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) return name[prefix.Length..];
        return name;
    }
}
