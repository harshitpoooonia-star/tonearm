; Makes dist\Tonearm-Setup.exe. Installs for one person, so it needs no administrator.
[Setup]
AppId=Tonearm
AppName=Tonearm
AppVersion=0.5.0
AppPublisher=Tonearm
DefaultDirName={localappdata}\Programs\Tonearm
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\Tonearm.exe
WizardStyle=modern
OutputDir=..\dist
OutputBaseFilename=Tonearm-Setup

[Files]
Source: "..\dist\Tonearm.exe"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: desktopicon; Description: "Put a shortcut on the desktop"; Flags: unchecked

[Icons]
Name: "{autoprograms}\Tonearm"; Filename: "{app}\Tonearm.exe"
Name: "{autodesktop}\Tonearm"; Filename: "{app}\Tonearm.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Tonearm.exe"; Description: "Open Tonearm"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Tonearm"; ValueType: none; Flags: dontcreatekey uninsdeletevalue

[Code]
// Asks a running Tonearm to quit, so its file can be replaced or removed.
procedure Leave;
var
  H: HWND;
begin
  H := FindWindowByClassName('Tonearm');
  if H <> 0 then begin
    PostMessage(H, $111, 8, 0);
    Sleep(1500);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Leave;
  Result := '';
end;

function InitializeUninstall: Boolean;
begin
  Leave;
  Result := True;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Code: Integer;
begin
  if (Step = usPostUninstall) and not UninstallSilent then
    if MsgBox('Delete your Tonearm settings, sleeve notes, photo, listening diary, Spotify sign-in and log file too?' + #13#10#13#10 + 'If you now have Tonearm from the Microsoft Store, answer No: it goes on using them.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then begin
      RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Tonearm');
      DelTree(ExpandConstant('{localappdata}\Tonearm'), True, True, True);
      Exec(ExpandConstant('{cmd}'), '/c cmdkey /delete:"Tonearm Spotify"', '', SW_HIDE, ewWaitUntilTerminated, Code);
    end;
end;
