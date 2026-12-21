using System.Globalization;

namespace PureFrame.Core;

public static class Format
{
    public static string Bytes(long bytes)
    {
        if (bytes <= 0) return "0 MB";
        double mb = bytes / (1024.0 * 1024.0);
        if (mb < 1) return "<1 MB";
        if (mb < 1024) return mb.ToString(mb < 10 ? "0.0" : "0", CultureInfo.InvariantCulture) + " MB";
        return (mb / 1024.0).ToString("0.0#", CultureInfo.InvariantCulture) + " GB";
    }

    public static string Percent(double value) =>
        value < 0.05 ? "0%" : value.ToString(value < 10 ? "0.0" : "0", CultureInfo.InvariantCulture) + "%";

    public static string Duration(TimeSpan t) =>
        t.TotalHours >= 1 ? $"{(int)t.TotalHours}h {t.Minutes:00}m" : $"{t.Minutes}m {t.Seconds:00}s";
}
