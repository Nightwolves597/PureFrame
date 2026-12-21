using System.Text;
using PureFrame.Core;
using static PureFrame.Native.NativeMethods;

namespace PureFrame.Platform;

internal sealed class WindowEntry
{
    public IntPtr Handle { get; init; }
    public int Pid { get; init; }
    /// <summary>A normal app window you'd see on the taskbar: visible, not cloaked, not owned, not a tool window, has a title.</summary>
    public bool IsAppWindow { get; init; }
    public bool IsVisible { get; init; }
    public bool IsEnabled { get; init; }
    /// <summary>A standard dialog box, like a "Save changes?" prompt.</summary>
    public bool IsDialog { get; init; }
    public string Title { get; init; } = "";
}

internal static class WindowEnumerator
{
    public static Dictionary<int, List<WindowEntry>> Enumerate()
    {
        var map = new Dictionary<int, List<WindowEntry>>();
        var title = new StringBuilder(256);
        var cls = new StringBuilder(64);

        EnumWindows((hwnd, _) =>
        {
            GetWindowThreadProcessId(hwnd, out var pidU);
            var pid = (int)pidU;
            if (pid == 0) return true;

            var visible = IsWindowVisible(hwnd);
            if (!visible) return true; // hidden windows don't matter for any decision

            var cloaked = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, out var c, sizeof(int)) == 0 && c != 0;
            var owner = GetWindow(hwnd, GW_OWNER);
            var exStyle = GetWindowLongPtr(hwnd, GWL_EXSTYLE).ToInt64();
            var tool = (exStyle & WS_EX_TOOLWINDOW) != 0;

            title.Clear();
            var len = GetWindowTextLengthW(hwnd);
            if (len > 0)
            {
                title.EnsureCapacity(len + 1);
                GetWindowTextW(hwnd, title, title.Capacity);
            }
            cls.Clear();
            GetClassNameW(hwnd, cls, cls.Capacity);
            var className = cls.ToString();

            var entry = new WindowEntry
            {
                Handle = hwnd,
                Pid = pid,
                IsVisible = !cloaked,
                IsEnabled = IsWindowEnabled(hwnd),
                IsDialog = !cloaked && className == "#32770",
                IsAppWindow = !cloaked && owner == IntPtr.Zero && !tool && title.Length > 0
                              && className is not ("Progman" or "WorkerW" or "Shell_TrayWnd" or "Shell_SecondaryTrayWnd"),
                Title = title.ToString(),
            };

            if (!map.TryGetValue(pid, out var list)) map[pid] = list = new List<WindowEntry>();
            list.Add(entry);
            return true;
        }, IntPtr.Zero);

        return map;
    }

    public static List<WindowEntry> ForPids(IEnumerable<int> pids)
    {
        var set = new HashSet<int>(pids);
        var all = Enumerate();
        return all.Where(kv => set.Contains(kv.Key)).SelectMany(kv => kv.Value).ToList();
    }

    public static ForegroundInfo? GetForeground()
    {
        var hwnd = GetForegroundWindow();
        if (hwnd == IntPtr.Zero) return null;
        GetWindowThreadProcessId(hwnd, out var pid);
        if (pid == 0) return null;

        var cls = new StringBuilder(64);
        GetClassNameW(hwnd, cls, cls.Capacity);
        if (cls.ToString() is "Progman" or "WorkerW" or "Shell_TrayWnd") return new ForegroundInfo((int)pid, false);

        var full = false;
        if (GetWindowRect(hwnd, out var r))
        {
            var mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            var mi = new MONITORINFO { cbSize = System.Runtime.InteropServices.Marshal.SizeOf<MONITORINFO>() };
            if (mon != IntPtr.Zero && GetMonitorInfoW(mon, ref mi))
            {
                full = r.Left <= mi.rcMonitor.Left && r.Top <= mi.rcMonitor.Top
                       && r.Right >= mi.rcMonitor.Right && r.Bottom >= mi.rcMonitor.Bottom;
            }
        }
        return new ForegroundInfo((int)pid, full);
    }
}
