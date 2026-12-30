// .NET Framework reader for the temperature service or an explicit one-shot session.
using System;
using System.Diagnostics;
using System.IO;
using System.IO.MemoryMappedFiles;
using System.Linq;
using System.Security.Principal;
using System.Threading;
using LibreHardwareMonitor.Hardware;
using LibreHardwareMonitor.Hardware.Motherboard;
using LibreHardwareMonitor.PawnIo;

internal static class FanReader
{
    internal const string Board = "MAG B660M MORTAR MAX WIFI DDR4 (MS-7D97)";
    internal const string Chip = "Nuvoton NCT6687D";
    internal const string SensorPath = "/lpc/nct6687d/0/fan/0";
    private const int Unsupported = 2, Driver = 3, Conflict = 4, Busy = 5, Missing = 6;
    private static readonly string[] OtherReaders = {
        "Myth.Cool", "MythCool", "HWiNFO64", "HWiNFO32", "HWiNFO",
        "FanControl", "LibreHardwareMonitor", "OpenHardwareMonitor", "AIDA64", "HWMonitor"
    };

    // Byte offsets in the 48-byte session mapping created by src/fan.rs.
    internal static void Publish(MemoryMappedViewAccessor view, int status, int? rpm)
    {
        int seq = unchecked(view.ReadInt32(4) + 2) & ~1;
        view.Write(4, seq | 1);
        Thread.MemoryBarrier();
        view.Write(16, status == 0 && rpm.HasValue ? rpm.Value : -1);
        view.Write(12, status);
        view.Write(8, Environment.TickCount);
        Thread.MemoryBarrier();
        view.Write(4, seq);
    }

    internal static bool Requested(int request, int now)
    {
        return request != 0 && unchecked((uint)(now - request)) < 6500;
    }

    private static bool OtherReader()
    {
        var processes = Process.GetProcesses();
        try
        {
            return processes.Any(p => OtherReaders.Contains(p.ProcessName, StringComparer.OrdinalIgnoreCase));
        }
        finally
        {
            foreach (var process in processes) process.Dispose();
        }
    }

    internal static int? Validate(SensorType kind, string name, string path, float? rpm)
    {
        if (kind != SensorType.Fan || name != "CPU Fan" || path != SensorPath ||
            !rpm.HasValue || !(rpm.Value >= 0 && rpm.Value <= 20000)) return null;
        return (int)Math.Round(rpm.Value);
    }

    private static int? Sample(IHardware chip)
    {
        chip.Update();
        var cpu = chip.Sensors.Where(s => s.SensorType == SensorType.Fan && s.Name == "CPU Fan").ToArray();
        if (cpu.Length != 1) return null;
        var fan = cpu[0];
        return Validate(fan.SensorType, fan.Name, fan.Identifier.ToString(), fan.Value);
    }

    private static int Run(Process parent, MemoryMappedViewAccessor view)
    {
        // The stock DLL initializes voltage monitoring. Only the patched build has this property.
        if (!PawnIo.VKLightReadOnly7D97 || PawnIo.Version == null ||
            PawnIo.Version < new Version(2, 2, 0)) return Driver;
        var board = new SMBios().Board;
        if (board == null || board.ProductName != Board) return Unsupported;

        Computer computer = null;
        IHardware chip = null;
        try
        {
            while (!parent.HasExited && view.ReadInt32(20) == 0)
            {
                var elapsed = Stopwatch.StartNew();
                int request = view.ReadInt32(0);
                bool active = Requested(request, Environment.TickCount);
                if (!active || OtherReader())
                {
                    if (computer != null) computer.Close();
                    computer = null;
                    chip = null;
                    Publish(view, active ? Conflict : 0, null);
                }
                else
                {
                    if (computer == null)
                    {
                        computer = new Computer { IsMotherboardEnabled = true };
                        computer.Open();
                        var mb = computer.Hardware.OfType<Motherboard>().SingleOrDefault();
                        if (mb == null || mb.Manufacturer != Manufacturer.MSI ||
                            mb.SMBios.Board.ProductName != Board) return Unsupported;
                        var chips = mb.SubHardware.Where(h => h.HardwareType == HardwareType.SuperIO &&
                            h.Name == Chip && h.Identifier.ToString() == "/lpc/nct6687d/0").ToArray();
                        if (chips.Length != 1) return Unsupported;
                        chip = chips[0];
                    }
                    try
                    {
                        int? rpm = Sample(chip);
                        Publish(view, rpm.HasValue ? 0 : Missing, rpm);
                    }
                    catch (TimeoutException) { Publish(view, Busy, null); }
                    catch (InvalidOperationException ex)
                    {
                        if (ex.Message != "Unstable tachometer") throw;
                        Publish(view, Busy, null);
                    }
                }
                int delay = (int)Math.Max(100L, 1000L - elapsed.ElapsedMilliseconds);
                if (parent.WaitForExit(delay)) break;
            }
            return 0;
        }
        finally
        {
            if (computer != null) computer.Close();
        }
    }

    internal static bool ServiceParent(bool system, int session, string parent, string dir)
    {
        return system && session == 0 && (
            String.Equals(parent, Path.Combine(dir, "PaneLite-Sensors.exe"), StringComparison.OrdinalIgnoreCase) ||
            String.Equals(parent, Path.Combine(dir, "VKLight-Sensors.exe"), StringComparison.OrdinalIgnoreCase));
    }

    private static bool CheckParent(Process parent, bool service)
    {
        if (parent.HasExited) return false;
        if (!service)
            return parent.ProcessName.Equals("PaneLite", StringComparison.OrdinalIgnoreCase) ||
                parent.ProcessName.Equals("VKLight", StringComparison.OrdinalIgnoreCase);
        using (var identity = WindowsIdentity.GetCurrent())
        {
            return ServiceParent(identity.IsSystem, parent.SessionId,
                parent.MainModule.FileName, AppDomain.CurrentDomain.BaseDirectory);
        }
    }

    private static int Main(string[] args)
    {
        int pid;
        bool service = args.Length == 2 && args[0] == "--service";
        if ((!service && args.Length != 1) || !int.TryParse(args[service ? 1 : 0], out pid) || pid <= 0)
            return 1;
        string channel = service ? @"Global\VKLight.Fan.Readings.1" : @"Local\VKLight-Fan1-" + pid;
        try
        {
            using (var parent = Process.GetProcessById(pid))
            {
                if (!CheckParent(parent, service)) return 1;
                return Connect(parent, channel);
            }
        }
        catch (ArgumentException) { return 1; }
        catch (FileNotFoundException) { return 1; }
        catch (UnauthorizedAccessException) { return 1; }
        catch (Exception ex) { return ex.HResult < 0 ? ex.HResult : 7; }
    }

    private static int Connect(Process parent, string channel)
    {
        using (var map = MemoryMappedFile.OpenExisting(channel, MemoryMappedFileRights.ReadWrite))
        using (var view = map.CreateViewAccessor(0, 48, MemoryMappedFileAccess.ReadWrite))
        {
            try { return Run(parent, view); }
            catch (TimeoutException) { return Busy; }
            catch (FileNotFoundException) { return 7; }
            catch (FileLoadException) { return 7; }
            catch (IOException) { return Driver; }
            catch (UnauthorizedAccessException) { return Driver; }
        }
    }
}
