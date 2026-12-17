#ifndef ArchName
  #define ArchName "x64"
#endif

[Setup]
AppId={{8D6E4A7B-2C3E-4C1B-9F70-6E1A23456789}
AppName=Rusty Cut Pro
AppVersion=1.0.0
AppVerName=Rusty Cut Pro 1.0.0
AppPublisher=Rusty Cut Pro
DefaultDirName={autopf}\Rusty Cut Pro
DisableDirPage=no
DefaultGroupName=Rusty Cut Pro
AllowNoIcons=yes
OutputDir=..\installers\windows
OutputBaseFilename=RustyCutPro-1.0.0-Windows-{#ArchName}-Setup
SetupIconFile=..\assets\icon.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
#if ArchName == "x64"
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#elif ArchName == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x86compatible
#endif
UninstallDisplayIcon={app}\RustyCutPro.ico

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\installers\windows\{#ArchName}\RustyCutPro.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\installers\windows\{#ArchName}\RustyCutPro.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Rusty Cut Pro"; Filename: "{app}\RustyCutPro.exe"; IconFilename: "{app}\RustyCutPro.ico"
Name: "{group}\Uninstall Rusty Cut Pro"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Rusty Cut Pro"; Filename: "{app}\RustyCutPro.exe"; IconFilename: "{app}\RustyCutPro.ico"; Tasks: desktopicon

[Registry]
Root: HKCR; Subkey: ".fcprust"; ValueType: string; ValueName: ""; ValueData: "RustyCutPro.Project"; Flags: uninsdeletevalue
Root: HKCR; Subkey: "RustyCutPro.Project"; ValueType: string; ValueName: ""; ValueData: "Rusty Cut Pro Project"; Flags: uninsdeletekey
Root: HKCR; Subkey: "RustyCutPro.Project\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\RustyCutPro.ico,0"
Root: HKCR; Subkey: "RustyCutPro.Project\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\RustyCutPro.exe"" ""%1"""

[Run]
Filename: "{app}\RustyCutPro.exe"; Description: "{cm:LaunchProgram,Rusty Cut Pro}"; Flags: nowait postinstall skipifsilent
