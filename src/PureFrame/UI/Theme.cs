using System.Drawing.Drawing2D;
using System.Reflection;
using static PureFrame.Native.NativeMethods;

namespace PureFrame.UI;

internal static class Theme
{
    public static readonly Color Bg = ColorTranslator.FromHtml("#0B0F1A");
    public static readonly Color Panel = ColorTranslator.FromHtml("#10162A");
    public static readonly Color Card = ColorTranslator.FromHtml("#151C33");
    public static readonly Color CardHover = ColorTranslator.FromHtml("#1B2440");
    public static readonly Color Border = ColorTranslator.FromHtml("#242E4D");
    public static readonly Color Text = ColorTranslator.FromHtml("#E6EAF2");
    public static readonly Color Muted = ColorTranslator.FromHtml("#8A93A8");
    public static readonly Color Disabled = ColorTranslator.FromHtml("#5B647C");
    public static readonly Color Accent = ColorTranslator.FromHtml("#22D3EE");
    public static readonly Color Violet = ColorTranslator.FromHtml("#8B5CF6");
    public static readonly Color Danger = ColorTranslator.FromHtml("#F87171");
    public static readonly Color Success = ColorTranslator.FromHtml("#34D399");
    public static readonly Color Warn = ColorTranslator.FromHtml("#FBBF24");
    public static readonly Color Selection = ColorTranslator.FromHtml("#1E2A4F");

    public static readonly Font Body = new("Segoe UI", 9.5f);
    public static readonly Font Bold = new("Segoe UI Semibold", 9.5f);
    public static readonly Font Small = new("Segoe UI", 8.5f);
    public static readonly Font Title = new("Segoe UI Semibold", 17f);
    public static readonly Font Section = new("Segoe UI Semibold", 10.5f);
    public static readonly Font CardValue = new("Segoe UI Semibold", 15f);

    private static Icon? _icon;
    private static Image? _logo;

    public static Icon AppIcon => _icon ??= LoadIcon(32);

    public static Icon TrayIcon(Size size) => LoadIcon(Math.Max(size.Width, 16));

    private static Icon LoadIcon(int size)
    {
        using var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("PureFrame.app.ico");
        return s is null ? SystemIcons.Application : new Icon(s, new Size(size, size));
    }

    public static Image Logo => _logo ??= LoadLogo();

    private static Image LoadLogo()
    {
        using var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("PureFrame.logo.png");
        if (s is null) return new Bitmap(1, 1);
        using var img = Image.FromStream(s);
        return new Bitmap(img);
    }

    /// <summary>Shrinks a window size so it fits the screen (small laptops at 125-150% scaling).</summary>
    public static Size FitToScreen(Size wanted)
    {
        var area = Screen.FromPoint(Cursor.Position).WorkingArea;
        return new Size(Math.Min(wanted.Width, area.Width - 40), Math.Min(wanted.Height, area.Height - 40));
    }

    public static void UseDarkTitleBar(Form form)
    {
        try
        {
            var on = 1;
            DwmSetWindowAttribute(form.Handle, DWMWA_USE_IMMERSIVE_DARK_MODE, ref on, sizeof(int));
        }
        catch { /* older Windows */ }
    }

    public static GraphicsPath Rounded(RectangleF r, float radius)
    {
        var d = radius * 2;
        var path = new GraphicsPath();
        path.AddArc(r.X, r.Y, d, d, 180, 90);
        path.AddArc(r.Right - d, r.Y, d, d, 270, 90);
        path.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
        path.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
        path.CloseFigure();
        return path;
    }

    public static Button MakeButton(string text, bool primary = false)
    {
        var b = new Button
        {
            Text = text,
            AutoSize = true,
            AutoSizeMode = AutoSizeMode.GrowAndShrink,
            Padding = new Padding(14, 5, 14, 5),
            Margin = new Padding(6, 0, 0, 0),
            FlatStyle = FlatStyle.Flat,
            Font = primary ? Bold : Body,
            BackColor = primary ? Accent : Card,
            ForeColor = primary ? Bg : Text,
            Cursor = Cursors.Hand,
            UseVisualStyleBackColor = false,
        };
        b.FlatAppearance.BorderSize = primary ? 0 : 1;
        b.FlatAppearance.BorderColor = Border;
        b.FlatAppearance.MouseOverBackColor = primary ? ColorTranslator.FromHtml("#67E8F9") : CardHover;
        b.FlatAppearance.MouseDownBackColor = primary ? ColorTranslator.FromHtml("#0EA5E9") : Selection;
        // Windows draws disabled text almost black, unreadable on a dark button.
        b.Paint += (_, e) =>
        {
            if (b.Enabled) return;
            using var fill = new SolidBrush(Panel);
            using var pen = new Pen(Border);
            e.Graphics.FillRectangle(fill, b.ClientRectangle);
            e.Graphics.DrawRectangle(pen, 0, 0, b.Width - 1, b.Height - 1);
            TextRenderer.DrawText(e.Graphics, b.Text, b.Font, b.ClientRectangle, Disabled,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
        };
        return b;
    }

    [System.Runtime.InteropServices.DllImport("uxtheme.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    private static extern int SetWindowTheme(IntPtr hwnd, string app, string? idList);

    /// <summary>Dark scroll bars for a control and the scroll bars inside it.</summary>
    public static void DarkScrollBars(Control c)
    {
        void Apply(Control x)
        {
            try { SetWindowTheme(x.Handle, "DarkMode_Explorer", null); } catch { /* older Windows */ }
        }
        c.HandleCreated += (_, _) => Apply(c);
        foreach (var bar in c.Controls.OfType<ScrollBar>()) bar.HandleCreated += (_, _) => Apply(bar);
    }

    public static ToolStripRenderer MenuRenderer { get; } = new ToolStripProfessionalRenderer(new DarkColors()) { RoundedEdges = false };

    public static void StyleMenu(ToolStrip menu)
    {
        menu.Renderer = MenuRenderer;
        menu.BackColor = Card;
        menu.ForeColor = Text;
        menu.Font = Body;
        foreach (ToolStripItem item in menu.Items) item.ForeColor = Text;
    }

    private sealed class DarkColors : ProfessionalColorTable
    {
        public override Color ToolStripDropDownBackground => Card;
        public override Color MenuBorder => Border;
        public override Color MenuItemBorder => Selection;
        public override Color MenuItemSelected => Selection;
        public override Color MenuItemSelectedGradientBegin => Selection;
        public override Color MenuItemSelectedGradientEnd => Selection;
        public override Color MenuItemPressedGradientBegin => Selection;
        public override Color MenuItemPressedGradientEnd => Selection;
        public override Color ImageMarginGradientBegin => Card;
        public override Color ImageMarginGradientMiddle => Card;
        public override Color ImageMarginGradientEnd => Card;
        public override Color SeparatorDark => Border;
        public override Color SeparatorLight => Border;
        public override Color CheckBackground => Selection;
        public override Color CheckSelectedBackground => Selection;
        public override Color CheckPressedBackground => Selection;
    }
}
