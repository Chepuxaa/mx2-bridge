#define Version "2.3.10"
#define Profile "MX2 Bridge.djayMidiMapping"
#define OldProfile "MX2 Rust Loop.djayMidiMapping"
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"
#ifdef TestBuild
  #define Title "MX2 Bridge Packaging Test"
  #define RunName "MX2 Bridge Packaging Test"
  #define Helper "DjaySettings-Test.exe"
  #define Defines "/define:TESTBUILD "
#else
  #define Title "MX2 Bridge"
  #define RunName "MX2 Bridge"
  #define Helper "DjaySettings.exe"
  #define Defines ""
#endif
#define Csc GetEnv("WINDIR") + "\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
#if Exec(Csc, "/nologo /target:winexe /optimize+ " + Defines + "/out:..\target\release\" + Helper + " DjaySettings.cs", SourcePath, 1, SW_HIDE) != 0
  #error Could not compile DjaySettings.cs
#endif

[Setup]
AppId={#Title}
AppName={#Title}
AppVersion={#Version}
AppPublisher=MX2 Bridge
VersionInfoVersion={#Version}
VersionInfoDescription=MX2 Bridge for djay Pro
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
DefaultDirName={localappdata}\Programs\{#Title}
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=no
UsePreviousAppDir=no
UsePreviousLanguage=no
UsePreviousTasks=no
WizardStyle=modern dynamic
SetupIconFile=mx2.ico
WizardSmallImageFile=icon.png
AppPublisherURL=https://github.com/Chepuxaa/mx2-bridge
AppSupportURL=https://github.com/Chepuxaa/mx2-bridge/issues
AppUpdatesURL=https://github.com/Chepuxaa/mx2-bridge/releases
UninstallDisplayIcon={app}\mx2.ico
OutputDir=..\target\installer
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
CloseApplicationsFilter=MX2-Bridge.exe
RestartApplications=no
SetupLogging=no
#ifdef TestBuild
OutputBaseFilename=MX2-Test
#else
OutputBaseFilename=MX2-Bridge-Setup
#endif
[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Messages]
ReadyLabel1=Установщик добавит мост в автозапуск Windows и установит MIDI-профиль MX2 Bridge. Перед изменением выбранных настроек djay сохранится резервная копия.
FinishedLabel=Мост запускается в трее. Подключи MX2 в режиме Native и открой djay Pro. Для порта MX2 Bridge выбери профиль MX2 Bridge.%n%nПроверить аудиовыходы можно в Settings → Audio Devices, передачу OSC — в Settings → Advanced.

[Tasks]
Name: "asio"; Description: "ASIO Traktor MX2 — мастер 1–2, наушники 3–4"; GroupDescription: "Настроить djay Pro для MX2 (закрой djay перед установкой)"; Flags: unchecked
Name: "osc"; Description: "Включить OSC для индикаторов и таймера — 127.0.0.1, порт 10000"; GroupDescription: "Настроить djay Pro для MX2 (закрой djay перед установкой)"; Flags: unchecked

[Files]
Source: "..\target\release\{#Helper}"; Flags: dontcopy
Source: "..\target\release\mx2-bridge.exe"; DestDir: "{app}"; DestName: "MX2-Bridge.exe"; Flags: ignoreversion
Source: "mx2.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\docs\Guide.ru.md"; DestDir: "{app}"; DestName: "README.md"; Flags: ignoreversion
Source: "startup-ms.txt"; DestDir: "{app}"; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\{#Profile}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\{#Profile}"; DestDir: "{code:ProfileDir}"; Flags: onlyifdoesntexist uninsneveruninstall

[Registry]
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "{#RunName}"; ValueData: """{app}\MX2-Bridge.exe"" --background"; Flags: uninsdeletevalue

[Icons]
Name: "{userprograms}\{#Title}"; Filename: "{app}\MX2-Bridge.exe"; IconFilename: "{app}\mx2.ico"; WorkingDir: "{app}"

#ifndef TestBuild
[Run]
Filename: "{app}\MX2-Bridge.exe"; Parameters: "--background"; WorkingDir: "{app}"; Flags: nowait runhidden skipifsilent
#endif

[Code]
function ConfigureDjay(Mode: String): Integer;
var
  Args, Tool, Working: String;
  Code: Integer;
begin
  Result := 0;
  if not (WizardIsTaskSelected('asio') or WizardIsTaskSelected('osc')) then Exit;
  if WizardIsTaskSelected('asio') then Args := 'asio ' else Args := '- ';
  if WizardIsTaskSelected('osc') then Args := Args + 'osc ' else Args := Args + '- ';
  Result := 15;
  Tool := ExpandConstant('{tmp}\{#Helper}');
  Working := ExpandConstant('{tmp}');
#ifdef TestBuild
  Working := ExpandConstant('{app}');
#else
  if FindWindowByWindowName('djay Pro') <> 0 then
  begin
    Result := 11;
    Exit;
  end;
#endif
  if not FileExists(Tool) then ExtractTemporaryFile('{#Helper}');
  if Exec(Tool, Args + Mode, Working, SW_HIDE, ewWaitUntilTerminated, Code) then
    Result := Code;
  Log('MX2 djay settings ' + Mode + ' result ' + IntToStr(Result));
end;

function SettingsError(Code: Integer): String;
begin
  case Code of
    11: Result := 'Закрой djay Pro. Во время настройки приложение должно быть закрыто.';
    12: Result := 'Открой и закрой djay Pro один раз, чтобы он создал файл настроек.';
    13: Result := 'Не найден 64-разрядный драйвер Traktor MX2 ASIO. Установи драйвер Native Instruments или сними отметку ASIO.';
    14: Result := 'Неизвестный формат настроек djay. Настрой звук и OSC вручную.';
  else
    Result := 'Не удалось настроить djay. Проверь доступ к его настройкам.';
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if CurStep <> ssPostInstall then Exit;
  Code := ConfigureDjay('apply');
  if (Code <> 0) and (Code <> 2) then
    SuppressibleMsgBox('Мост установлен, но настройки djay не применены. ' + SettingsError(Code), mbError, MB_OK, IDOK);
end;

function ProfileDir(Param: String): String;
var
  Music: String;
begin
#ifdef TestBuild
  Music := ExpandConstant('{app}\Music');
#else
  Music := GetShellFolderByCSIDL($000d, False);
  if Music = '' then
    Music := ExpandConstant('{userprofile}\Music');
#endif
  Result := AddBackslash(Music) + 'djay\MIDI Mappings';
end;

function UpdateEndpoint(Path: String): String;
var
  Raw, Encoded, CheckData: AnsiString;
  Xml, Backup, Stage: String;
  N: Integer;
begin
  Result := '';
  if not FileExists(Path) then Exit;
  Result := 'Не удалось прочитать профиль MX2 Bridge. Проверь доступ к папке MIDI Mappings.';
  if not LoadStringFromFile(Path, Raw) then Exit;
  Xml := UTF8Decode(Raw);
  { Only touch our original endpoint and editor fields. Preserve mappings and UUID. }
  if Pos('<key>endpointName</key><string>MX2 Rust</string>', Xml) = 0 then
  begin
    Result := '';
    Exit;
  end;
#ifndef TestBuild
  if FindWindowByWindowName('djay Pro') <> 0 then
  begin
    Result := 'Закрой djay Pro для смены имени MIDI-порта и повтори установку.';
    Exit;
  end;
#endif
  Result := 'Не удалось обновить привязку профиля MX2 Bridge. Проверь доступ к папке MIDI Mappings.';
  if UTF8Encode(Xml) <> Raw then Exit;
  StringChangeEx(Xml, '<key>endpointName</key><string>MX2 Rust</string>',
    '<key>endpointName</key><string>MX2 Bridge</string>', True);
  StringChangeEx(Xml, '<key>editor</key><string>MX2 Rust</string>',
    '<key>editor</key><string>MX2 Bridge</string>', True);
  Encoded := UTF8Encode(Xml);
  Backup := Path + '.bak';
  N := 0;
  while FileExists(Backup) or FileExists(Backup + '.tmp') do
  begin
    N := N + 1;
    Backup := Path + '.' + IntToStr(N) + '.bak';
  end;
  Stage := Backup + '.tmp';
  if not SaveStringToFile(Stage, Encoded, False) then Exit;
  if not LoadStringFromFile(Stage, CheckData) or (CheckData <> Encoded) then Exit;
  if not RenameFile(Path, Backup) then Exit;
  if not RenameFile(Stage, Path) then
  begin
    if not RenameFile(Backup, Path) then
      Result := 'Исходный профиль сохранён в файле ' + Backup;
    Exit;
  end;
  Log('Updated MIDI endpoint to MX2 Bridge. Backup: ' + Backup);
  Result := '';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  OldPath, NewPath: String;
  Code: Integer;
begin
  Result := '';
  Code := ConfigureDjay('check');
  if (Code <> 0) and (Code <> 1) then
  begin
    Result := SettingsError(Code) + ' Можно вернуться назад и снять отметки автонастройки.';
    Exit;
  end;
  OldPath := AddBackslash(ProfileDir('')) + '{#OldProfile}';
  NewPath := AddBackslash(ProfileDir('')) + '{#Profile}';
#ifndef TestBuild
  if (FindWindowByWindowName('djay Pro') <> 0) and (not FileExists(NewPath)) then
  begin
    Result := 'Закрой djay Pro, чтобы он прочитал профиль при следующем запуске. Затем повтори установку.';
    Exit;
  end;
#endif
  { Keep the user's UUID, control assignments and edits, including on reinstall. }
  if FileExists(OldPath) and (not FileExists(NewPath)) then
  begin
    if not RenameFile(OldPath, NewPath) then
    begin
      Result := 'Не удалось переименовать профиль в MX2 Bridge. Проверь доступ к папке MIDI Mappings.';
      Exit;
    end;
    Log('Renamed the existing djay profile to MX2 Bridge.');
  end;
  Result := UpdateEndpoint(NewPath);
  if Result <> '' then Exit;
  { Only migrate the unmodified copy shipped with 2.3.4 in the program folder. }
  OldPath := ExpandConstant('{app}\{#OldProfile}');
  NewPath := ExpandConstant('{app}\{#Profile}');
  if FileExists(OldPath) and (not FileExists(NewPath)) then
    if CompareText(GetSHA256OfFile(OldPath), '5D9E2DCA5AF28D91B1141686B12E2DD701CE317F5806DCCA4811D0246FD46AD1') = 0 then
      if not RenameFile(OldPath, NewPath) then
        Log('Skipped migration of the old application copy.');
end;
