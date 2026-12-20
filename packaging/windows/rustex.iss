; The Windows installer of Rustex, made with Inno Setup 6:
;   iscc /DVersion=0.1.0 /DBinaries=..\..\target\release packaging\windows\rustex.iss
; It installs for the current user, without administrator rights, unless the
; user chooses all users.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Binaries
  #define Binaries "..\..\target\release"
#endif

[Setup]
; Never change this: Windows recognizes updates of Rustex by it.
AppId={{A2B4EF3B-0B94-4B2F-9045-84BB04D607B4}
AppName=Rustex
AppVersion={#Version}
AppVerName=Rustex {#Version}
AppPublisher=Rustex developers
AppComments=Editor for LaTeX and Typst
DefaultDirName={autopf}\Rustex
DefaultGroupName=Rustex
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ChangesAssociations=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=Rustex-{#Version}-windows-x86_64-setup
SetupIconFile=..\..\crates\app\icon\rustex.ico
UninstallDisplayIcon={app}\rustex.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
Name: open; Description: "Open .tex and .typ files with Rustex"

[Files]
Source: "{#Binaries}\rustex.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Binaries}\rustex-node.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"

[Icons]
Name: "{autoprograms}\Rustex"; Filename: "{app}\rustex.exe"
Name: "{autodesktop}\Rustex"; Filename: "{app}\rustex.exe"; Tasks: desktopicon

[Registry]
; "Open with" for both kinds, and the default for .typ files, which nothing
; else opens.
Root: HKA; Subkey: "Software\Classes\Rustex.Document"; ValueType: string; ValueName: ""; ValueData: "LaTeX or Typst document"; Flags: uninsdeletekey; Tasks: open
Root: HKA; Subkey: "Software\Classes\Rustex.Document\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rustex.exe,0"; Tasks: open
Root: HKA; Subkey: "Software\Classes\Rustex.Document\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rustex.exe"" ""%1"""; Tasks: open
Root: HKA; Subkey: "Software\Classes\.tex\OpenWithProgids"; ValueType: string; ValueName: "Rustex.Document"; ValueData: ""; Flags: uninsdeletevalue; Tasks: open
Root: HKA; Subkey: "Software\Classes\.typ\OpenWithProgids"; ValueType: string; ValueName: "Rustex.Document"; ValueData: ""; Flags: uninsdeletevalue; Tasks: open
Root: HKA; Subkey: "Software\Classes\.typ"; ValueType: string; ValueName: ""; ValueData: "Rustex.Document"; Flags: uninsdeletevalue createvalueifdoesntexist; Tasks: open

[Run]
Filename: "{app}\rustex.exe"; Description: "{cm:LaunchProgram,Rustex}"; Flags: nowait postinstall skipifsilent
