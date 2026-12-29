; Setup wizard for Windows, built with Inno Setup. `iscc /DVersion=x.y.z /DStage=folder windows.iss`
#define Types "mp4;mkv;mov;avi;webm;m4v;mts;m2ts;mpg;mpeg;wmv;flv;3gp;ts"

[Setup]
AppId={{B7C1B0B4-6E0E-4E52-9E3B-4C1D5A0F7A21}
AppName=LightPlay
AppVersion={#Version}
AppPublisher=Unknows05
AppPublisherURL=https://github.com/Unknows05/lightplay
DefaultDirName={autopf}\LightPlay
DefaultGroupName=LightPlay
LicenseFile=..\LICENSE
SetupIconFile=..\assets\lightplay.ico
UninstallDisplayIcon={app}\lightplay.exe
OutputDir=..\dist
OutputBaseFilename=LightPlay-Setup-{#Version}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; install for this user without an administrator, or for everyone if chosen
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ChangesAssociations=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "openwith"; Description: "List LightPlay under ""Open with"" for video files"

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{group}\LightPlay"; Filename: "{app}\lightplay.exe"
Name: "{group}\Uninstall LightPlay"; Filename: "{uninstallexe}"
Name: "{autodesktop}\LightPlay"; Filename: "{app}\lightplay.exe"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\LightPlay.Video"; ValueType: string; ValueData: "Video"; Flags: uninsdeletekey; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\LightPlay.Video\DefaultIcon"; ValueType: string; ValueData: "{app}\lightplay.exe,0"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\LightPlay.Video\shell\open\command"; ValueType: string; ValueData: """{app}\lightplay.exe"" ""%1"""; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "LightPlay"; Flags: uninsdeletekey; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Video player"; Tasks: openwith
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "LightPlay"; ValueData: "Software\LightPlay\Capabilities"; Flags: uninsdeletevalue; Tasks: openwith
#define I 0
#define Rest Types + ";"
#sub AddType
  #define Ext Copy(Rest, 1, Pos(";", Rest) - 1)
Root: HKA; Subkey: "Software\Classes\.{#Ext}\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".{#Ext}"; ValueData: "LightPlay.Video"; Tasks: openwith
  #define Rest Copy(Rest, Pos(";", Rest) + 1)
#endsub
#for {I = 0; Pos(";", Rest) > 0; I++} AddType

[Run]
Filename: "{app}\lightplay.exe"; Description: "Open LightPlay"; Flags: nowait postinstall skipifsilent
; Windows only lets the person choose the default player, so open that page for them
Filename: "ms-settings:defaultapps"; Description: "Choose LightPlay as your video player (opens Windows Settings)"; Flags: shellexec nowait postinstall skipifsilent unchecked; Tasks: openwith
