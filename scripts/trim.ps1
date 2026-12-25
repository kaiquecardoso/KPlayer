# Testa o corte no aplicativo real: copia as amostras para uma pasta temporária, corta pelo teclado e confere
# duração, faixas, cores e se o original ficou intacto. Requer ffprobe. Três arquivos por vez.
param([string[]]$Files = @('h264_aac.mp4', 'hdr10.mkv', 'hlg.mkv', 'rotated.mp4', 'vfr.mkv', 'prores_pcm.mov', 'hevc10_truehd.mkv', 'multi.mkv', 'mpeg2_ac3.vob', 'res_854x480_30.mp4', 'res_7680x4320_30.mp4', 'vp9_opus.webm'))
$root = Split-Path $PSScriptRoot; $bad = 0
$base = Join-Path $env:TEMP ("kp-trim-" + [guid]::NewGuid()); New-Item -ItemType Directory $base | Out-Null
function Probe($f, $s, $e) { (& ffprobe -v error -select_streams $s -show_entries $e -of default=nk=1:nw=1 $f) -join ' ' }
for ($i = 0; $i -lt $Files.Count; $i += 3) {
  $jobs = $Files[$i..([Math]::Min($i + 2, $Files.Count - 1))] | % {
    $d = Join-Path $base $_; New-Item -ItemType Directory $d | Out-Null; Copy-Item "$root\samples\$_" $d
    Start-Job -Name $_ -ArgumentList "$d\$_", "$base\out-$_", $root { param($f, $o, $r)
      # T entra no corte, I marca o início na posição atual, Enter abre a janela de salvar.
      & "$r\scripts\drive.ps1" -Files $f -Out $o -Steps 'wait:1300', 'key:54', 'wait:300', 'key:49', 'wait:300', 'key:0D', "save:$([IO.Path]::GetDirectoryName($f))\$([IO.Path]::GetFileNameWithoutExtension($f)) (corte)", 'wait:4500' } }
  $jobs | Wait-Job -Timeout 60 | Out-Null
  foreach ($j in $jobs) {
    $n = $j.Name; $src = "$base\$n\$n"; $why = @()
    $log = (Get-Content "$base\out-$n\log.txt" -Encoding UTF8) -join "`n"
    $new = @(Get-ChildItem "$base\$n" -Force | ? Name -ne $n)
    if ($new.Count -ne 1 -or $new[0].Name -notlike '*(corte).mp4') { $why += "arquivos: $($new.Name -join ', ')" } else {
      $c = $new[0].FullName; $m = [regex]::Match($log, 'corte de ([\d.]+) a ([\d.]+)')
      $want = [double]$m.Groups[2].Value - [double]$m.Groups[1].Value; $got = [double](Probe $c 'v:0' 'format=duration')
      if ([Math]::Abs($got - $want) -gt 0.35) { $why += "duracao $got em vez de $want" }
      if ([bool](Probe $src 'a:0' 'stream=codec_type') -ne [bool](Probe $c 'a:0' 'stream=codec_type')) { $why += 'audio' }
      $t = Probe $src 'v:0' 'stream=color_transfer'; if ($t -match '2084|b67' -and $t -ne (Probe $c 'v:0' 'stream=color_transfer')) { $why += 'cores HDR' }
    }
    if ((Get-FileHash $src).Hash -ne (Get-FileHash "$root\samples\$n").Hash) { $why += 'ORIGINAL ALTERADO' }
    if ($why) { $bad++; "FALHA  $n  $($why -join '; ')"; $log -split "`n" | Select-String 'corte' } else { "OK     $n  $(Probe $c 'v:0' 'stream=codec_name,pix_fmt,width,height,color_transfer')  $('{0:N2}' -f $got) s" }
  }
  $jobs | Remove-Job -Force
}
Remove-Item -Recurse -Force $base; exit $bad
