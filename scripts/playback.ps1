# Teste de fluidez: reproduz cada arquivo por alguns segundos no aplicativo real e falha se descartar quadros.
# Até 12 descartes são tolerados: ocorrem só na abertura (cerca de 80 ms em 120 fps) e não crescem com o tempo.
param([string[]]$Files, [int]$Seconds = 5, [int]$Allowed = 12)
$root = Split-Path $PSScriptRoot
if (-not $Files) { $Files = 'long\longo.mkv', 'long\longo4k.mkv', 'res_1920x1080_60.mp4', 'res_3840x1080_120.mp4', 'res_7680x4320_30.mp4', 'vfr.mkv', 'prores_pcm.mov' | % { "$root\samples\$_" } }
$env:KPLAYER_LIBMPV = "$root\vendor\libmpv\libmpv-2.dll"; $bad = 0
foreach ($f in $Files | ? { Test-Path $_ }) {
  $d = Join-Path $env:TEMP ("kp-play-" + [guid]::NewGuid()); New-Item -ItemType Directory $d | Out-Null
  $env:KPLAYER_DATA = $d; $env:KPLAYER_LOG = "$d\log.txt"
  # Playlist de um item: o vídeo termina parado, sem abrir o vizinho.
  Set-Content "$d\um.m3u8" (Resolve-Path $f).Path -Encoding UTF8
  $p = Start-Process "$root\target\release\KPlayer.exe" -PassThru -ArgumentList "`"$d\um.m3u8`""
  Start-Sleep $Seconds; $p.Refresh(); $m = $p.PrivateMemorySize64 / 1MB; [void]$p.CloseMainWindow(); if (-not $p.WaitForExit(4000)) { $p.Kill(); $bad++; 'TRAVOU' }
  $l = Get-Content "$d\log.txt" -Encoding UTF8 | Select-String 'descartados: (\d+)'; $n = [int]$l.Matches[0].Groups[1].Value
  if ($n -gt $Allowed) { $bad++ }
  '{0}  {1,3} descartados  {2,4:N0} MB  {3}' -f $(if ($n -gt $Allowed) { 'FALHA' } else { 'OK   ' }), $n, $m, (Split-Path $f -Leaf)
  Remove-Item -Recurse -Force $d
}
Remove-Item Env:KPLAYER_DATA, Env:KPLAYER_LOG, Env:KPLAYER_LIBMPV; exit $bad
