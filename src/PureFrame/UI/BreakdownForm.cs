using System.Drawing.Drawing2D;
using PureFrame.Core;
using PureFrame.Engine;

namespace PureFrame.UI;

/// <summary>A coloured bar cut into pieces, with a legend under it. One piece per kind of program.</summary>
internal sealed class StackedBar : Control
{
    public sealed record Piece(string Label, double Value, Color Color, string Text);

    private IReadOnlyList<Piece> _pieces = Array.Empty<Piece>();
    private double _total;

    public StackedBar()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw | ControlStyles.UserPaint, true);
        BackColor = Theme.Bg;
    }

    public void Set(IReadOnlyList<Piece> pieces, double total)
    {
        _pieces = pieces;
        _total = total;
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
        var scale = DeviceDpi / 96f;
        var barH = 22 * scale;
        var bar = new RectangleF(0, 0, Width - 1, barH);
        using (var track = new SolidBrush(Theme.Card))
        using (var tp = Theme.Rounded(bar, 6 * scale))
            g.FillPath(track, tp);

        if (_total > 0)
        {
            var clip = g.Clip;
            using (var tp = Theme.Rounded(bar, 6 * scale)) g.SetClip(tp, CombineMode.Intersect);
            var x = 0f;
            foreach (var p in _pieces)
            {
                var w = (float)(p.Value / _total * bar.Width);
                if (w < 0.5f) continue;
                using var b = new SolidBrush(p.Color);
                g.FillRectangle(b, x, 0, w, barH);
                x += w;
            }
            g.Clip = clip;
        }

        // Legend: two columns of coloured dots with label and size
        var colW = Math.Max(180 * scale, Width / 3f);
        var cols = Math.Max(1, (int)(Width / colW));
        var rowH = 20 * scale;
        using var text = new SolidBrush(Theme.Text);
        using var muted = new SolidBrush(Theme.Muted);
        var fmt = new StringFormat { Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap };
        for (var i = 0; i < _pieces.Count; i++)
        {
            var p = _pieces[i];
            var cx = i % cols * colW;
            var cy = barH + 10 * scale + i / cols * rowH;
            using var dot = new SolidBrush(p.Color);
            g.FillEllipse(dot, cx, cy + 5 * scale, 8 * scale, 8 * scale);
            var label = new RectangleF(cx + 14 * scale, cy, colW - 18 * scale, rowH);
            g.DrawString(p.Label, Theme.Small, text, label, fmt);
            var size = g.MeasureString(p.Label, Theme.Small).Width + 6 * scale;
            g.DrawString(p.Text, Theme.Small, muted, new RectangleF(label.X + size - 4 * scale, cy, Math.Max(0, label.Width - size), rowH), fmt);
        }
    }

    public int WantedHeight(int width)
    {
        var scale = DeviceDpi / 96f;
        var colW = Math.Max(180 * scale, width / 3f);
        var cols = Math.Max(1, (int)(width / colW));
        var rows = (_pieces.Count + cols - 1) / cols;
        return (int)(22 * scale + 14 * scale + rows * 20 * scale);
    }
}

/// <summary>
/// "Where is it all going": CPU, RAM or video memory split by kind of program, then program by program.
/// Opens from the Usage breakdown button or by clicking a card; follows the live numbers.
/// </summary>
internal sealed class BreakdownForm : Form
{
    public enum Metric { Cpu, Ram, Vram }

    private static readonly Color[] Palette =
    {
        ColorTranslator.FromHtml("#22D3EE"), ColorTranslator.FromHtml("#8B5CF6"), ColorTranslator.FromHtml("#F472B6"),
        ColorTranslator.FromHtml("#FBBF24"), ColorTranslator.FromHtml("#34D399"), ColorTranslator.FromHtml("#60A5FA"),
        ColorTranslator.FromHtml("#FB923C"), ColorTranslator.FromHtml("#A3E635"), ColorTranslator.FromHtml("#E879F9"),
    };
    private static readonly Color Rest = ColorTranslator.FromHtml("#4B5563");

    private readonly BoostEngine _engine;
    private readonly float _scale;
    private readonly Button _cpuBtn, _ramBtn, _vramBtn;
    private readonly Label _headline = new();
    private readonly Label _note = new();
    private readonly StackedBar _bar = new();
    private readonly TableLayoutPanel _root;
    private readonly DataGridView _grid = new();
    private readonly List<Line> _lines = new();
    private Metric _metric = Metric.Ram;
    private EngineSnapshot? _last;
    private Action<EngineSnapshot>? _hook;

    private sealed record Line(string Name, string Kind, string Action, double Cpu, long Ram, long Vram, double Share, bool IsGroup, Color Dot);

    public BreakdownForm(BoostEngine engine)
    {
        _engine = engine;
        _scale = DeviceDpi / 96f;
        Text = "PureFrame - usage breakdown";
        Icon = Theme.AppIcon;
        BackColor = Theme.Bg;
        ForeColor = Theme.Text;
        Font = Theme.Body;
        AutoScaleMode = AutoScaleMode.None;
        StartPosition = FormStartPosition.CenterParent;
        Size = Theme.FitToScreen(new Size(S(980), S(780)));
        MinimumSize = Theme.FitToScreen(new Size(S(700), S(520)));

        _cpuBtn = Theme.MakeButton("CPU");
        _ramBtn = Theme.MakeButton("RAM");
        _vramBtn = Theme.MakeButton("Video memory");
        _cpuBtn.Click += (_, _) => Select(Metric.Cpu);
        _ramBtn.Click += (_, _) => Select(Metric.Ram);
        _vramBtn.Click += (_, _) => Select(Metric.Vram);

        var root = _root = new TableLayoutPanel
        {
            Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 5, Padding = new Padding(S(18), S(14), S(18), S(12)), BackColor = Theme.Bg,
        };
        root.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        root.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        root.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        root.RowStyles.Add(new RowStyle(SizeType.Absolute, S(110)));
        root.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        root.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        Controls.Add(root);

        var tabs = new FlowLayoutPanel { AutoSize = true, WrapContents = false, Margin = new Padding(0, 0, 0, S(10)) };
        tabs.Controls.AddRange(new Control[] { _cpuBtn, _ramBtn, _vramBtn });
        root.Controls.Add(tabs, 0, 0);

        _headline.Font = Theme.CardValue;
        _headline.ForeColor = Theme.Text;
        _headline.AutoSize = true;
        _headline.Margin = new Padding(0, 0, 0, S(8));
        root.Controls.Add(_headline, 0, 1);

        _bar.Dock = DockStyle.Fill;
        _bar.Margin = new Padding(0, 0, 0, S(8));
        root.Controls.Add(_bar, 0, 2);

        BuildGrid();
        root.Controls.Add(_grid, 0, 3);

        _note.Font = Theme.Small;
        _note.ForeColor = Theme.Muted;
        _note.AutoSize = true;
        _note.MaximumSize = new Size(S(900), 0);
        _note.Margin = new Padding(0, S(8), 0, 0);
        root.Controls.Add(_note, 0, 4);

        Select(Metric.Ram);
    }

    private int S(int px) => (int)Math.Round(px * _scale);

    public void ShowFor(Metric m, IWin32Window? owner)
    {
        Select(m);
        if (!Visible) Show(owner);
        if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
        Activate();
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        Theme.UseDarkTitleBar(this);
        _hook = s => { if (IsHandleCreated && Visible) BeginInvoke(() => { if (!IsDisposed) Apply(s); }); };
        _engine.SnapshotReady += _hook;
    }

    protected override void OnHandleDestroyed(EventArgs e)
    {
        if (_hook is not null) _engine.SnapshotReady -= _hook;
        base.OnHandleDestroyed(e);
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        if (e.CloseReason == CloseReason.UserClosing) { e.Cancel = true; Hide(); return; }
        base.OnFormClosing(e);
    }

    private void Select(Metric m)
    {
        _metric = m;
        foreach (var (b, mm) in new[] { (_cpuBtn, Metric.Cpu), (_ramBtn, Metric.Ram), (_vramBtn, Metric.Vram) })
        {
            b.BackColor = mm == m ? Theme.Accent : Theme.Card;
            b.ForeColor = mm == m ? Theme.Bg : Theme.Text;
            b.FlatAppearance.MouseOverBackColor = mm == m ? Theme.Accent : Theme.CardHover;
        }
        if (_last is not null) Apply(_last);
    }

    // ------------------------------------------------------------------ numbers

    private double Pick(double cpu, long ram, long vram) => _metric switch { Metric.Cpu => cpu, Metric.Ram => ram, _ => vram };

    private string Fmt(double v) => _metric == Metric.Cpu ? Format.Percent(v) : Format.Bytes((long)v);

    private void Apply(EngineSnapshot s)
    {
        _last = s;
        var groups = s.Groups.Where(g => Pick(g.Cpu, g.Ram, g.Vram) > 0.0001).OrderByDescending(g => Pick(g.Cpu, g.Ram, g.Vram)).ToList();

        // The whole that everything is a share of, and the pieces that aren't a program.
        double total;
        var extra = new List<(string Name, double Value, Color Color, string Why)>();
        var apps = groups.Sum(g => Pick(g.Cpu, g.Ram, g.Vram));
        switch (_metric)
        {
            case Metric.Cpu:
                total = 100;
                var idle = Math.Max(0, 100 - Math.Max(s.CpuPercent, apps));
                var other = Math.Max(0, s.CpuPercent - apps);
                if (other > 0.05) extra.Add(("Windows kernel, drivers, short-lived work", other, Rest, "CPU time no single program owns"));
                extra.Add(("Idle", idle, Theme.Border, "Not used"));
                _headline.Text = $"CPU {Format.Percent(s.CpuPercent)} busy  ·  {s.CpuThreads} threads";
                break;
            case Metric.Ram:
                total = s.RamTotal;
                var used = s.RamTotal - s.RamAvailable;
                var kernel = Math.Min(s.RamKernel, Math.Max(0, used - (long)apps));
                var rest = Math.Max(0, used - (long)apps - kernel);
                if (kernel > 0) extra.Add(("Windows kernel and drivers", kernel, Rest, "Held by Windows itself, not an app"));
                if (rest > 0) extra.Add(("Compressed, shared and cached", rest, ColorTranslator.FromHtml("#6B7280"), "Memory Windows keeps for speed"));
                extra.Add(("Free", s.RamAvailable, Theme.Border, "Ready for your game"));
                _headline.Text = $"{Format.Bytes(used)} used of {Format.Bytes(s.RamTotal)}  ·  {Format.Bytes(s.RamAvailable)} free";
                break;
            default:
                total = s.VramTotal > 0 ? s.VramTotal : s.VramUsed;
                var driver = Math.Max(0, s.VramUsed - (long)apps);
                if (driver > 0) extra.Add(("Driver reserved", driver, Rest, "Kept by the graphics driver, no program owns it"));
                var free = Math.Max(0, total - s.VramUsed);
                if (s.VramTotal > 0) extra.Add(("Free", free, Theme.Border, "Ready for your game"));
                _headline.Text = s.GpuAvailable
                    ? $"{Format.Bytes(s.VramUsed)} used of {Format.Bytes(s.VramTotal)}  ·  GPU {Format.Percent(s.GpuPercent)}"
                    : "Video memory counters aren't available on this PC";
                break;
        }

        var pieces = new List<StackedBar.Piece>();
        var lines = new List<Line>();
        var i = 0;
        foreach (var g in groups)
        {
            var color = Palette[i++ % Palette.Length];
            var v = Pick(g.Cpu, g.Ram, g.Vram);
            pieces.Add(new StackedBar.Piece(Classifier.Describe(g.Category), v, color, Fmt(v)));
            lines.Add(new Line(Classifier.Describe(g.Category), "", "", g.Cpu, g.Ram, g.Vram, total > 0 ? v / total * 100 : 0, true, color));
            var items = g.Items.Where(it => Pick(it.Cpu, it.Ram, it.Vram) > 0.0001).OrderByDescending(it => Pick(it.Cpu, it.Ram, it.Vram)).ToList();
            foreach (var it in items.Take(8))
                lines.Add(new Line(it.Count > 1 ? $"{it.Name}  ×{it.Count}" : it.Name, Classifier.Describe(g.Category),
                    Classifier.Describe(it.Action), it.Cpu, it.Ram, it.Vram, total > 0 ? Pick(it.Cpu, it.Ram, it.Vram) / total * 100 : 0, false, color));
            if (items.Count > 8)
            {
                var more = items.Skip(8).ToList();
                lines.Add(new Line($"{more.Count} more small ones", "", "", more.Sum(x => x.Cpu), more.Sum(x => x.Ram), more.Sum(x => x.Vram),
                    total > 0 ? more.Sum(x => Pick(x.Cpu, x.Ram, x.Vram)) / total * 100 : 0, false, color));
            }
        }
        foreach (var (name, value, color, why) in extra)
        {
            pieces.Add(new StackedBar.Piece(name, value, color, Fmt(value)));
            lines.Add(new Line(name, why, "", _metric == Metric.Cpu ? value : 0, _metric == Metric.Ram ? (long)value : 0, _metric == Metric.Vram ? (long)value : 0,
                total > 0 ? value / total * 100 : 0, true, color));
        }

        // Rounding and shared memory can push the pieces slightly past the whole: never draw outside the bar.
        _bar.Set(pieces, Math.Max(total, pieces.Sum(p => p.Value)));
        FitLegend();
        _lines.Clear();
        _lines.AddRange(lines);

        var first = _grid.FirstDisplayedScrollingRowIndex;
        _grid.RowCount = _lines.Count;
        if (first < 0) _grid.ClearSelection();
        _grid.Invalidate();
        if (first >= 0 && first < _lines.Count) { try { _grid.FirstDisplayedScrollingRowIndex = first; } catch (InvalidOperationException) { } }

        _note.Text = _metric switch
        {
            Metric.Cpu => "CPU is each program's share of the whole processor over the last couple of seconds. Programs under 'Close' or 'Pause' stop using it during a game.",
            Metric.Ram => "RAM per program is the memory only it uses, the same number Task Manager shows. Memory that programs share is in 'Compressed, shared and cached'.",
            _ => "Video memory per program is what its processes hold on the graphics card. 'Driver reserved' is memory the graphics driver keeps for itself, which no program can free.",
        };
    }

    /// <summary>Makes room for every legend line, however many kinds of program are running.</summary>
    private void FitLegend()
    {
        var wanted = _bar.WantedHeight(_bar.Width) + _bar.Margin.Vertical;
        if (Math.Abs(_root.RowStyles[2].Height - wanted) > 1) _root.RowStyles[2].Height = wanted;
    }

    protected override void OnResizeEnd(EventArgs e)
    {
        base.OnResizeEnd(e);
        FitLegend();
    }

    // ------------------------------------------------------------------ grid

    private void BuildGrid()
    {
        var g = _grid;
        g.Dock = DockStyle.Fill;
        g.VirtualMode = true;
        g.ReadOnly = true;
        g.AllowUserToAddRows = false;
        g.AllowUserToDeleteRows = false;
        g.AllowUserToResizeRows = false;
        g.MultiSelect = false;
        g.SelectionMode = DataGridViewSelectionMode.FullRowSelect;
        g.RowHeadersVisible = false;
        g.BorderStyle = BorderStyle.None;
        g.CellBorderStyle = DataGridViewCellBorderStyle.SingleHorizontal;
        g.ColumnHeadersBorderStyle = DataGridViewHeaderBorderStyle.None;
        g.EnableHeadersVisualStyles = false;
        g.BackgroundColor = Theme.Panel;
        g.GridColor = Theme.Border;
        g.ColumnHeadersHeightSizeMode = DataGridViewColumnHeadersHeightSizeMode.DisableResizing;
        g.ColumnHeadersHeight = S(34);
        g.RowTemplate.Height = S(28);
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

        var heads = new[] { "Program", "What it is", "When a game starts", "CPU", "RAM", "VRAM", "Share" };
        var weights = new[] { 28f, 19f, 18f, 8f, 10f, 10f, 8f };
        for (var i = 0; i < heads.Length; i++)
        {
            var col = new DataGridViewTextBoxColumn
            {
                HeaderText = heads[i], AutoSizeMode = DataGridViewAutoSizeColumnMode.Fill, FillWeight = weights[i],
                SortMode = DataGridViewColumnSortMode.NotSortable,
            };
            if (i >= 3)
            {
                col.DefaultCellStyle.Alignment = DataGridViewContentAlignment.MiddleRight;
                col.HeaderCell.Style.Alignment = DataGridViewContentAlignment.MiddleRight;
            }
            g.Columns.Add(col);
        }

        g.CellValueNeeded += (_, e) =>
        {
            if (e.RowIndex < 0 || e.RowIndex >= _lines.Count) return;
            var l = _lines[e.RowIndex];
            e.Value = e.ColumnIndex switch
            {
                0 => l.IsGroup ? l.Name.ToUpperInvariant() : "      " + l.Name,
                1 => l.Kind,
                2 => l.Action,
                3 => l.Cpu > 0.05 ? Format.Percent(l.Cpu) : "-",
                4 => l.Ram > 0 ? Format.Bytes(l.Ram) : "-",
                5 => l.Vram > 0 ? Format.Bytes(l.Vram) : "-",
                6 => l.Share >= 0.05 ? Format.Percent(l.Share) : "-",
                _ => "",
            };
        };

        g.CellFormatting += (_, e) =>
        {
            if (e.RowIndex < 0 || e.RowIndex >= _lines.Count || e.CellStyle is null) return;
            var l = _lines[e.RowIndex];
            if (l.IsGroup)
            {
                e.CellStyle.Font = Theme.Bold;
                e.CellStyle.BackColor = Theme.Card;
                e.CellStyle.SelectionBackColor = Theme.Card;
                if (e.ColumnIndex == 0) e.CellStyle.ForeColor = l.Dot;
            }
            else
            {
                if (e.ColumnIndex == 1) e.CellStyle.ForeColor = Theme.Muted;
                if (e.ColumnIndex == 2) e.CellStyle.ForeColor = l.Action == "Close" ? Theme.Danger : l.Action == "Pause" ? Theme.Warn : Theme.Success;
                // Dim the numbers that aren't the metric being looked at.
                var focus = _metric switch { Metric.Cpu => 3, Metric.Ram => 4, _ => 5 };
                if (e.ColumnIndex is 3 or 4 or 5 && e.ColumnIndex != focus) e.CellStyle.ForeColor = Theme.Muted;
            }
        };
    }
}
