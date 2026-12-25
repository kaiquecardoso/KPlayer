; Instalador do KPlayer (Inno Setup 6). Gerado por scripts\package.ps1, que informa AppVersion.
#ifndef AppVersion
  #error Rode scripts\package.ps1
#endif
; Nome da pasta em %APPDATA%. Os testes usam outro nome para não tocar nos dados reais.
#ifndef DataName
  #define DataName "KPlayer"
#endif
#ifndef OutName
  #define OutName "KPlayer-" + AppVersion + "-instalador"
#endif
#define Exe "KPlayer.exe"

[Setup]
; O AppId identifica o programa entre versões: nunca mude.
AppId={{7C1B5B0E-3B0A-4C53-9D5E-6B0F2A8E41D7}
AppName=KPlayer
AppVersion={#AppVersion}
AppVerName=KPlayer {#AppVersion}
AppPublisher=Kaique Cardoso de Oliveira
VersionInfoVersion={#AppVersion}
AppMutex=KPlayerRunning
; Em Arquivos de Programas, para todos os usuários. Sem administrador, só para o usuário atual: /CURRENTUSER na linha de comando.
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=commandline
; Preferências ficam no perfil de cada usuário; a desinstalação só oferece apagar as de quem desinstala.
UsedUserAreasWarning=no
DefaultDirName={autopf}\KPlayer
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
UninstallDisplayName=KPlayer
UninstallDisplayIcon={app}\{#Exe}
SetupIconFile=..\assets\kplayer.ico
WizardStyle=modern dynamic
WizardImageFile=..\assets\instalador.png
WizardImageFileDynamicDark=..\assets\instalador.png
WizardSmallImageFile=..\assets\icon-256.png
WizardSmallImageFileDynamicDark=..\assets\icon-256.png
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename={#OutName}

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Messages]
SelectDirDesc=Onde o KPlayer deve ser instalado?
SelectDirLabel3=O KPlayer será instalado na pasta abaixo.
SelectDirBrowseLabel=Para usar outra pasta, clique em Procurar.
WizardSelectTasks=Atalhos
SelectTasksDesc=O KPlayer sempre aparece no menu Iniciar.
SelectTasksLabel2=Escolha se quer mais algum atalho.
FinishedHeadingLabel=KPlayer instalado
FinishedLabel=O KPlayer está no menu Iniciar e em "Abrir com", no menu dos seus vídeos.
ClickFinish=Clique em Concluir para sair.
ConfirmUninstall=Remover o KPlayer deste computador?

[Tasks]
Name: "desktop"; Description: "Criar um atalho na área de trabalho"; Flags: unchecked

[InstallDelete]
; Versões de teste levavam o README; as imagens dele só existem no GitHub.
Type: files; Name: "{app}\README.md"

[Files]
Source: "..\dist\KPlayer\*"; DestDir: "{app}"; Excludes: "\data"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\KPlayer"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\KPlayer"; Filename: "{app}\{#Exe}"; Tasks: desktop

[Registry]
; Só oferece o KPlayer em "Abrir com" e em "Aplicativos padrão". A escolha do padrão é sempre do usuário.
Root: HKA; Subkey: "Software\Classes\KPlayer.Video"; ValueType: string; ValueData: "Vídeo"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\KPlayer.Video\DefaultIcon"; ValueType: string; ValueData: "{app}\{#Exe},0"
Root: HKA; Subkey: "Software\Classes\KPlayer.Video\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\{#Exe}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "KPlayer"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#Exe}\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""
Root: HKA; Subkey: "Software\KPlayer"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\KPlayer\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "KPlayer"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\KPlayer\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Reprodutor de vídeo"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "KPlayer"; ValueData: "Software\KPlayer\Capabilities"; Flags: uninsdeletevalue
; Mesma lista de `VIDEO` em crates\kplayer-core\src\files.rs (scripts\installer.ps1 confere).
#define Ext(str E) \
  'Root: HKA; Subkey: "Software\Classes\.' + E + '\OpenWithProgids"; ValueType: string; ValueName: "KPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty' + NewLine + \
  'Root: HKA; Subkey: "Software\Classes\Applications\' + Exe + '\SupportedTypes"; ValueType: string; ValueName: ".' + E + '"; ValueData: ""' + NewLine + \
  'Root: HKA; Subkey: "Software\KPlayer\Capabilities\FileAssociations"; ValueType: string; ValueName: ".' + E + '"; ValueData: "KPlayer.Video"'
#emit Ext("mp4")
#emit Ext("mkv")
#emit Ext("avi")
#emit Ext("mov")
#emit Ext("webm")
#emit Ext("flv")
#emit Ext("wmv")
#emit Ext("m4v")
#emit Ext("mpeg")
#emit Ext("mpg")
#emit Ext("ts")
#emit Ext("m2ts")
#emit Ext("mts")
#emit Ext("3gp")
#emit Ext("ogv")
#emit Ext("vob")
#emit Ext("mxf")
#emit Ext("asf")

[Run]
Filename: "{app}\{#Exe}"; Description: "Abrir o KPlayer"; Flags: postinstall nowait skipifsilent
Filename: "ms-settings:defaultapps?registeredAppUser=KPlayer"; Description: "Escolher o KPlayer como reprodutor padrão"; Flags: postinstall shellexec nowait skipifsilent unchecked; Check: not IsAdminInstallMode
Filename: "ms-settings:defaultapps?registeredAppMachine=KPlayer"; Description: "Escolher o KPlayer como reprodutor padrão"; Flags: postinstall shellexec nowait skipifsilent unchecked; Check: IsAdminInstallMode

[Code]
// Preferências e histórico só saem com um "sim". Em modo silencioso, ficam.
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Data: String;
begin
  Data := ExpandConstant('{userappdata}\{#DataName}');
  if (Step = usPostUninstall) and not UninstallSilent and DirExists(Data) then
    if MsgBox('Apagar também as preferências e o histórico de reprodução?' + #13#10#13#10 + 'Seus vídeos, cortes e capturas não são afetados.',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(Data, True, True, True);
end;
