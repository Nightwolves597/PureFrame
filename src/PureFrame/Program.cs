using System.Reflection;
using PureFrame.Platform;
using PureFrame.UI;

namespace PureFrame;

internal static class Program
{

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

        var waiting = args.Contains("--wait");
        Mutex? mutex = null;
        var owned = false;
        try
        {
            mutex = SingleInstance.CreateMutex();
            // After "Restart as admin" the old copy needs a moment to close; wait for it.
            owned = TryTake(mutex, waiting ? TimeSpan.FromSeconds(60) : TimeSpan.Zero);
        }
        catch (UnauthorizedAccessException)
        {
            // Another copy owns it and this one can't open it (an older version running as admin).
        }

        if (!owned)
        {
            // Already running: bring that copy's window up instead, and say so if that doesn't work.
            var reached = SingleInstance.SignalShow();
            Logger.Write(waiting
                ? "The previous copy didn't close in time, so the restart was cancelled."
                : $"PureFrame is already running ({(reached ? "asked it to show its window" : "couldn't reach it")}).");
            if (waiting || !reached)
                MessageBox.Show(
                    waiting
                        ? "The old PureFrame didn't close in time. Close it from the tray icon (right-click, Exit), then open PureFrame again."
                        : "PureFrame is already running, probably as admin. Look for its icon in the tray (click the ^ arrow next to the clock), right-click it and choose Exit, then open PureFrame again.",
                    "PureFrame", MessageBoxButtons.OK, MessageBoxIcon.Information);
            mutex?.Dispose();
            return 0;
        }

        try
        {
            Logger.Write($"PureFrame {Version} started{(ProcessControl.IsElevated ? " as admin" : "")}.");
            Application.Run(new TrayApp(startHidden: args.Contains("--tray"), forceShow: args.Contains("--show")));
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
