# Gera dist\KPlayer (pasta pronta para uso), o .zip e o instalador (requer Inno Setup 6).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot; Push-Location $root
try {
  $dll = 'vendor\libmpv\libmpv-2.dll'
  if (-not (Test-Path $dll)) { throw "Falta $dll. Veja o README." }
  # Os caminhos deste computador nao vao dentro do executavel publicado.
  $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
  $flags = @((Select-String -Path .cargo\config.toml -Pattern '"([^"]+)"' -AllMatches | Where-Object Line -match 'rustflags').Matches | ForEach-Object { $_.Groups[1].Value })
  $env:CARGO_ENCODED_RUSTFLAGS = ($flags + "--remap-path-prefix=$cargo=cargo" + "--remap-path-prefix=$root=KPlayer") -join [char]0x1f
  try { cargo build --release -p kplayer-app } finally { Remove-Item Env:CARGO_ENCODED_RUSTFLAGS }
  if ($LASTEXITCODE) { throw 'Falha na compilacao' }
  $v = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
  $out = 'dist\KPlayer'; New-Item -ItemType Directory -Force "$out\licenses" | Out-Null
  Copy-Item target\release\KPlayer.exe, $dll $out -Force
  Copy-Item licenses\* "$out\licenses" -Force
  Copy-Item LICENSE "$out\licenses\KPlayer-MIT.txt" -Force
  $zip = "dist\KPlayer-$v-x64.zip"; Compress-Archive -Path $out -DestinationPath $zip -Force
  $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
  $made = @($zip)
  if ($iscc) {
    & $iscc /Qp "/DAppVersion=$v" installer\kplayer.iss; if ($LASTEXITCODE) { throw 'Falha no instalador' }
    $made += "dist\KPlayer-$v-instalador.exe"
  } else { Write-Warning 'Inno Setup 6 nao encontrado: instalador nao gerado.' }
  Get-Item (@("$out\*") + $made) | Where-Object { -not $_.PSIsContainer } | ForEach-Object { '{0,8:N1} MB  {1}' -f ($_.Length / 1MB), $_.FullName }
  Get-FileHash $made | ForEach-Object { "$($_.Hash)  $(Split-Path -Leaf $_.Path)" }
} finally { Pop-Location }
