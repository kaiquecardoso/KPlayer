# Dirige o KPlayer para testes: abre com dados isolados, envia entradas por mensagem e captura a janela.
# Passos: key:<VK hex> | click:x,y | rclick:x,y | move:x,y | wheel:n,x,y | char:c | down:x,y | up:x,y | size:w,h | wait:ms | shot:nome | stat | cmd:max
param([string[]]$Steps, [string[]]$Files = @(), [string]$Out = "$env:TEMP\kplayer-test", [switch]$Keep, [string]$Exe = "$PSScriptRoot\..\target\release\KPlayer.exe")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class W {
  public struct R { public int L,T,Rt,B; }
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint f);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int hh,uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  public static void Shot(IntPtr h,string p){ R r; GetClientRect(h,out r); using(var b=new Bitmap(r.Rt,r.B)){ using(var g=Graphics.FromImage(b)){ var dc=g.GetHdc(); PrintWindow(h,dc,3); g.ReleaseHdc(dc);} b.Save(p);} }
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr]-4)
New-Item -ItemType Directory -Force $Out | Out-Null
$env:KPLAYER_DATA = "$Out\data"; $env:KPLAYER_LOG = "$Out\log.txt"
$env:KPLAYER_LIBMPV = (Resolve-Path "$PSScriptRoot\..\vendor\libmpv\libmpv-2.dll").Path
$sw = [Diagnostics.Stopwatch]::StartNew()
$p = if ($Files.Count) { Start-Process $Exe -PassThru -ArgumentList ($Files | % { '"' + (Resolve-Path $_).Path + '"' }) } else { Start-Process $Exe -PassThru }
while ($p.MainWindowHandle -eq 0 -and $sw.ElapsedMilliseconds -lt 8000 -and -not $p.HasExited) { Start-Sleep -Milliseconds 10; $p.Refresh() }
"janela em $($sw.ElapsedMilliseconds) ms"
$h = $p.MainWindowHandle; $k = [W]::GetDpiForWindow($h) / 96.0
function L($x, $y) { [IntPtr](([int]([int]$y * $k) -shl 16) -bor ([int]([int]$x * $k) -band 0xffff)) }
foreach ($s in $Steps) {
  if ($p.HasExited) { "ENCERROU codigo $($p.ExitCode) antes de $s"; break }
  $c, $a = $s -split ':', 2; $v = @("$a" -split ',')
  switch ($c) {
    'key'    { [void][W]::PostMessage($h, 0x100, [IntPtr][Convert]::ToInt32($a, 16), [IntPtr]1) }
    'char'   { [void][W]::PostMessage($h, 0x102, [IntPtr][int][char]$a, [IntPtr]1) }
    'move'   { [void][W]::PostMessage($h, 0x200, [IntPtr]0, (L $v[0] $v[1])) }
    'click'  { $l = L $v[0] $v[1]; [void][W]::PostMessage($h, 0x201, [IntPtr]1, $l); Start-Sleep -Milliseconds 40; [void][W]::PostMessage($h, 0x202, [IntPtr]0, $l) }
    'down'   { [void][W]::PostMessage($h, 0x201, [IntPtr]1, (L $v[0] $v[1])) }
    'up'     { [void][W]::PostMessage($h, 0x202, [IntPtr]0, (L $v[0] $v[1])) }
    'wheel'  { [void][W]::PostMessage($h, 0x20A, [IntPtr]([int]$v[0] * 120 -shl 16), [IntPtr]0) }
    'rclick' { [void][W]::PostMessage($h, 0x205, [IntPtr]0, (L $v[0] $v[1])) }
    'size'   { [void][W]::SetWindowPos($h, [IntPtr]0, 60, 60, [int]([int]$v[0] * $k), [int]([int]$v[1] * $k), 0x14) }
    'max'    { [void][W]::PostMessage($h, 0x112, [IntPtr]0xF030, [IntPtr]0) }
    'wait'   { Start-Sleep -Milliseconds ([int]$a) }
    'shot'   { [W]::Shot($h, "$Out\$a.png") }
    'stat'   {
      $p.Refresh(); $t0 = $p.TotalProcessorTime; $m = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep -Milliseconds 4000; $p.Refresh()
      $cpu = ($p.TotalProcessorTime - $t0).TotalMilliseconds / $m.ElapsedMilliseconds * 100
      "stat ${a}: privada {0:N0} MB, conjunto {1:N0} MB, CPU {2:N2}% de um nucleo, {3} threads" -f ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB), $cpu, $p.Threads.Count
    }
  }
  Start-Sleep -Milliseconds 30
}
if (-not $Keep -and -not $p.HasExited) {
  [void][W]::PostMessage($h, 0x10, [IntPtr]0, [IntPtr]0)
  if ($p.WaitForExit(4000)) { "saida limpa, codigo $($p.ExitCode)" } else { 'NAO ENCERROU'; $p.Kill() }
}
if (Test-Path "$Out\log.txt") { 'log:'; Get-Content "$Out\log.txt" -Tail 25 }
