# Compara a memória privada entre configurações: cada variante é um texto KPLAYER_MPV ("a=b;c=d").
# Mostra a mediana de 3 leituras após o vídeo estabilizar. Quatro instâncias por vez.
param([string[]]$Variants = @(''), [string]$File = "$PSScriptRoot\..\samples\long\longo.mkv", [string]$Exe = "$PSScriptRoot\..\target\release\KPlayer.exe", [int]$Settle = 6)
$env:KPLAYER_LIBMPV = (Resolve-Path "$PSScriptRoot\..\vendor\libmpv\libmpv-2.dll").Path; $File = (Resolve-Path $File).Path
for ($i = 0; $i -lt $Variants.Count; $i += 4) {
  $set = foreach ($v in $Variants[$i..([Math]::Min($i + 3, $Variants.Count - 1))]) {
    $d = Join-Path $env:TEMP ("kp-mem-" + [guid]::NewGuid()); $env:KPLAYER_DATA = $d; $env:KPLAYER_LOG = "$d.log"; $env:KPLAYER_MPV = $v
    [pscustomobject]@{ V = $v; D = $d; P = Start-Process $Exe -PassThru -ArgumentList "`"$File`""; M = @() }
  }
  Start-Sleep $Settle
  1..3 | % { foreach ($s in $set) { $s.P.Refresh(); $s.M += $s.P.PrivateMemorySize64 / 1MB; $s.D | Out-Null }; Start-Sleep -Milliseconds 700 }
  foreach ($s in $set) {
    '{0,5:N0} MB  {1,3} threads  {2}' -f ($s.M | Sort-Object)[1], $s.P.Threads.Count, $(if ($s.V) { $s.V } else { '(atual)' })
    [void]$s.P.CloseMainWindow(); if (-not $s.P.WaitForExit(4000)) { $s.P.Kill() }
    if (-not $s.V -and $Variants.Count -eq 1) { Get-Content "$($s.D).log" }
    Get-Content "$($s.D).log" -ErrorAction SilentlyContinue | Select-String 'recusada'
    Remove-Item -Recurse -Force $s.D, "$($s.D).log" -ErrorAction SilentlyContinue
  }
}
