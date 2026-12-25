# Mede o arraste na barra de progresso: 40 movimentos em cerca de 1,3 s. Falha se a imagem ficar mais de 400 ms parada.
param([string[]]$Files)
$root = Split-Path $PSScriptRoot; $bad = 0
if (-not $Files) { $Files = 'long\longo.mkv', 'long\longo4k.mkv', 'res_7680x4320_30.mp4' | % { "$root\samples\$_" } }
# Janela de 1280x720: a linha do tempo vai de x=328 a 952, em y=622.
$st = @('wait:1500', 'size:1280,720', 'wait:500', 'down:400,622'); foreach ($i in 1..40) { $st += "move:$(400 + $i * 8),622" }; $st += 'up:720,622', 'wait:500'
foreach ($f in $Files) {
  $o = Join-Path $env:TEMP ("kp-scrub-" + [guid]::NewGuid())
  $m = & "$root\scripts\drive.ps1" -Files $f -Out $o -Steps $st | Select-String 'arraste: (\d+) buscas, (\d+) ms.*?(\d+) no pior caso(.*)'
  $ok = $m -and [int]$m.Matches[0].Groups[3].Value -le 400; if (-not $ok) { $bad++ }
  '{0}  {1}  {2}' -f $(if ($ok) { 'OK   ' } else { 'FALHA' }), (Split-Path $f -Leaf), $(if ($m) { $g = $m.Matches[0].Groups; "$($g[1]) imagens, media $($g[2]) ms, pior $($g[3]) ms$(if ($g[4].Value) { ', quadros-chave' })" })
  Remove-Item -Recurse -Force $o
}
exit $bad
