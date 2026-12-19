; A local, per-user build with a separate uninstall identity, shortcuts and native Windows integration.
[Setup]
AppId={{C6E608A9-B113-43DC-A74B-043712F6A66E}
AppName=Looker
AppVersion=0.14.4
AppVerName=Looker 0.14.4
AppPublisher=zzj62 and Arke contributors
DefaultDirName={localappdata}\Programs\Looker
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
DisableDirPage=yes
UsePreviousAppDir=no
SetupLogging=no
Compression=lzma2/fast
SolidCompression=yes
OutputBaseFilename=Looker-0.14.4-x64-Setup
UninstallDisplayIcon={app}\looker.exe
SetupIconFile=..\crates\app\assets\brand\arke.ico
AppPublisherURL=https://github.com/zzj62/Looker
InfoBeforeFile=integration.txt
WizardStyle=modern dynamic
RestartApplications=no
CloseApplications=yes
CloseApplicationsFilter=looker.exe,arke-indexd.exe

LanguageDetectionMethod=none
ShowLanguageDialog=yes
UsePreviousLanguage=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"; InfoBeforeFile: "integration-es.txt"

Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"; InfoBeforeFile: "integration-ru.txt"
Name: "zh"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"; InfoBeforeFile: "integration-zh.txt"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"; InfoBeforeFile: "integration-ja.txt"

[Files]
Source: "..\target\looker-package\looker.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\looker-package\arke-indexd.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\looker-package\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\looker-package\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\looker-package\*.md"; DestDir: "{app}"; Flags: ignoreversion

Source: "..\target\finder-profile\release\finder-profile.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall; AfterInstall: ConfigureProfile

[Icons]
Name: "{userprograms}\Looker"; Filename: "{app}\looker.exe"; WorkingDir: "{app}"; AppUserModelID: "zzj62.Looker"

[Run]
Filename: "{app}\looker.exe"; Parameters: "--from-setup --background"; Flags: nowait runasoriginaluser; Check: not ShowAfterUpdate
Filename: "{app}\looker.exe"; Parameters: "--from-setup"; Flags: nowait runasoriginaluser; Check: ShowAfterUpdate

[UninstallRun]
Filename: "{app}\looker.exe"; Parameters: "--uninstall --quiet --keep-settings"; Flags: runhidden waituntilterminated skipifdoesntexist; RunOnceId: "FinderRestoreShell"

[UninstallDelete]
Type: files; Name: "{userappdata}\Arke\finder-installed"

[Code]
function ShowAfterUpdate: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
  begin
    if CompareText(ParamStr(I), '/BACKGROUND') = 0 then
    begin
      Result := False;
      Exit;
    end;
    if CompareText(ParamStr(I), '/LAUNCH') = 0 then
      Result := True;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
  Exe: String;
begin
  Result := '';
  if RegKeyExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{7524D287-DE17-49AB-A9EE-AECFF0B0B5A7}_is1')
    or RegKeyExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{3593FF9D-559F-4CAF-98F5-21A310C846D4}_is1')
    or RegKeyExists(HKLM, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{3593FF9D-559F-4CAF-98F5-21A310C846D4}_is1') then
  begin
    Result := 'Uninstall Arke or Arke Finder first and keep your settings. Looker uses the same folder integration.';
    Exit;
  end;
  Exe := ExpandConstant('{app}\looker.exe');
  if FileExists(Exe) and not FileExists(ExpandConstant('{app}\portable')) then
    if not Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
      Result := 'Close Looker and retry.';
end;

procedure ConfigureProfile;
var
  Code: Integer;
begin
  if not Exec(ExpandConstant('{tmp}\finder-profile.exe'),
    ExpandConstant('"{app}" "{userappdata}\Arke" {language}'), '', SW_HIDE, ewWaitUntilTerminated, Code)
    or (Code <> 0) then
    RaiseException('Could not migrate Looker settings. Check the user profile and retry.');
end;
