@{
    Source = @('build.ps1', 'files.psd1', 'FanReader.cs', 'FanReader.Tests.cs', 'packages.lock.json', 'read-only.patch')
    Archives = @('LibreHardwareMonitor-0.9.6.zip', 'PawnIO.Modules-0.2.2.zip')
    Notices = @('MPL-2.0.txt', 'PawnIO-COPYING.txt', 'HidSharp-LICENSE.txt', 'DotNet-LICENSE.txt', 'CsWin32-NOTICE.txt')
    Runtime = @(
        'VKLight-Fan.exe', 'LibreHardwareMonitorLib.dll', 'HidSharp.dll', 'System.Memory.dll',
        'System.Buffers.dll', 'System.Numerics.Vectors.dll', 'System.Runtime.CompilerServices.Unsafe.dll'
    )
}
