# Installs the freshly built Windows installer for the current user, starts the app, and removes it again.
# Meant for a throwaway machine such as a CI runner. After scripts/windows-sound.ps1 it also checks that the
# installed app becomes the default microphone, and that the old one is back after a crash and an uninstall.
# It cannot judge sound: see docs/manual-test-checklist.md.
$ErrorActionPreference = 'Stop'
$shots = New-Item -ItemType Directory -Force smoke
$setup = Get-ChildItem target/release/bundle/nsis/*.exe | Select-Object -First 1
if (-not $setup) { throw 'No installer was built.' }
"Installer: $($setup.Name), $([math]::Round($setup.Length / 1MB, 1)) MB, signature: $((Get-AuthenticodeSignature $setup).Status)"

(Start-Process $setup -ArgumentList '/S' -Wait -PassThru).ExitCode | ForEach-Object { if ($_ -ne 0) { throw "Setup ended with $_" } }
$key = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' | Where-Object DisplayName -eq 'Voxform'
if (-not $key) { throw 'Not listed under installed apps.' }
$dir = $key.InstallLocation.Trim('"')
$exe = Join-Path $dir 'voxform-desktop.exe'
"Installed $($key.DisplayVersion) to $dir"
if (-not (Test-Path (Join-Path $dir 'THIRD_PARTY_NOTICES.md'))) { throw 'Licence notices are missing.' }

# Something a person made must survive an uninstall.
$data = Join-Path $env:APPDATA 'io.github.v-vendetta21.voxform'
$app = Start-Process $exe -PassThru
Start-Sleep 12
$app.Refresh()
if ($app.HasExited) { throw "The app ended by itself with $($app.ExitCode)." }
"Running: window '$($app.MainWindowTitle)', $([math]::Round($app.WorkingSet64 / 1MB)) MB, $([math]::Round($app.TotalProcessorTime.TotalSeconds, 1)) s CPU"
if ($app.MainWindowTitle -ne 'Voxform') { throw 'The main window did not open.' }

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public struct Edges { public int L, T, R, B; }
public static class Win { [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Edges e); }'
$e = New-Object Edges
if (-not [Win]::GetWindowRect($app.MainWindowHandle, [ref]$e)) { throw 'The size of the window is unknown.' }
$area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
"Window: $($e.R - $e.L) x $($e.B - $e.T) at $($e.L), $($e.T); usable screen: $($area.Width) x $($area.Height)"
# Windows counts an invisible frame of 8 pixels on the left, the right and below.
if ($e.L + 8 -lt $area.Left -or $e.T -lt $area.Top -or $e.R - 8 -gt $area.Right -or $e.B - 8 -gt $area.Bottom) { throw 'Part of the window is off the usable screen.' }
$b = [System.Windows.Forms.SystemInformation]::VirtualScreen
$img = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($img).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$img.Save("$shots/started.png")

# A second start must hand over to the first one.
$second = Start-Process $exe -PassThru
if (-not $second.WaitForExit(10000)) { throw 'A second copy kept running.' }
Stop-Process $app -Force
Start-Sleep 1
Set-Content (Join-Path $data 'keep.txt') 'mine'

$cable = Get-PnpDevice -Class AudioEndpoint -Status OK -ErrorAction SilentlyContinue | Where-Object FriendlyName -eq 'CABLE Output (VB-Audio Virtual Cable)'
if ($cable) {
  Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class Enumerator { }
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IDevice { int Activate(); int OpenPropertyStore(); [PreserveSig] int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id); }
[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IEnumerator { int EnumAudioEndpoints(); [PreserveSig] int GetDefaultAudioEndpoint(int flow, int role, out IDevice d); }
public static class Mic { public static string Id(int role) { IDevice d; string id; ((IEnumerator)new Enumerator()).GetDefaultAudioEndpoint(1, role, out d); d.GetId(out id); return id; } }
'@
  # One name per role: ordinary programs, multimedia, communication.
  function Default-Microphone { (0..2 | ForEach-Object { (Get-PnpDevice -InstanceId "SWD\MMDEVAPI\$([Mic]::Id($_))").FriendlyName } | Select-Object -Unique) -join ' + ' }
  $mine = Default-Microphone
  "Default microphone: $mine"
  if ($mine -match 'CABLE|\+') { throw 'This needs one microphone that is not the cable.' }
  # By id: the names here are those of the device manager, and the sound settings use others.
  $route = Get-PnpDevice -Class AudioEndpoint -Status OK | Where-Object FriendlyName -match '^(Speakers|CABLE Input) \(VB-Audio Virtual Cable\)$' | Select-Object -First 1
  $audio = @{
    running = $true
    input = @{ id = "wasapi:$([Mic]::Id(0))"; name = $mine }
    route = @{ id = "wasapi:$($route.InstanceId.Split('\')[-1].ToLower())"; name = $route.FriendlyName }
  }
  @{ schema = 2; onboarded = $true; everywhere = $true; audio = $audio } |
    ConvertTo-Json -Depth 5 | Set-Content (Join-Path $data 'settings.json')
  $app = Start-Process $exe -PassThru
  Start-Sleep 10
  "With Voxform on: $(Default-Microphone)"
  [System.Drawing.Graphics]::FromImage($img).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $img.Save("$shots/everywhere.png")
  if ((Default-Microphone) -ne $cable.FriendlyName) { throw 'The installed app did not become the default microphone.' }
  Stop-Process $app -Force
  Start-Sleep 2
  "After a crash: $(Default-Microphone)"
  if (-not (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce' -ErrorAction SilentlyContinue).Voxform) { throw 'Nothing would put the microphone back at the next login.' }
}

$un = Join-Path $dir 'uninstall.exe'
Start-Process $un -ArgumentList '/S' -Wait
for ($i = 0; $i -lt 20 -and (Test-Path $exe); $i++) { Start-Sleep 1 }
if (Test-Path $exe) { throw 'The program is still there after uninstalling.' }
if (-not (Test-Path (Join-Path $data 'keep.txt'))) { throw 'Uninstalling deleted user data.' }
if ($cable) {
  "After uninstalling: $(Default-Microphone)"
  if ((Default-Microphone) -ne $mine) { throw 'The old default microphone did not come back.' }
  if ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce' -ErrorAction SilentlyContinue).Voxform) { throw 'The entry for the next login is still there.' }
}
'Uninstalled. Settings and presets were kept.'
