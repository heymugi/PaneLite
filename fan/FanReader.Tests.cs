using System;
using System.IO.MemoryMappedFiles;
using System.Linq;
using LibreHardwareMonitor.Hardware;
using LibreHardwareMonitor.PawnIo;

// No Computer.Open(), privileged operations or physical sensor access.
internal static class FanReaderTests
{
    private static void Check(bool ok)
    {
        if (!ok) throw new InvalidOperationException("Fan reader self-test failed");
    }

    public static void Main()
    {
        Check(PawnIo.VKLightReadOnly7D97);
        const string dir = @"C:\Program Files\VKLight CPU 1.4";
        const string parent = dir + @"\PaneLite-Sensors.exe";
        Check(FanReader.ServiceParent(true, 0, parent, dir));
        Check(FanReader.ServiceParent(true, 0, dir + @"\VKLight-Sensors.exe", dir));
        Check(!FanReader.ServiceParent(false, 0, parent, dir));
        Check(!FanReader.ServiceParent(true, 1, parent, dir));
        Check(!FanReader.ServiceParent(true, 0, @"C:\Other\PaneLite-Sensors.exe", dir));
        var modules = typeof(Computer).Assembly.GetManifestResourceNames()
            .Where(x => x.EndsWith(".bin", StringComparison.OrdinalIgnoreCase)).ToArray();
        Check(modules.Length == 1 && modules[0] == "LibreHardwareMonitor.Resources.PawnIo.LpcIO.bin");
        const string path = FanReader.SensorPath;
        Check(FanReader.Validate(SensorType.Fan, "CPU Fan", path, 907) == 907);
        Check(FanReader.Validate(SensorType.Fan, "CPU Fan", path, 0) == 0);
        foreach (var name in new[] { "Pump Fan", "System Fan #3", "CPU Pump Fan", "GPU Fan", "Fan #1" })
            Check(FanReader.Validate(SensorType.Fan, name, path, 907) == null);
        Check(FanReader.Validate(SensorType.Fan, "CPU Fan", "/lpc/nct6687d/0/fan/1", 907) == null);
        Check(FanReader.Validate(SensorType.Control, "CPU Fan", path, 70) == null);
        foreach (var bad in new float?[] { null, -1, 20001, float.NaN, float.PositiveInfinity })
            Check(FanReader.Validate(SensorType.Fan, "CPU Fan", path, bad) == null);
        Check(!FanReader.Requested(0, 100) && FanReader.Requested(-25, 100) && !FanReader.Requested(1, 6501));
        using (var map = MemoryMappedFile.CreateNew(null, 48))
        using (var view = map.CreateViewAccessor())
        {
            view.Write(0, 1234);
            FanReader.Publish(view, 0, 915);
            Check(view.ReadInt32(0) == 1234 && view.ReadInt32(4) == 2 && view.ReadInt32(16) == 915);
            FanReader.Publish(view, 5, null);
            Check(view.ReadInt32(4) == 4 && view.ReadInt32(12) == 5 && view.ReadInt32(16) == -1);
        }
        Console.WriteLine("Fan reader offline checks passed");
    }
}
