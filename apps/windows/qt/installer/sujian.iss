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

[Files]
; Keep the deployed Qt/KDE layout intact; qt.conf resolves plugins relative to the EXE.
Source: "..\dist\release\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\素笺"; Filename: "{app}\sujian-windows-qt.exe"; WorkingDir: "{app}"
