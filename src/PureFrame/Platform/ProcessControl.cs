using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;
using PureFrame.Core;
using static PureFrame.Native.NativeMethods;

namespace PureFrame.Platform;

/// <summary>
/// The things PureFrame does to processes. Every call checks the process start time, so an action
/// never lands on a different process that happened to get a recycled process ID.
/// </summary>
internal static class ProcessControl
{
    public static bool IsElevated { get; } = CheckElevated();

    private static bool CheckElevated()
    {
        try
        {
            using var id = WindowsIdentity.GetCurrent();
            return new WindowsPrincipal(id).IsInRole(WindowsBuiltInRole.Administrator);
        }
        catch { return false; }
    }

    /// <summary>Opens a process, but only if it's still the same process (same start time) and still running.</summary>
    private static IntPtr OpenVerified(int pid, long startTime, uint access)
    {
        var h = OpenProcess(access | PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (h == IntPtr.Zero) return IntPtr.Zero;
        if (startTime != 0 && (!GetProcessTimes(h, out var created, out _, out _, out _) || created != startTime))
        {
            CloseHandle(h);
            return IntPtr.Zero;
        }
        if (GetExitCodeProcess(h, out var code) && code != STILL_ACTIVE)
        {
            CloseHandle(h);
            return IntPtr.Zero;
        }
        return h;
    }

    public static bool IsAlive(int pid, long startTime)
    {
        var h = OpenVerified(pid, startTime, 0);
        if (h == IntPtr.Zero) return false;
        CloseHandle(h);
        return true;
    }

    /// <summary>True if PureFrame is allowed to pause and end this process (false for apps running as admin, when PureFrame isn't).</summary>
    public static bool CanControl(int pid, long startTime)
    {
        var h = OpenVerified(pid, startTime, PROCESS_SUSPEND_RESUME | PROCESS_TERMINATE);
        if (h == IntPtr.Zero) return false;
        CloseHandle(h);
        return true;
    }

    public static bool Suspend(int pid, long startTime)
    {
        var h = OpenVerified(pid, startTime, PROCESS_SUSPEND_RESUME);
        if (h == IntPtr.Zero) return false;
        try { return NtSuspendProcess(h) >= 0; }
        finally { CloseHandle(h); }
    }

    public static bool Resume(int pid, long startTime)
    {
        var h = OpenVerified(pid, startTime, PROCESS_SUSPEND_RESUME);
        if (h == IntPtr.Zero) return false;
        try { return NtResumeProcess(h) >= 0; }
        finally { CloseHandle(h); }
    }

    public static bool Terminate(int pid, long startTime)
    {
        var h = OpenVerified(pid, startTime, PROCESS_TERMINATE);
        if (h == IntPtr.Zero) return !IsAlive(pid, startTime);
        try { return TerminateProcess(h, 1); }
        finally { CloseHandle(h); }
    }

    /// <summary>
    /// Moves a (paused) process's memory out of RAM. Windows keeps it in the page file / standby list
    /// and brings it back automatically when the app runs again.
    /// </summary>
    public static bool TrimWorkingSet(int pid, long startTime)
    {
        var h = OpenVerified(pid, startTime, PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA);
        if (h == IntPtr.Zero) return false;
        try { return K32EmptyWorkingSet(h); }
        finally { CloseHandle(h); }
    }

    public static uint GetPriority(int pid, long startTime)
    {
        var h = OpenVerified(pid, startTime, 0);
        if (h == IntPtr.Zero) return 0;
        try { return GetPriorityClass(h); }
        finally { CloseHandle(h); }
    }

    public static bool SetPriority(int pid, long startTime, uint priorityClass)
    {
        var h = OpenVerified(pid, startTime, PROCESS_SET_INFORMATION);
        if (h == IntPtr.Zero) return false;
        try { return SetPriorityClass(h, priorityClass); }
        finally { CloseHandle(h); }
    }

    /// <summary>
    /// Windows' efficiency mode (the leaf icon in Task Manager): the process runs on slow, power-saving
    /// cores at low clock speed, so it can't steal CPU time from the game. Off restores Windows' default.
    /// </summary>
    public static bool SetEfficiencyMode(int pid, long startTime, bool on)
    {
        var h = OpenVerified(pid, startTime, PROCESS_SET_INFORMATION);
        if (h == IntPtr.Zero) return false;
        try { return ApplyEfficiency(h, on); }
        finally { CloseHandle(h); }
    }

    /// <summary>PureFrame itself: low priority and efficiency mode, so its own checks never cost the game a frame.</summary>
    public static void MakeSelfLightweight()
    {
        try { Process.GetCurrentProcess().PriorityClass = ProcessPriorityClass.BelowNormal; } catch { }
        try { ApplyEfficiency(GetCurrentProcess(), true); } catch { }
    }

    private static bool ApplyEfficiency(IntPtr h, bool on)
    {
        var state = new PROCESS_POWER_THROTTLING_STATE
        {
            Version = PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask = on ? PROCESS_POWER_THROTTLING_EXECUTION_SPEED : 0,
            StateMask = on ? PROCESS_POWER_THROTTLING_EXECUTION_SPEED : 0,
        };
        return SetProcessInformation(h, ProcessPowerThrottling, ref state, (uint)Marshal.SizeOf<PROCESS_POWER_THROTTLING_STATE>());
    }

    public static uint ToPriorityClass(GamePriority p) => p switch
    {
        GamePriority.High => HIGH_PRIORITY_CLASS,
        GamePriority.AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
        _ => NORMAL_PRIORITY_CLASS,
    };

    /// <summary>The full command line of a process (Windows 8.1+), used to reopen it exactly as it was.</summary>
    public static string? GetCommandLine(int pid)
    {
        var h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (h == IntPtr.Zero) return null;
        try
        {
            NtQueryInformationProcess(h, ProcessCommandLineInformation, IntPtr.Zero, 0, out var needed);
            if (needed <= 0 || needed > 1 << 20) return null;
            var buf = Marshal.AllocHGlobal(needed);
            try
            {
                if (NtQueryInformationProcess(h, ProcessCommandLineInformation, buf, needed, out _) < 0) return null;
                // UNICODE_STRING { USHORT Length; USHORT MaximumLength; PWSTR Buffer; }
                var length = (ushort)Marshal.ReadInt16(buf);
                var strPtr = Marshal.ReadIntPtr(buf, IntPtr.Size);
                if (length == 0 || strPtr == IntPtr.Zero) return null;
                return Marshal.PtrToStringUni(strPtr, length / 2);
            }
            finally { Marshal.FreeHGlobal(buf); }
        }
        catch { return null; }
        finally { CloseHandle(h); }
    }

    /// <summary>The Store app ID of a packaged (Microsoft Store) app, or null for normal apps.</summary>
    public static string? GetAppUserModelId(int pid)
    {
        var h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (h == IntPtr.Zero) return null;
        try
        {
            uint len = 256;
            var sb = new StringBuilder((int)len);
            return GetApplicationUserModelId(h, ref len, sb) == 0 ? sb.ToString() : null;
        }
        catch { return null; }
        finally { CloseHandle(h); }
    }

    /// <summary>Asks every window to close, the same as clicking its X button.</summary>
    public static int PostClose(IEnumerable<WindowEntry> windows)
    {
        var n = 0;
        foreach (var w in windows)
            if (PostMessageW(w.Handle, WM_CLOSE, IntPtr.Zero, IntPtr.Zero)) n++;
        return n;
    }

    // PureFrame runs at low priority, and Windows passes that on to anything it starts unless told otherwise.
    private const uint StartFlags = CREATE_UNICODE_ENVIRONMENT | NORMAL_PRIORITY_CLASS;

    /// <summary>
    /// Starts an app again. Store apps go through the shell by app ID. When PureFrame runs as admin,
    /// apps are started with the normal user's rights (borrowed from Explorer), not as admin.
    /// </summary>
    public static bool Relaunch(ClosedApp app)
    {
        try
        {
            if (!string.IsNullOrWhiteSpace(app.AppUserModelId))
            {
                Process.Start(new ProcessStartInfo("explorer.exe", $"shell:AppsFolder\\{app.AppUserModelId}") { UseShellExecute = false });
                return true;
            }

            var cmd = RelaunchRules.BuildCommandLine(app);
            var exe = app.Path ?? RelaunchRules.ExecutableFromCommandLine(cmd);
            if (string.IsNullOrWhiteSpace(exe) || !File.Exists(exe)) return false;
            var cwd = System.IO.Path.GetDirectoryName(exe);

            var si = new STARTUPINFOW { cb = Marshal.SizeOf<STARTUPINFOW>() };
            if (!app.HadWindow)
            {
                si.dwFlags = STARTF_USESHOWWINDOW;
                si.wShowWindow = SW_SHOWMINNOACTIVE;
            }

            // The exe path is passed separately so a command line with unquoted spaces can't start the wrong program.
            if (IsElevated && TryStartAsShellUser(exe, cmd, cwd, ref si)) return true;

            var sb = new StringBuilder(cmd, Math.Max(cmd.Length + 1, 1024));
            if (!CreateProcessW(exe, sb, IntPtr.Zero, IntPtr.Zero, false, StartFlags, IntPtr.Zero, cwd, ref si, out var pi))
                return false;
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            return true;
        }
        catch (Exception ex)
        {
            Logger.Write($"Couldn't reopen {app.Name}: {ex.Message}");
            return false;
        }
    }

    private static bool TryStartAsShellUser(string exe, string cmd, string? cwd, ref STARTUPINFOW si)
    {
        var shell = GetShellWindow();
        if (shell == IntPtr.Zero) return false;
        GetWindowThreadProcessId(shell, out var shellPid);
        var hProc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, (int)shellPid);
        if (hProc == IntPtr.Zero) return false;
        IntPtr token = IntPtr.Zero, primary = IntPtr.Zero;
        try
        {
            if (!OpenProcessToken(hProc, TOKEN_DUPLICATE, out token)) return false;
            const uint access = TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID;
            if (!DuplicateTokenEx(token, access, IntPtr.Zero, SecurityImpersonation, TokenPrimary, out primary)) return false;
            var sb = new StringBuilder(cmd, Math.Max(cmd.Length + 1, 1024));
            if (!CreateProcessWithTokenW(primary, 0, exe, sb, StartFlags, IntPtr.Zero, cwd, ref si, out var pi))
                return false;
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            return true;
        }
        finally
        {
            if (primary != IntPtr.Zero) CloseHandle(primary);
            if (token != IntPtr.Zero) CloseHandle(token);
            CloseHandle(hProc);
        }
    }
}
