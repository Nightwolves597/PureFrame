using System.Runtime.InteropServices;

namespace PureFrame.Platform;

/// <summary>A graphics card as Windows' graphics layer sees it. LuidKey is how the GPU performance counters name it.</summary>
internal sealed record DxgiAdapter(string Name, long DedicatedBytes, string LuidKey);

/// <summary>
/// Asks DXGI which graphics cards there are. Needed on PCs with two (most gaming laptops): the performance
/// counters list both, and only the card games run on should count as "your VRAM".
/// </summary>
internal static class Dxgi
{
    private static readonly Guid FactoryId = new("770aae78-f26f-4dba-a829-253c83d1b387"); // IDXGIFactory1
    private const uint RemoteOrSoftware = 0x3;

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct AdapterDesc
    {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description;
        public uint VendorId, DeviceId, SubSysId, Revision;
        public nuint DedicatedVideoMemory, DedicatedSystemMemory, SharedSystemMemory;
        public uint LuidLow;
        public int LuidHigh;
        public uint Flags;
    }

    [DllImport("dxgi.dll")]
    private static extern int CreateDXGIFactory1(in Guid riid, out IntPtr factory);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int EnumAdapters1(IntPtr self, uint index, out IntPtr adapter);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate int GetDesc1(IntPtr self, out AdapterDesc desc);

    private static T Method<T>(IntPtr obj, int slot) where T : Delegate =>
        Marshal.GetDelegateForFunctionPointer<T>(Marshal.ReadIntPtr(Marshal.ReadIntPtr(obj), slot * IntPtr.Size));

    /// <summary>Real graphics cards, most dedicated memory first. Empty if DXGI isn't available.</summary>
    public static IReadOnlyList<DxgiAdapter> Adapters()
    {
        var list = new List<DxgiAdapter>();
        var factory = IntPtr.Zero;
        try
        {
            if (CreateDXGIFactory1(FactoryId, out factory) < 0) return list;
            var enumerate = Method<EnumAdapters1>(factory, 12);
            for (uint i = 0; i < 16 && enumerate(factory, i, out var adapter) >= 0; i++)
            {
                try
                {
                    if (Method<GetDesc1>(adapter, 10)(adapter, out var d) < 0 || (d.Flags & RemoteOrSoftware) != 0) continue;
                    list.Add(new DxgiAdapter(d.Description.Trim(), (long)d.DedicatedVideoMemory, $"luid_0x{d.LuidHigh:X8}_0x{d.LuidLow:X8}"));
                }
                finally { Marshal.Release(adapter); }
            }
        }
        catch (Exception ex) { Logger.Write($"Couldn't list graphics cards: {ex.Message}"); }
        finally { if (factory != IntPtr.Zero) Marshal.Release(factory); }
        return list.OrderByDescending(a => a.DedicatedBytes).ToList();
    }
}
