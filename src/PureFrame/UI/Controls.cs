using System.Drawing.Drawing2D;

namespace PureFrame.UI;

/// <summary>A rounded dashboard card: small title, big value, a detail line and an optional usage bar.</summary>
internal sealed class StatCard : Control
{
    private string _title = "";
    private string _value = "";
    private string _detail = "";
    private float? _progress;
    private Color _accent = Theme.Accent;

    public StatCard()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw
                 | ControlStyles.UserPaint | ControlStyles.SupportsTransparentBackColor, true);
        BackColor = Theme.Bg;
        Margin = new Padding(0, 0, 12, 0);
        Dock = DockStyle.Fill;
        MinimumSize = new Size(150, 96);
    }

    public void Set(string title, string value, string detail, float? progress, Color accent)
    {
        if (title == _title && value == _value && detail == _detail && progress == _progress && accent == _accent) return;
        _title = title;
        _value = value;
        _detail = detail;
        _progress = progress;
        _accent = accent;
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
        var scale = DeviceDpi / 96f;
        var r = new RectangleF(0.5f, 0.5f, Width - 1.5f, Height - 1.5f);
        using (var path = Theme.Rounded(r, 10 * scale))
        using (var fill = new SolidBrush(Theme.Card))
        using (var pen = new Pen(Theme.Border))
        {
            g.FillPath(fill, path);
            g.DrawPath(pen, path);
        }

        var pad = 14 * scale;
        using var muted = new SolidBrush(Theme.Muted);
        using var text = new SolidBrush(Theme.Text);
        using var accent = new SolidBrush(_accent);
        var fmt = new StringFormat { Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap };

        g.FillEllipse(accent, pad, pad + 4 * scale, 7 * scale, 7 * scale);
        g.DrawString(_title.ToUpperInvariant(), Theme.Small, muted, new RectangleF(pad + 12 * scale, pad, Width - pad * 2, 18 * scale), fmt);
        g.DrawString(_value, Theme.CardValue, text, new RectangleF(pad, pad + 18 * scale, Width - pad * 2, 32 * scale), fmt);
        g.DrawString(_detail, Theme.Small, muted, new RectangleF(pad, pad + 50 * scale, Width - pad * 2, 18 * scale), fmt);

        if (_progress is { } p)
        {
            var barY = Height - pad + 2 * scale;
            var bar = new RectangleF(pad, barY, Width - pad * 2, 4 * scale);
            using var track = new SolidBrush(Theme.Border);
            using var trackPath = Theme.Rounded(bar, 2 * scale);
            g.FillPath(track, trackPath);
            var w = Math.Max(4 * scale, bar.Width * Math.Clamp(p, 0, 1));
            var filled = new RectangleF(bar.X, bar.Y, w, bar.Height);
            using var fillPath = Theme.Rounded(filled, 2 * scale);
            using var grad = new LinearGradientBrush(bar, Theme.Accent, p > 0.85f ? Theme.Danger : Theme.Violet, LinearGradientMode.Horizontal);
            g.FillPath(grad, fillPath);
        }
    }
}

/// <summary>A rounded status badge with a colored dot.</summary>
internal sealed class StatusPill : Control
{
    private Color _color = Theme.Success;

    public StatusPill()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint
                 | ControlStyles.ResizeRedraw, true);
        BackColor = Theme.Bg;
        Font = Theme.Bold;
        Margin = new Padding(0, 4, 8, 0);
    }

    public void Set(string text, Color color)
    {
        if (text == Text && color == _color) return;
        Text = text;
        _color = color;
        var scale = DeviceDpi / 96f;
        var size = TextRenderer.MeasureText(text, Font);
        Size = new Size(size.Width + (int)(34 * scale), (int)(28 * scale));
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        var scale = DeviceDpi / 96f;
        var r = new RectangleF(0.5f, 0.5f, Width - 1.5f, Height - 1.5f);
        using (var path = Theme.Rounded(r, r.Height / 2))
        using (var fill = new SolidBrush(Color.FromArgb(28, _color)))
        using (var pen = new Pen(Color.FromArgb(90, _color)))
        {
            g.FillPath(fill, path);
            g.DrawPath(pen, path);
        }
        using var dot = new SolidBrush(_color);
        var d = 8 * scale;
        g.FillEllipse(dot, 12 * scale, (Height - d) / 2, d, d);
        TextRenderer.DrawText(g, Text, Font, new Rectangle((int)(26 * scale), 0, Width - (int)(30 * scale), Height), Theme.Text,
            TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.EndEllipsis);
    }
}

/// <summary>A hidden window that receives the global hotkey.</summary>
internal sealed class HotkeyWindow : NativeWindow, IDisposable
{
    private const int Id = 0x5046;
    private readonly Action _onHotkey;
    public bool Registered { get; }

    public HotkeyWindow(uint modifiers, uint key, Action onHotkey)
    {
        _onHotkey = onHotkey;
        CreateHandle(new CreateParams { Parent = new IntPtr(-3) }); // message-only window
        Registered = Native.NativeMethods.RegisterHotKey(Handle, Id, modifiers, key);
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == (int)Native.NativeMethods.WM_HOTKEY && m.WParam == (IntPtr)Id) _onHotkey();
        base.WndProc(ref m);
    }

    public void Dispose()
    {
        if (Handle != IntPtr.Zero)
        {
            Native.NativeMethods.UnregisterHotKey(Handle, Id);
            DestroyHandle();
        }
    }
}
