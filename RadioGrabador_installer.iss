; Radio Grabador - Inno Setup Script
; Requiere Inno Setup: https://jrsoftware.org/isinfo.php
;
; Instrucciones:
;   1. Ejecutar crear_release.ps1 primero (genera dist\RadioGrabador.exe)
;   2. Abrir este archivo con Inno Setup Compiler
;   3. Presionar Compile (Ctrl+F9) -> genera RadioGrabador_Setup.exe

#define AppName    "Radio Grabador"
#define AppVersion "0.1"
#define AppPublisher "Emiliano Galmarini"
#define AppExeName "RadioGrabador.exe"
#define SourceDir  "dist"

[Setup]
AppId={{B3A1F2C4-9E7D-4F6A-8B2E-1C5D3E4F7A8B}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
OutputDir=.
OutputBaseFilename=RadioGrabador_Setup_v{#AppVersion}
Compression=lzma2/ultra64
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
WizardStyle=modern
DisableProgramGroupPage=yes

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "Crear acceso directo en el escritorio"; GroupDescription: "Iconos adicionales:"; Flags: unchecked

[Files]
Source: "{#SourceDir}\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LEEME.txt";     DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}";                  Filename: "{app}\{#AppExeName}"
Name: "{group}\Desinstalar {#AppName}";      Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}";            Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Ejecutar {#AppName}"; Flags: nowait postinstall skipifsilent
