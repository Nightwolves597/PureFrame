using System.Security.AccessControl;
using System.Security.Principal;

namespace PureFrame.Platform;

/// <summary>
/// "Only one PureFrame at a time", working across normal and admin copies. A copy running as admin creates
/// these objects with an access list that only admins can touch by default, so a normal copy couldn't open
/// them (and an admin copy's objects would look like "nothing is running"). Here they're created for the
/// current user explicitly, at a low integrity label, so either kind of copy can reach the other.
/// </summary>
internal static class SingleInstance
{
    public const string MutexName = @"Local\PureFrame.SingleInstance";
    public const string ShowEventName = @"Local\PureFrame.Show";

    private static SecurityIdentifier? Me => WindowsIdentity.GetCurrent().User;

    /// <summary>The "is PureFrame already running" lock. Throws UnauthorizedAccessException if another copy owns it and we can't open it.</summary>
    public static Mutex CreateMutex()
    {
        try
        {
            var sec = new MutexSecurity();
            if (Me is { } sid) sec.AddAccessRule(new MutexAccessRule(sid, MutexRights.FullControl, AccessControlType.Allow));
            return MutexAcl.Create(false, MutexName, out _, sec);
        }
        catch (UnauthorizedAccessException) { throw; }
        catch (Exception) { return new Mutex(false, MutexName); }
    }

    /// <summary>The signal a second copy sends to make the first one show its window.</summary>
    public static EventWaitHandle CreateShowEvent()
    {
        try
        {
            var sec = new EventWaitHandleSecurity();
            if (Me is { } sid) sec.AddAccessRule(new EventWaitHandleAccessRule(sid, EventWaitHandleRights.FullControl, AccessControlType.Allow));
            return EventWaitHandleAcl.Create(false, EventResetMode.AutoReset, ShowEventName, out _, sec);
        }
        catch (Exception) { return new EventWaitHandle(false, EventResetMode.AutoReset, ShowEventName); }
    }

    /// <summary>Asks the running copy to show its window. False if it couldn't be reached.</summary>
    public static bool SignalShow()
    {
        try
        {
            using var show = EventWaitHandle.OpenExisting(ShowEventName);
            return show.Set();
        }
        catch { return false; }
    }
}
