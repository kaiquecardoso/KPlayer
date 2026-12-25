# Gera dist\KPlayer (pasta pronta para uso) e o .zip correspondente.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot; Push-Location $root
try {
  $dll = 'vendor\libmpv\libmpv-2.dll'
  if (-not (Test-Path $dll)) { throw "Falta $dll. Veja o README." }
  cargo build --release -p kplayer-app; if ($LASTEXITCODE) { throw 'Falha na compilacao' }
  $v = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
  $out = 'dist\KPlayer'; New-Item -ItemType Directory -Force "$out\licenses" | Out-Null
  Copy-Item target\release\KPlayer.exe, $dll, README.md $out -Force
  Copy-Item licenses\* "$out\licenses" -Force
  $zip = "dist\KPlayer-$v-x64.zip"; Compress-Archive -Path $out -DestinationPath $zip -Force
  Get-Item "$out\*", $zip | Where-Object { -not $_.PSIsContainer } | ForEach-Object { '{0,8:N1} MB  {1}' -f ($_.Length / 1MB), $_.FullName }
  (Get-FileHash $zip).Hash
} finally { Pop-Location }
