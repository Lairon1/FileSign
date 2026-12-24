#define AppVersion "0.2.0"
[Setup]
AppId={{E28F510B-E78A-4E2F-B2C5-0C596DC5DDF4}
AppName=FileSign
AppVersion={#AppVersion}
AppPublisher=FileSign Internal
DefaultDirName={autopf}\FileSign
DefaultGroupName=FileSign
OutputDir=..\dist
OutputBaseFilename=FileSign-Setup-{#AppVersion}-x64
SetupIconFile=..\assets\filesign.ico
UninstallDisplayIcon={app}\filesign.exe
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=commandline
MinVersion=10.0.19045
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
ChangesAssociations=yes
VersionInfoVersion=0.2.0.0
LicenseFile=..\LICENSE
[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
[Files]
Source: "..\target\release\filesign.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\filesign-deploy.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\filesign.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\FileSign.msix"; DestDir: "{app}"; Flags: ignoreversion; Check: IsWin11
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\docs\*.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\docs\images\*.png"; DestDir: "{app}\docs\images"; Flags: ignoreversion
[Icons]
Name: "{group}\FileSign"; Filename: "{app}\filesign.exe"
[Registry]
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Sign"; ValueType: string; ValueName: ""; ValueData: "Подписать файл"; Flags: uninsdeletekey; Check: IsWin10
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Sign"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\filesign.ico"; Check: IsWin10
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Sign"; ValueType: string; ValueName: "AppliesTo"; ValueData: "NOT System.FileExtension:="".sig"""; Check: IsWin10
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Sign"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Single"; Check: IsWin10
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Sign\command"; ValueType: string; ValueName: ""; ValueData: """{app}\filesign.exe"" ""%1"""; Check: IsWin10
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Verify"; ValueType: string; ValueName: ""; ValueData: "Проверить подпись"; Flags: uninsdeletekey; Check: IsWin10
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Verify"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\filesign.ico"; Check: IsWin10
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Verify"; ValueType: string; ValueName: "AppliesTo"; ValueData: "System.FileExtension:="".sig"""; Check: IsWin10
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Verify"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Single"; Check: IsWin10
Root: HKA; Subkey: "Software\Classes\*\shell\FileSign.Verify\command"; ValueType: string; ValueName: ""; ValueData: """{app}\filesign.exe"" ""%1"""; Check: IsWin10
[Code]
function HasWebView2(Root: Integer): Boolean;
var Version: String;
begin
 Result := RegQueryStringValue(Root,
  'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
  'pv', Version) and (Version <> '') and (Version <> '0.0.0.0');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
 Result := '';
 if not (HasWebView2(HKLM32) or HasWebView2(HKCU)) then
  Result := 'Для окна FileSign нужен Microsoft Edge WebView2 Runtime. ' +
    'Установите компонент Evergreen с сайта Microsoft и повторите установку.' + #13#10 +
    'https://developer.microsoft.com/microsoft-edge/webview2/';
end;

function IsWin11: Boolean;
var V: TWindowsVersion;
begin GetWindowsVersionEx(V); Result := V.Build >= 22000; end;
function IsWin10: Boolean;
begin Result := not IsWin11; end;
procedure CurStepChanged(CurStep: TSetupStep);
var Code: Integer;
begin
 if (CurStep = ssPostInstall) and IsWin11 then begin
  if not Exec(ExpandConstant('{app}\filesign-deploy.exe'), 'register', '', SW_HIDE, ewWaitUntilTerminated, Code) then
   RaiseException('Не удалось запустить регистрацию меню Windows 11.');
  if Code <> 0 then
   RaiseException('Windows отклонила регистрацию расширения. Подробности в файле deploy-status.txt в папке программы. Меню Windows 11 не установлено.');
 end;
end;
function InitializeUninstall: Boolean;
var Code: Integer;
begin
 Result := True;
 if IsWin11 then begin
  if not Exec(ExpandConstant('{app}\filesign-deploy.exe'), 'remove', '', SW_HIDE, ewWaitUntilTerminated, Code) then
   Result := False
  else Result := Code = 0;
  if not Result then MsgBox('Не удалось удалить регистрацию расширения. Файлы программы сохранены. См. deploy-status.txt.', mbError, MB_OK);
 end;
end;

