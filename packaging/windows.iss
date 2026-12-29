; Setup wizard for Windows, built with Inno Setup. `iscc /DVersion=x.y.z /DStage=folder windows.iss`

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
Source: "{#Stage}\*"; Excludes: "vulkan-1.dll"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs
; only for computers whose graphics driver did not bring its own
Source: "{#Stage}\vulkan-1.dll"; DestDir: "{app}"; Flags: ignoreversion; Check: not FileExists(ExpandConstant('{sys}\vulkan-1.dll'))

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
Root: HKA; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp4"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mkv"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mov"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avi"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webm"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4v"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.mts\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mts"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m2ts"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpg"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpeg"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wmv"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.flv\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flv"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.3gp\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3gp"; ValueData: "LightPlay.Video"; Tasks: openwith
Root: HKA; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: string; ValueName: "LightPlay.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith
Root: HKA; Subkey: "Software\LightPlay\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ts"; ValueData: "LightPlay.Video"; Tasks: openwith

[Run]
Filename: "{app}\lightplay.exe"; Description: "Open LightPlay"; Flags: nowait postinstall skipifsilent
; Windows only lets the person choose the default player, so open that page for them
Filename: "ms-settings:defaultapps"; Description: "Choose LightPlay as your video player (opens Windows Settings)"; Flags: shellexec nowait postinstall skipifsilent unchecked; Tasks: openwith
