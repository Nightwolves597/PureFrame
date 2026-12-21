using System.Reflection;
using PureFrame.Platform;
using PureFrame.UI;

namespace PureFrame;

internal static class Program
{
    public const string ShowEventName = @"Local\PureFrame.Show";
    private const string MutexName = @"Local\PureFrame.SingleInstance";

    public static string Version =>
        Assembly.GetExecutingAssembly().GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion.Split('+')[0]
        ?? "1.0.0";

    [STAThread]
    private static int Main(string[] args)
    {
        ApplicationConfiguration.Initialize();
        Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
        Application.ThreadException += (_, e) => Logger.Write($"UI error: {e.Exception}");
        AppDomain.CurrentDomain.UnhandledException += (_, e) => Logger.Write($"Fatal error: {e.ExceptionObject}");

        Mutex? mutex = null;
        var owned = false;
        try
        {
            mutex = new Mutex(initiallyOwned: false, MutexName);
            owned = TryTake(mutex, args.Contains("--wait") ? TimeSpan.FromSeconds(20) : TimeSpan.Zero);
        }
        catch (UnauthorizedAccessException)
        {
            // A copy running as admin owns it and a normal copy can't open it: that copy is already running.
        }

        if (!owned)
        {
            // Already running: bring that copy's window up instead.
            try
            {
                using var show = EventWaitHandle.OpenExisting(ShowEventName);
                show.Set();
            }
            catch { /* the other copy is just starting, exiting, or runs as admin */ }
            mutex?.Dispose();
            return 0;
        }

        try
        {
            Logger.Write($"PureFrame {Version} started{(ProcessControl.IsElevated ? " as admin" : "")}.");
            Application.Run(new TrayApp(startHidden: args.Contains("--tray")));
            return 0;
        }
        finally
        {
            try { mutex!.ReleaseMutex(); } catch (ApplicationException) { }
            mutex!.Dispose();
        }
    }

    private static bool TryTake(Mutex mutex, TimeSpan wait)
    {
        try { return mutex.WaitOne(wait); }
        catch (AbandonedMutexException) { return true; } // previous copy crashed; we own it now
    }
}
