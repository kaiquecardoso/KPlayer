# Confere comportamentos nativos da janela e estresse, sem usar o mouse real.
param([string]$Out = "$env:TEMP\kplayer-native")
. "$PSScriptRoot\drive.ps1" -Out $Out -Files "$PSScriptRoot\..\samples\multi.mkv" -Steps 'wait:900' -Keep
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class N {
  public struct R { public int L,T,Rt,B; } public struct P { public int X,Y; }
  [StructLayout(LayoutKind.Sequential)] public struct MI { public int cb; public R M, W; public uint f; }
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out R r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,out R r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h,ref P p);
  [DllImport("user32.dll")] public static extern IntPtr MonitorFromWindow(IntPtr h,uint f);
  [DllImport("user32.dll")] public static extern bool GetMonitorInfo(IntPtr m,ref MI i);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int c);
}
'@
$script:bad = 0
function Check($n, $a, $e) { if ("$a" -eq "$e") { "OK    $n" } else { $script:bad++; "FALHA $n (obtido $a, esperado $e)" } }
function Hit($x, $y) { [int][N]::SendMessage($h, 0x84, [IntPtr]0, [IntPtr](($y -shl 16) -bor ($x -band 0xffff))) }
$r = New-Object N+R; $c = New-Object N+R; [void][N]::GetWindowRect($h, [ref]$r); [void][N]::GetClientRect($h, [ref]$c)
Check 'cliente ocupa toda a janela' "$($c.Rt)x$($c.B)" "$($r.Rt-$r.L)x$($r.B-$r.T)"
$mx = [int](($r.L + $r.Rt) / 2); $my = [int](($r.T + $r.B) / 2)
Check 'borda esquerda' (Hit $r.L $my) 10; Check 'borda direita' (Hit ($r.Rt-1) $my) 11
Check 'borda superior' (Hit $mx $r.T) 12; Check 'borda inferior' (Hit $mx ($r.B-1)) 15
Check 'canto sup. esq.' (Hit $r.L $r.T) 13; Check 'canto sup. dir.' (Hit ($r.Rt-1) $r.T) 14
Check 'canto inf. esq.' (Hit $r.L ($r.B-1)) 16; Check 'canto inf. dir.' (Hit ($r.Rt-1) ($r.B-1)) 17
Check 'arrastar pelo topo (HTCAPTION)' (Hit $mx ($r.T + [int](24*$k))) 2
Check 'Snap Layouts (HTMAXBUTTON)' (Hit ($r.Rt - [int](64*$k)) ($r.T + [int](24*$k))) 9
Check 'centro e cliente' (Hit $mx $my) 1
[void][N]::ShowWindow($h, 3); Start-Sleep -Milliseconds 400
$i = New-Object N+MI; $i.cb = 40; [void][N]::GetMonitorInfo([N]::MonitorFromWindow($h, 2), [ref]$i)
$p0 = New-Object N+P; [void][N]::ClientToScreen($h, [ref]$p0); [void][N]::GetClientRect($h, [ref]$c)
Check 'maximizada = area util' "$($p0.X),$($p0.Y) $($c.Rt)x$($c.B)" "$($i.W.L),$($i.W.T) $($i.W.Rt-$i.W.L)x$($i.W.B-$i.W.T)"
[void][W]::PostMessage($h, 0x100, [IntPtr]0x46, [IntPtr]1); Start-Sleep -Milliseconds 400
[void][N]::GetWindowRect($h, [ref]$r); Check 'tela cheia = monitor' "$($r.L),$($r.T) $($r.Rt)x$($r.B)" "$($i.M.L),$($i.M.T) $($i.M.Rt)x$($i.M.B)"
[void][W]::PostMessage($h, 0x100, [IntPtr]0x1B, [IntPtr]1); Start-Sleep -Milliseconds 300; [void][N]::ShowWindow($h, 9); Start-Sleep -Milliseconds 300
$p.Refresh(); $m0 = $p.PrivateMemorySize64
$sw.Restart(); foreach ($n in 0..199) { [void][W]::SetWindowPos($h, [IntPtr]0, 60, 60, 500 + ($n * 37 % 900), 320 + ($n * 23 % 500), 0x14) }
"200 redimensionamentos em $($sw.ElapsedMilliseconds) ms"
foreach ($n in 0..24) { [void][W]::PostMessage($h, 0x100, [IntPtr]0x4E, [IntPtr]1); Start-Sleep -Milliseconds 350 }
foreach ($n in 0..59) { [void][W]::PostMessage($h, 0x100, [IntPtr]$(if ($n % 2) { 0x4C } else { 0x4A }), [IntPtr]1) }
Start-Sleep -Milliseconds 1500; $p.Refresh()
"memoria: {0:N0} MB antes, {1:N0} MB depois de 25 trocas de arquivo e 60 buscas" -f ($m0/1MB), ($p.PrivateMemorySize64/1MB)
$resp = $p.Responding
Check 'responde apos estresse' $resp True
[void][W]::PostMessage($h, 0x10, [IntPtr]0, [IntPtr]0); Check 'encerra' ($p.WaitForExit(5000)) True; Check 'codigo de saida' $p.ExitCode 0
if (Test-Path "$Out\log.txt") { Get-Content "$Out\log.txt" -Tail 20 }
exit $script:bad
