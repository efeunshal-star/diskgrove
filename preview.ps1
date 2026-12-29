$ErrorActionPreference = 'Stop'
mkdir shots | Out-Null
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force } catch { "resolution: $_" }
$vhd = "$env:RUNNER_TEMP\sample.vhdx"
@"
create vdisk file="$vhd" maximum=230000 type=expandable
select vdisk file="$vhd"
attach vdisk
create partition primary
format fs=ntfs quick label=Sample
assign letter=E
"@ | Set-Content -Encoding ascii "$env:RUNNER_TEMP\d.txt"
diskpart /s "$env:RUNNER_TEMP\d.txt"
Start-Sleep 3
function Big($path, $gb) {
  $p = "E:\$path"; New-Item -ItemType Directory -Force (Split-Path $p) | Out-Null
  New-Item -ItemType File -Force $p | Out-Null
  fsutil sparse setflag $p | Out-Null
  $f = [IO.File]::OpenWrite($p); $f.SetLength([long]($gb * 1GB)); $f.Close()
}
Big 'Program Files\Epic Games\UE_5.4\Engine\engine.pak' 41
Big 'Program Files\Epic Games\Fortnite\game.pak' 27.3
Big 'Program Files\Adobe\Photoshop\photoshop.exe' 4
Big 'Program Files\Strange Program\data.dat' 1.9
Big 'Program Files\Common Files\shared.dll' 0.01
Big 'Program Files (x86)\Steam\steamapps\common\Portal 2\pak01.vpk' 11.7
Big 'Program Files (x86)\Steam\steamapps\shadercache\620\cache.bin' 1.3
Big 'Windows\WinSxS\base.dll' 8.8
Big 'Windows\System32\driver.sys' 1.6
Big 'Windows\SoftwareDistribution\Download\update.cab' 1.8
Big 'pagefile.sys' 7.8
Big 'hiberfil.sys' 6.3
Big 'Users\Alex\Videos\holiday.mp4' 9.4
Big 'Users\Alex\Pictures\2026\photos.jpg' 3.2
Big 'Users\Alex\Music\album.flac' 1.4
Big 'Users\Alex\Downloads\backup.zip' 4.6
Big 'Users\Alex\Documents\report.pdf' 0.9
Big 'Users\Alex\AppData\Local\Temp\setup\setup.tmp' 6.1
Big 'Users\Alex\AppData\Local\Spotify\Data\music.file' 2.2
Big 'Users\Alex\AppData\Local\Google\Chrome\User Data\Default\Cache\data_1' 1.2
Add-Type -AssemblyName System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public class W {
 [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rr, B; }
 [StructLayout(LayoutKind.Sequential)] public struct P { public int X, Y; }
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int g, uint f);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e); }'
function Open($language, $theme, $arg) {
  $d = "$env:APPDATA\DiskGrove"; New-Item -ItemType Directory -Force $d | Out-Null
  if ($language) { "language=$language`ntheme=$theme`nzoom=100`nfast_start=false" | Set-Content "$d\settings.txt" }
  else { Remove-Item "$d\settings.txt" -ErrorAction Ignore }
  $script:p = if ($arg) { Start-Process target\release\diskgrove.exe -ArgumentList $arg -PassThru } else { Start-Process target\release\diskgrove.exe -PassThru }
  Start-Sleep 5; $p.Refresh(); $script:h = $p.MainWindowHandle
  [W]::SetWindowPos($h, 0, 20, 20, 0, 0, 1) | Out-Null
  [W]::SetForegroundWindow($h) | Out-Null
  [W]::SetCursorPos(1900, 1000) | Out-Null; Start-Sleep 1
}
function At($x, $y) { $o = New-Object W+P; $o.X = $x; $o.Y = $y; [W]::ClientToScreen($h, [ref]$o) | Out-Null; $o }
function Click($x, $y) {
  $o = At $x $y; [W]::SetCursorPos($o.X, $o.Y) | Out-Null; Start-Sleep -Milliseconds 300
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 300; [W]::SetCursorPos(1900, 1000) | Out-Null; Start-Sleep 1
}
function Shot($name) {
  $r = New-Object W+R; [W]::GetClientRect($h, [ref]$r) | Out-Null; $o = At 0 0
  $b = New-Object Drawing.Bitmap $r.Rr, $r.B
  [Drawing.Graphics]::FromImage($b).CopyFromScreen($o.X, $o.Y, 0, 0, $b.Size)
  $b.Save("$PWD\shots\$name.png"); "$name $($b.Size)"
}
Open 'en' 'light' 'E:\'; Click 40 140; Shot 'light'; Click 880 74; Shot 'cleanup'; Click 700 74; Shot 'largest'; Click 1190 25; Shot 'settings'; Click 564 261; Shot 'switched'; Get-Content "$env:APPDATA\DiskGrove\settings.txt"; Stop-Process $p
Open 'en' 'dark' 'E:\'; Click 40 140; Shot 'dark'; Click 177 140; Shot 'explain'; Stop-Process $p
Open 'tr' 'light' 'E:\'; Click 40 140; Shot 'turkish'; Stop-Process $p
Open $null $null $null; Shot 'start-default'; Stop-Process $p
