# Testa o instalador de dist\ (com /CURRENTUSER, para nao pedir administrador): instalar, abrir, bloquear com o KPlayer aberto, atualizar e desinstalar sem deixar rastros.
param([string]$Video = 'samples\long\longo120.mp4')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot; Push-Location $root
$script:bad = 0
function Assert-That($name, $ok) { if ($ok) { "OK     $name" } else { "FALHA  $name"; $script:bad++ } }
$cls = 'HKCU:\Software\Classes'
$un = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C1B5B0E-3B0A-4C53-9D5E-6B0F2A8E41D7}_is1'
if ((Test-Path $un) -or (Test-Path ($un -replace '^HKCU', 'HKLM'))) { throw 'O KPlayer ja esta instalado; o teste mexeria nele.' }
if (Get-Process KPlayer -ErrorAction SilentlyContinue) { throw 'Feche o KPlayer antes do teste.' }
$tmp = Join-Path $env:TEMP "kplayer-inst-$PID"; $app = "$tmp\com espaço\KPlayer"
New-Item -ItemType Directory -Force "$tmp\dados" | Out-Null
$lnk = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\KPlayer.lnk"
$exts = [regex]::Matches((Select-String 'crates\kplayer-core\src\files.rs' -Pattern 'pub const VIDEO').Line, '"(\w+)"') | ForEach-Object { $_.Groups[1].Value }
function Get-Ext { ($exts | ForEach-Object { $k = "$cls\.$_"; if (Test-Path $k) { "$_=$((Get-Item $k).GetValue('')):$((Get-ChildItem $k | ForEach-Object PSChildName | Sort-Object) -join ',')" } }) -join ';' }
function Invoke-Wait($file, $argv) {
  $p = Start-Process $file $argv -PassThru; $null = $p.Handle
  if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "$file nao terminou" }
  $p.ExitCode
}
$env:KPLAYER_DATA = "$tmp\dados"
$play = $null
try {
  $v = (Select-String Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
  $setup = "dist\KPlayer-$v-instalador.exe"
  $quiet = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /DIR=`"$app`""
  $before = Get-Ext
  Assert-That 'instala sem administrador' ((Invoke-Wait $setup $quiet) -eq 0)
  Assert-That 'arquivos iguais aos de dist' (-not (Compare-Object (Get-ChildItem dist\KPlayer -Recurse -File | Get-FileHash | ForEach-Object Hash) (Get-ChildItem $app -Recurse -File -Exclude 'unins*' | Get-FileHash | ForEach-Object Hash)))
  Assert-That 'atalho no menu Iniciar' (Test-Path $lnk)
  Assert-That 'versao em Aplicativos instalados' ((Get-ItemProperty $un).DisplayVersion -eq $v)
  Assert-That 'editor' ((Get-ItemProperty $un).Publisher -eq 'Kaique Cardoso de Oliveira')
  $fa = Get-Item 'HKCU:\Software\KPlayer\Capabilities\FileAssociations'
  Assert-That "$($exts.Count) formatos iguais aos do aplicativo" (-not (Compare-Object $exts ($fa.Property | ForEach-Object { $_.TrimStart('.') })))
  Assert-That 'todos em Abrir com' (-not ($exts | Where-Object { (Get-Item "$cls\.$_\OpenWithProgids").Property -notcontains 'KPlayer.Video' }))
  $cmd = (Get-Item "$cls\KPlayer.Video\shell\open\command").GetValue('')
  Assert-That 'comando com aspas' ($cmd -eq "`"$app\KPlayer.exe`" `"%1`"")

  $play = Start-Process "$app\KPlayer.exe" "`"$((Resolve-Path $Video).Path)`"" -PassThru; $null = $play.Handle
  Start-Sleep 3; $play.Refresh()
  Assert-That 'abre e reproduz' (-not $play.HasExited -and $play.MainWindowTitle -like "$([IO.Path]::GetFileNameWithoutExtension($Video))*")
  Assert-That 'atualizar com ele aberto e recusado' ((Invoke-Wait $setup $quiet) -ne 0)
  $null = Invoke-Wait "$app\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
  Assert-That 'desinstalar com ele aberto e recusado' ((Test-Path "$app\KPlayer.exe") -and (Test-Path $un) -and -not $play.HasExited)
  $null = $play.CloseMainWindow(); Assert-That 'fecha sem erro' ($play.WaitForExit(5000) -and $play.ExitCode -eq 0)

  Set-Content "$app\licenses\LGPL-2.1.txt" 'antigo'
  Assert-That 'atualiza por cima' ((Invoke-Wait $setup $quiet) -eq 0 -and (Get-FileHash "$app\licenses\LGPL-2.1.txt").Hash -eq (Get-FileHash licenses\LGPL-2.1.txt).Hash)
  $null = Invoke-Wait "$app\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
  for ($i = 0; $i -lt 20 -and (Test-Path $app); $i++) { Start-Sleep -Milliseconds 250 }
  Assert-That 'desinstala os arquivos' (-not (Test-Path $app))
  Assert-That 'remove atalho e registro' (-not ((Test-Path $lnk) -or (Test-Path $un) -or (Test-Path "$cls\KPlayer.Video") -or (Test-Path "$cls\Applications\KPlayer.exe") -or (Test-Path 'HKCU:\Software\KPlayer') -or ((Get-Item 'HKCU:\Software\RegisteredApplications' -ErrorAction SilentlyContinue).Property -contains 'KPlayer')))
  Assert-That 'associacoes como antes' ((Get-Ext) -eq $before)
  Assert-That 'preferencias mantidas' (Test-Path "$tmp\dados\settings.json")
} finally {
  if ($play -and -not $play.HasExited) { $play.Kill(); $null = $play.WaitForExit(5000) }
  if (Test-Path "$app\unins000.exe") { $null = Invoke-Wait "$app\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' }
  Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item Env:KPLAYER_DATA; Pop-Location
}
"$script:bad falha(s)"; exit [int]($script:bad -gt 0)
