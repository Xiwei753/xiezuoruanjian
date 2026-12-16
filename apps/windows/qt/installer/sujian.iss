[Setup]
; Stable product ID lets newer installers upgrade the same per-user installation.
AppId={{E8400BD7-5F11-4824-8CCA-32386E2D64B0}
AppName=素笺
AppVersion={#AppVersion}
AppPublisher=Xiwei753
AppPublisherURL=https://github.com/Xiwei753/xiezuoruanjian
DefaultDirName={userpf}\Sujian
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
UninstallDisplayIcon={app}\sujian-windows-qt.exe
OutputDir=..\dist
OutputBaseFilename=sujian-windows-qt-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
LanguageDetectionMethod=uilanguage

[Languages]
Name: "chinesesimplified"; MessagesFile: "languages\ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; Keep the deployed Qt/KDE layout intact; qt.conf resolves plugins relative to the EXE.
Source: "..\dist\release\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

Source: "languages\ChineseSimplified-LICENSE.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\素笺"; Filename: "{app}\sujian-windows-qt.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\素笺"; Filename: "{app}\sujian-windows-qt.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\sujian-windows-qt.exe"; WorkingDir: "{app}"; Description: "{cm:LaunchProgram,素笺}"; Flags: nowait postinstall skipifsilent
