; Dannex Download Manager's Windows installer (Inno Setup 6). Built by tools/installer/build.ps1,
; which passes /DAppVersion=... and, when a certificate is set up, /DSign with /Smdmsign=...
;
; Install for the current user (no administrator rights, %LOCALAPPDATA%\Programs) or for
; everyone (Program Files); the wizard asks. Tasks: browser integration (native messaging host
; for Chrome, Edge, Brave and Firefox), .torrent files and magnet links, Dannex Player, start with
; Windows, a desktop shortcut. A running DDM is closed first, in every mode and silently: it saves
; its list and quits (ExitRunningApp below), so no "close the applications" page or question
; comes. The video helpers (yt-dlp, ffmpeg; Dannex Player's mpv when that box is ticked) come
; inside the setup, in {app}\helpers (crates/tools/src/shipped.rs; build.ps1 gets and checks them
; with the built program's --ship-helpers): a video works from the first click, offline too, with
; no other site to depend on (the owner's decision, 2026-12-08). Once the files are in, the
; installed program's --install-helpers (--player) keeps the player choice and gets anything still
; missing (nothing, normally) under one generic line, "Finishing installation...", with a progress
; bar. They are never named or explained (the owner's wish). /DUpdateOnly builds the smaller
; "update" program DDM's Update now takes: the same programs without the helpers, which an update
; keeps. The Finished page can open DDM's "Add Dannex Download Manager to your browser" window
; (the extension is in the Chrome Web Store).
; Uninstalling asks whether to keep the download list and settings; removing them also removes
; DDM's sign-ins from Windows Credential Manager (dannexdownloadmanager --forget-sign-ins).
;
; The wizard speaks plainly (the owner's wish, 2026-11-27): what is installed, the few choices,
; done. No Ready page, no free-space line, no file names while copying; [Code] trims Inno's own
; texts where they say more than a person needs.
;
; A test build (tools/installer/test-setup.ps1 makes and runs it): /DTestBuild=<folder> gives the
; setup its own AppId, name, folders, registry names, browser host name and data folder, all
; under or named for that test, so installing and removing it never touches an installed DDM, its
; data or its settings. The release build is the #else branch, unchanged by it.

#ifndef AppVersion
  #define AppVersion "0.5.2"
#endif
#define AppExe "dannexdownloadmanager.exe"
#define HostExe "dannexdownloadmanager-nmhost.exe"
#define Root "..\.."
; The release programs: cargo's target folder (build.ps1 passes /DBin= when CARGO_TARGET_DIR
; puts it elsewhere).
#ifndef Bin
  #define Bin Root + "\target\release"
#endif
; The helpers shipped with DDM: the folder build.ps1 filled (/DHelpers=).
#ifndef Helpers
  #define Helpers Root + "\target\ship-helpers"
#endif
; A test build may come without them (test-setup.ps1); a release's build.ps1 checks they're there.
; (No #else here: the first one in this file is the test build's, which the app's tests read.)
#ifdef TestBuild
  #define HelpersFlag "skipifsourcedoesntexist"
#endif
#ifndef HelpersFlag
  #define HelpersFlag ""
#endif

#ifdef TestBuild
  ; Every name a test build writes, its own (test-setup.ps1 checks the real ones stay as they
  ; were). The programs read the matching test settings from the environment ([Code]
  ; TestEnvironment): MDM_OFFSCREEN copies never write the user's startup entry, associations or
  ; installer language, and DDM_DATA_DIR keeps the list and the helpers in the test's folder.
  #ifndef TestName
    #define TestName "Dannex Download Manager Setup Test"
  #endif
  #define AppName TestName
  #define AppIdValue "{{8E0D5A51-3C1B-4B8E-9F60-2D5B0C7A9E14}"
  #define DataDir TestBuild + "\data"
  #define ProgramsDir TestBuild + "\programs"
  #define DesktopDir TestBuild + "\desktop"
  #define RegKey "Software\DannexDownloadManagerTestSetup"
  #define RunValue "DannexDownloadManagerTestSetup"
  #define TorrentClass "DannexDownloadManagerTestSetup.torrent"
  #define TorrentExt ".ddmtestsetuptorrent"
  #define MagnetClass "ddmtestsetupmagnet"
  #define TorrentProgId "DannexDownloadManagerTestSetup.Torrent"
  #define MagnetProgId "DannexDownloadManagerTestSetup.Magnet"
  #define Ed2kProgId "DannexDownloadManagerTestSetup.Ed2k"
  #define Ed2kClass "ddmtestsetuped2k"
  #define TorrentCaps "Software\DannexDownloadManagerTestSetup\Torrents"
  #define TorrentAppName "Dannex Download Manager Setup Test"
  #define HostName "com.dannexdownloadmanager.testsetup"
  #define RunningMutex "DannexDownloadManagerTestSetup.Running"
  #define AliasShort "ddmtestsetup.exe"
  #define AliasLong "dannextestsetup.exe"
#else
  #define AppName "Dannex Download Manager"
  ; Windows' names for DDM (App Paths): "ddm" and "dannex" typed in Start, Run (Win+R) or a
  ; terminal open it, as "idm" finds IDM by its program's name (IDMan.exe).
  #define AliasShort "ddm.exe"
  #define AliasLong "dannex.exe"
  ; Never change AppId: upgrades and the uninstaller find the installation by it. Dannex has its
  ; own (not Mister Download Manager's), so the two install side by side.
  #define AppIdValue "{{CF4A5FBF-E3D1-463D-9E89-4E26D222BC75}"
  #define DataDir "{userappdata}\dannexdownloadmanager"
  #define ProgramsDir "{autoprograms}"
  #define DesktopDir "{autodesktop}"
  #define RegKey "Software\DannexDownloadManager"
  ; The Run value Options -> "Launch on startup" writes and reads (win32.rs run_value).
  #define RunValue "DannexDownloadManager"
  #define TorrentClass "DannexDownloadManager.torrent"
  #define TorrentExt ".torrent"
  #define MagnetClass "magnet"
  ; DDM's classes and its place in Default apps for torrents (win32/torrent_assoc.rs writes the
  ; same for the user when Torrent settings ask).
  #define TorrentProgId "DannexDownloadManager.Torrent"
  #define MagnetProgId "DannexDownloadManager.Magnet"
  ; eD2k links' class and protocol (win32/ed2k_assoc.rs writes them for the user when Options ->
  ; eD2k asks; DDM's place in Default apps is the torrents' one).
  #define Ed2kProgId "DannexDownloadManager.Ed2k"
  #define Ed2kClass "ed2k"
  #define TorrentCaps "Software\DannexDownloadManager\Torrents"
  #define TorrentAppName "Dannex Download Manager"
  #define HostName "com.dannexdownloadmanager.host"
  ; Held while DDM runs (win32.rs mark_running): the fallback when Windows can't list programs.
  #define RunningMutex "DannexDownloadManager.Running"
#endif
; Light, dark, or as Windows is (a test build's screenshots force one: /DWizardMode=dark).
#ifndef WizardMode
  #define WizardMode "dynamic"
#endif

[Setup]
AppId={#AppIdValue}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Dannex Download Manager contributors
AppPublisherURL=https://github.com/Riskraptor/dannexdownloadmanager
AppSupportURL=https://github.com/Riskraptor/dannexdownloadmanager/issues
AppUpdatesURL=https://github.com/Riskraptor/dannexdownloadmanager/releases
AppCopyright=Copyright (C) 2026 Riskraptor and contributors
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
; The Run entry is the installing user's, also when installing for everyone.
UsedUserAreasWarning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; The choices page goes straight to Install: the Ready page only repeated them.
DisableReadyPage=yes
#if Ver >= EncodeVer(6, 6, 0)
; The wizard follows Windows' light or dark mode, with Dannex's own panels: the night sky and its
; comet beside the Welcome and Finished pages, the icon in the header. One of each per screen
; scale from 100 to 250%, Setup picks the nearest (tools/icon/build_icon.py draws them). No
; words in them: the wizard's text is translated.
WizardStyle=modern {#WizardMode}
; The Welcome page (off by default since Inno Setup 6) shows the panel first.
DisableWelcomePage=no
WizardImageFile={#Root}\tools\installer\wizard\side-*.png
WizardSmallImageFile={#Root}\tools\installer\wizard\small-*.png
#else
; Inno Setup before 6.6: no dark mode, nor these panels' sizes; its own pictures.
WizardStyle=modern
#endif
SetupIconFile={#Root}\crates\app\assets\icons\app\mdm.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
OutputDir={#Root}\target\dist
#ifdef UpdateOnly
OutputBaseFilename=DannexDownloadManager-{#AppVersion}-update
#else
OutputBaseFilename=DannexDownloadManager-{#AppVersion}-setup
#endif
#ifdef TestBuild
; A test build is made for one run: quick to make.
Compression=lzma2/fast
#else
; A 64 MB dictionary (#25): an 8 MB one (lzma2/max) only finds what repeats close by in the
; solid archive. A few MB smaller; building needs about 750 MB of memory, installing 64 MB.
Compression=lzma2/ultra64
#endif
SolidCompression=yes
ChangesAssociations=yes
; A running DDM is closed by [Code] before Setup looks for files in use (ExitRunningApp);
; AppMutex isn't used because it would refuse to start before that. Restart Manager is the
; fallback for anything else holding the files (a browser running the host).
CloseApplications=yes
VersionInfoVersion={#AppVersion}
VersionInfoCompany=Dannex Download Manager contributors
VersionInfoDescription={#AppName} setup
VersionInfoProductName={#AppName}
#ifdef Sign
SignTool=mdmsign
SignedUninstaller=yes
  #define SignFlag "signonce"
#else
  #define SignFlag ""
#endif

; Every interface language (i18n/languages.tsv): tools/installer/languages.py writes the list and
; the translations of the messages below. The wizard starts in Windows' display language.
#include "languages.iss"

[CustomMessages]
lang_en.TaskBrowser=Set up &browser integration (Chrome, Edge, Brave, Firefox)
lang_en.TaskTorrents=Open .&torrent files and magnet links with DDM
lang_en.TaskPlayer=Install Dannex &Player to watch videos as they download
lang_en.TaskStartup=Start DDM when &Windows starts
lang_en.ChoicesTitle=A few choices
lang_en.ChoicesDesc={#AppName} can set these up for you.
lang_en.ToolsLater=Some parts will finish setting up the next time you're online.
lang_en.Launch=Start {#AppName}
lang_en.AddExtension=Add {#AppName} to my &browser
lang_en.KeepData=Also delete your download list and settings?%n%nYour downloaded files are not touched either way.

[Tasks]
Name: "browser"; Description: "{cm:TaskBrowser}"
Name: "torrents"; Description: "{cm:TaskTorrents}"
Name: "player"; Description: "{cm:TaskPlayer}"
Name: "startup"; Description: "{cm:TaskStartup}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
; The program itself comes last, below: a setup the power going cuts off leaves the old DDM, which
; says the update didn't install and offers it again (crates/app/src/update/restart.rs).
Source: "{#Bin}\{#HostExe}"; DestDir: "{app}"; Flags: ignoreversion {#SignFlag}
Source: "{#Bin}\dannexdownloadmanager-cli.exe"; DestDir: "{app}"; Flags: ignoreversion {#SignFlag}
Source: "{#Bin}\dannexdownloadmanager-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion {#SignFlag}
; The extension for a browser that can't use its store ("Load unpacked"), and Firefox's add-on
; file until addons.mozilla.org lists it; Chrome, Edge, Brave, Opera and Vivaldi take it from the
; Chrome Web Store.
Source: "{#Root}\target\extension\chromium\*"; DestDir: "{app}\extension\chromium"; Flags: ignoreversion recursesubdirs
Source: "{#Root}\target\extension\ddm-firefox.xpi"; DestDir: "{app}\extension"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Root}\ATTRIBUTION.md"; DestDir: "{app}"; DestName: "ATTRIBUTION.txt"; Flags: ignoreversion
#ifndef UpdateOnly
; The helpers, never signed with DDM's certificate (their makers' programs, as published). The
; player only when its box is ticked.
Source: "{#Helpers}\yt-dlp\*"; DestDir: "{app}\helpers\yt-dlp"; Flags: ignoreversion recursesubdirs {#HelpersFlag}
Source: "{#Helpers}\ffmpeg\*"; DestDir: "{app}\helpers\ffmpeg"; Flags: ignoreversion recursesubdirs {#HelpersFlag}
Source: "{#Helpers}\mpv\*"; DestDir: "{app}\helpers\mpv"; Flags: ignoreversion recursesubdirs {#HelpersFlag}; Tasks: player
#endif
Source: "{#Bin}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion {#SignFlag}

[InstallDelete]
#ifndef UpdateOnly
; The helpers an earlier setup shipped: this one's replace them (an older version's folders would
; stay beside the new ones).
Type: filesandordirs; Name: "{app}\helpers"
#endif
; Firefox's add-on file under its former name (Dannex up to 0.6.5): today's is ddm-firefox.xpi.
Type: files; Name: "{app}\extension\mdm-firefox.xpi"

[Icons]
; Its description starts with DDM, the short name people search it by.
Name: "{#ProgramsDir}\{#AppName}"; Filename: "{app}\{#AppExe}"; Comment: "DDM: downloads, torrents and videos"
Name: "{#DesktopDir}\{#AppName}"; Filename: "{app}\{#AppExe}"; Comment: "DDM: downloads, torrents and videos"; Tasks: desktopicon

[Registry]
; App Paths: "ddm" and "dannex" open DDM from Start, Run and terminals (AliasShort, above).
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AliasShort}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AliasShort}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AliasLong}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AliasLong}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"
; The language chosen in the wizard ({language}: "lang_" + a languages.tsv code with "_" for "-",
; see languages.py inno_name). The app
; takes it on its first start, when it has no language setting yet (settings.rs), then deletes it.
Root: HKCU; Subkey: "{#RegKey}"; ValueType: string; ValueName: "InstallLanguage"; ValueData: "{language}"; Flags: uninsdeletevalue uninsdeletekeyifempty
; Start with Windows: the same value Options -> "Launch on startup" writes and reads, with the
; argument that starts DDM in the notification area (#226; win32.rs startup_command).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#RunValue}"; ValueData: """{app}\{#AppExe}"" /startup"; Flags: uninsdeletevalue; Tasks: startup
; .torrent files and magnet links (HKA: the user's or everyone's classes, as installed).
Root: HKA; Subkey: "Software\Classes\{#TorrentClass}"; ValueType: string; ValueName: ""; ValueData: "Torrent file"; Flags: uninsdeletekey; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#TorrentClass}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#TorrentClass}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#TorrentExt}"; ValueType: string; ValueName: ""; ValueData: "{#TorrentClass}"; Flags: uninsdeletekeyifempty; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#TorrentExt}\OpenWithProgids"; ValueType: string; ValueName: "{#TorrentClass}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#MagnetClass}"; ValueType: string; ValueName: ""; ValueData: "URL:Magnet link"; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#MagnetClass}"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#MagnetClass}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#MagnetClass}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: torrents
; DDM in Default apps for both (where another app was chosen in Windows' settings, the person
; picks DDM there: Windows lets no program change that choice).
Root: HKA; Subkey: "Software\Classes\{#MagnetProgId}"; ValueType: string; ValueName: ""; ValueData: "URL:Magnet link"; Flags: uninsdeletekey; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#MagnetProgId}"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#MagnetProgId}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Tasks: torrents
Root: HKA; Subkey: "Software\Classes\{#MagnetProgId}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: torrents
Root: HKA; Subkey: "{#TorrentCaps}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#TorrentAppName}"; Flags: uninsdeletekey; Tasks: torrents
Root: HKA; Subkey: "{#TorrentCaps}\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Downloads torrents and magnet links"; Tasks: torrents
Root: HKA; Subkey: "{#TorrentCaps}\Capabilities\FileAssociations"; ValueType: string; ValueName: "{#TorrentExt}"; ValueData: "{#TorrentClass}"; Tasks: torrents
Root: HKA; Subkey: "{#TorrentCaps}\Capabilities\URLAssociations"; ValueType: string; ValueName: "{#MagnetClass}"; ValueData: "{#MagnetProgId}"; Tasks: torrents
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#TorrentAppName}"; ValueData: "{#TorrentCaps}\Capabilities"; Flags: uninsdeletevalue; Tasks: torrents
; What Torrent settings write for the user (win32/torrent_assoc.rs): removed with the program,
; never created here.
Root: HKCU; Subkey: "Software\Classes\{#TorrentProgId}"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#MagnetProgId}"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#TorrentExt}\OpenWithProgids"; ValueType: none; ValueName: "{#TorrentProgId}"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "{#TorrentCaps}"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: none; ValueName: "{#TorrentAppName}"; Flags: dontcreatekey uninsdeletevalue
; What Options -> eD2k writes for the user (win32/ed2k_assoc.rs; its Default apps entry is in
; TorrentCaps, above): removed with the program, never created here.
Root: HKCU; Subkey: "Software\Classes\{#Ed2kProgId}"; Flags: dontcreatekey uninsdeletekey
; The Dannex Player as a video and music player (Tasks -> Make Dannex Player the default player,
; win32/open_with.rs writes these for the user): removed with the program, never created here.
Root: HKCU; Subkey: "Software\Classes\DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\DannexDownloadManager\Player"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: none; ValueName: "Dannex Player"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.flv\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.mts\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.3gp\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.ogv\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.mp3\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.m4a\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.aac\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.flac\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.ogg\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.oga\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.opus\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.wav\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.wma\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.mka\OpenWithProgids"; ValueType: none; ValueName: "DannexDownloadManager.Media"; Flags: dontcreatekey uninsdeletevalue

[Run]
; A test build of programs that don't take the test's host name (an older release's, for the
; upgrade test: /DOldPrograms) registers nothing: they would register the user's.
#ifndef OldPrograms
Filename: "{app}\{#HostExe}"; Parameters: "--register"; Flags: runhidden; Tasks: browser; Check: not IsAdminInstallMode
Filename: "{app}\{#HostExe}"; Parameters: "--register --all-users"; Flags: runhidden; Tasks: browser; Check: IsAdminInstallMode
#endif
Filename: "{app}\{#AppExe}"; Description: "{cm:Launch}"; Flags: nowait postinstall skipifsilent
; DDM's "Add Dannex Download Manager to your browser" window (the Chrome Web Store's page in each
; browser it finds), until a browser's extension has reached DDM.
Filename: "{app}\{#AppExe}"; Parameters: "/show extension"; Description: "{cm:AddExtension}"; Flags: nowait postinstall skipifsilent; Tasks: browser; Check: ExtensionMissing
; Update now in DDM runs this setup silently with /relaunch=1: DDM starts again once installed,
; as the user (not as the administrator an all-users update asked for).
Filename: "{app}\{#AppExe}"; Parameters: "/updated"; Flags: nowait runasoriginaluser; Check: Relaunch

[UninstallRun]
#ifndef OldPrograms
Filename: "{app}\{#HostExe}"; Parameters: "--unregister"; Flags: runhidden; RunOnceId: "UnregisterUser"; Check: not IsAdminInstallMode
Filename: "{app}\{#HostExe}"; Parameters: "--unregister --all-users"; Flags: runhidden; RunOnceId: "UnregisterAll"; Check: IsAdminInstallMode
#endif

[UninstallDelete]
Type: files; Name: "{app}\{#HostName}*.json"

[Code]
const
  RunningMutex = '{#RunningMutex}';
  { How long a running DDM is given to save its list and quit (it stops its downloads where
    they can resume, its torrents too). It takes a second or two. }
  ExitWait = 60000;

{ /relaunch=1 on the command line (DDM's Update now): start DDM again after installing. }
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;

{ No browser's extension has reached DDM yet (the native host writes this file once one has). }
function ExtensionMissing: Boolean;
begin
  Result := not FileExists(ExpandConstant('{#DataDir}\extension-seen'));
end;

#ifdef TestBuild
function SetEnvironmentVariable(Name, Value: String): BOOL;
  external 'SetEnvironmentVariableW@kernel32.dll stdcall';

{ The test build's programs (every one this setup or its uninstaller starts inherits these):
  off the screens and out of the user's settings, with the test's data folder, keychain entries,
  startup value, language key and browser host name. }
procedure TestEnvironment;
begin
  SetEnvironmentVariable('DDM_DATA_DIR', '{#DataDir}');
  SetEnvironmentVariable('MDM_OFFSCREEN', '1');
  SetEnvironmentVariable('MDM_KEYCHAIN_SERVICE', 'DDM-test-setup');
  SetEnvironmentVariable('MDM_TEST_RUN_VALUE', '{#RunValue}');
  SetEnvironmentVariable('MDM_TEST_INSTALL_KEY', '{#RegKey}');
  SetEnvironmentVariable('MDM_TEST_HOST_NAME', '{#HostName}');
end;

function InitializeSetup: Boolean;
begin
  TestEnvironment;
  Result := True;
end;
#endif

{ ---- A running DDM, closed before the files are replaced or removed -------------------------- }

function GetCurrentProcessId: Cardinal;
  external 'GetCurrentProcessId@kernel32.dll stdcall';
function ProcessIdToSessionId(Pid: Cardinal; var Session: Cardinal): BOOL;
  external 'ProcessIdToSessionId@kernel32.dll stdcall';

{ How many programs run from Exe in this Windows session: DDM and its crash monitor, which runs
  the same program. -1 when Windows can't say (its process list, WMI, unavailable). DDM run by
  another user, in another session, isn't counted: Restart Manager deals with that. }
function RunningFrom(const Exe: String): Integer;
var
  Wmi, Found, P: Variant;
  I: Integer;
  Session: Cardinal;
begin
  Result := -1;
  if not ProcessIdToSessionId(GetCurrentProcessId, Session) then
    Session := $FFFFFFFF;
  try
    Wmi := CreateOleObject('WbemScripting.SWbemLocator');
    Wmi := Wmi.ConnectServer('.', 'root\CIMV2');
    Found := Wmi.ExecQuery('SELECT ExecutablePath, SessionId FROM Win32_Process WHERE Name = ''{#AppExe}''');
    Result := 0;
    for I := 0 to Found.Count - 1 do
    begin
      P := Found.ItemIndex(I);
      if not VarIsNull(P.ExecutablePath) and (CompareText(P.ExecutablePath, Exe) = 0) and
        ((Session = $FFFFFFFF) or (P.SessionId = Session)) then
        Result := Result + 1;
    end;
  except
    Result := -1;
    Log('Running programs: Windows could not list them: ' + GetExceptionMessage);
  end;
end;

function DDMRunning(const Exe: String): Boolean;
var
  N: Integer;
begin
  N := RunningFrom(Exe);
  if N < 0 then
    Result := CheckForMutexes(RunningMutex)
  else
    Result := N > 0;
end;

{ Ask the DDM running from Exe to save its list and quit, and wait until it and its crash
  monitor have (up to ExitWait), animating Page meanwhile when there is one. Its own /exit
  reaches it by its exit event, then by its command channel (a DDM up to 2.0.1 knows only that
  one), and returns once it has quit; for everyone (IsAdminInstallMode) it runs as the user who
  started Setup, whose DDM it is. Returns whether nothing runs from Exe any more. }
function ExitRunningApp(const Exe: String; AsUser: Boolean; Page: TOutputMarqueeProgressWizardPage): Boolean;
var
  Code, Waited: Integer;
  Asked: Boolean;
begin
  Result := not DDMRunning(Exe);
  if Result then
    Exit;
  Log('Dannex Download Manager is running: asking it to save and quit');
  Asked := False;
  if FileExists(Exe) then
  begin
    if AsUser then
      Asked := ExecAsOriginalUser(Exe, '/exit', '', SW_HIDE, ewWaitUntilTerminated, Code)
    else
      Asked := Exec(Exe, '/exit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
  if not Asked then
    Log('Dannex Download Manager: /exit could not be run');
  Waited := 0;
  while DDMRunning(Exe) and (Waited < ExitWait) do
  begin
    if Page <> nil then
      Page.Animate;
    Sleep(100);
    Waited := Waited + 100;
  end;
  Result := not DDMRunning(Exe);
  if Result then
    Log('Dannex Download Manager has quit')
  else
    Log('Dannex Download Manager is still running: Restart Manager takes over');
end;

var
  { Shown while a running DDM closes: "Closing applications..." (Inno's own, translated). }
  ClosingPage: TOutputMarqueeProgressWizardPage;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Exe: String;
begin
  Result := '';
  Exe := ExpandConstant('{app}\{#AppExe}');
  if not DDMRunning(Exe) then
    Exit;
  ClosingPage.SetText(SetupMessage(msgStatusClosingApplications), '');
  ClosingPage.Show;
  try
    ExitRunningApp(Exe, IsAdminInstallMode, ClosingPage);
  finally
    ClosingPage.Hide;
  end;
end;

{ ---- The video helpers, got as the setup installs (crates/app/src/autohelpers.rs) ------------ }

var
  { They couldn't all be got now: the Finished page says DDM gets them itself. }
  ToolsLater: Boolean;

{ One line of the program's --install-helpers output: "get <name> <k> <n>", "progress <0-1000>",
  "ready <name> <version>", "failed <name> <why>" (autohelpers.rs, Line). Only the bar shows it:
  the line above it stays generic, and the names go to the setup's log. }
procedure HelperLine(const S: String; const Error, FirstLine: Boolean);
begin
  if Copy(S, 1, 9) = 'progress ' then
    WizardForm.ProgressGauge.Position := StrToIntDef(Trim(Copy(S, 10, 8)), WizardForm.ProgressGauge.Position)
  else
  begin
    Log('The video helpers: ' + S);
    if Copy(S, 1, 7) = 'failed ' then
      ToolsLater := True;
  end;
end;

{ After the files: the installed program keeps the player choice (--player) and gets whatever of
  yt-dlp, ffmpeg and Dannex Player is still missing (the helpers come inside the setup: nothing,
  normally; the update program on a copy without them) into the user's data folder and checks
  them (yt-dlp's signed checksum list, ffmpeg's published checksums), while the bar shows how far
  it is, under Inno's own "Finishing installation..." (no names, no explanation). Installed for everyone, the setup runs
  as an administrator: the program then runs as the user who started the setup (their data
  folder), and the bar only moves. A silent setup (DDM's own Update now) leaves anything missing
  to DDM, which gets it in the background. }
procedure GetVideoTools;
var
  Exe, Params: String;
  Code: Integer;
  Ran: Boolean;
begin
  if WizardSilent then
    Exit;
  Exe := ExpandConstant('{app}\{#AppExe}');
  Params := '--install-helpers';
  if WizardIsTaskSelected('player') then
    Params := Params + ' --player';
  WizardForm.StatusLabel.Caption := SetupMessage(msgStatusRunProgram);
  WizardForm.FilenameLabel.Caption := '';
  WizardForm.ProgressGauge.Min := 0;
  WizardForm.ProgressGauge.Max := 1000;
  WizardForm.ProgressGauge.Position := 0;
  Code := -1;
  Log('The video helpers: ' + Params);
  if IsAdminInstallMode then
  begin
    WizardForm.ProgressGauge.Style := npbstMarquee;
    Ran := ExecAsOriginalUser(Exe, Params, '', SW_HIDE, ewWaitUntilTerminated, Code);
    WizardForm.ProgressGauge.Style := npbstNormal;
  end
  else
  begin
    try
      Ran := ExecAndLogOutput(Exe, Params, '', SW_HIDE, ewWaitUntilTerminated, Code, @HelperLine);
    except
      Ran := False;
      Log('The video helpers: ' + GetExceptionMessage);
    end;
  end;
  if not Ran or (Code <> 0) then
    ToolsLater := True;
  Log(Format('The video helpers: exit code %d', [Code]));
  WizardForm.ProgressGauge.Position := WizardForm.ProgressGauge.Max;
  WizardForm.FilenameLabel.Caption := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    GetVideoTools;
end;

{ ---- Plain words: Inno's own texts trimmed to what a person needs ---------------------------- }

procedure InitializeWizard;
var
  S: String;
  P: Integer;
begin
  { "This will install ... on your computer." alone, without "close all other applications"
    (the setup closes DDM itself): the message's first paragraph, in every language. }
  S := WizardForm.WelcomeLabel2.Caption;
  P := Pos(#13#10#13#10, S);
  if P > 0 then
  begin
    WizardForm.WelcomeLabel2.Caption := Copy(S, 1, P - 1);
    WizardForm.AdjustLabelHeight(WizardForm.WelcomeLabel2);
  end;
  { Where it goes: the folder and Browse right under the page's question. Inno's two sentences
    between them only said what the folder box and the buttons say (the owner's wish: few words,
    only what a person needs to act). }
  P := WizardForm.DirEdit.Top - WizardForm.SelectDirBitmapImage.Top;
  WizardForm.SelectDirBitmapImage.Visible := False;
  WizardForm.SelectDirLabel.Visible := False;
  WizardForm.SelectDirBrowseLabel.Visible := False;
  WizardForm.DirEdit.Top := WizardForm.DirEdit.Top - P;
  WizardForm.DirBrowseButton.Top := WizardForm.DirBrowseButton.Top - P;
  { The choices: the boxes right under the page's title, without "select the additional tasks";
    Install, as its button says, comes next (no Ready page after it). }
  P := WizardForm.TasksList.Top - WizardForm.SelectTasksLabel.Top;
  WizardForm.SelectTasksLabel.Visible := False;
  WizardForm.TasksList.Top := WizardForm.TasksList.Top - P;
  WizardForm.TasksList.Height := WizardForm.TasksList.Height + P;
  { While a running DDM closes (PrepareToInstall): Inno's "Preparing to Install" and
    "Closing applications...", no more. }
  S := SetupMessage(msgPreparingDesc);
  StringChangeEx(S, '[name]', '{#AppName}', True);
  ClosingPage := CreateOutputMarqueeProgressPage(SetupMessage(msgWizardPreparing), S);
end;

{ The program another torrent client opens .torrent files or magnet links with, when one does:
  the person's choice in Windows' settings, else the classes' defaults. DDM's own don't count. }
function TorrentsHeldByAnother(): Boolean;
var
  ProgId, Command: String;
begin
  Result := False;
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\{#TorrentExt}\UserChoice', 'ProgId', ProgId) and (ProgId <> '') and (Pos('dannexdownloadmanager', Lowercase(ProgId)) = 0) then
    Result := True;
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{#MagnetClass}\UserChoice', 'ProgId', ProgId) and (ProgId <> '') and (Pos('dannexdownloadmanager', Lowercase(ProgId)) = 0) then
    Result := True;
  if RegQueryStringValue(HKCR, '{#TorrentExt}', '', ProgId) and (ProgId <> '') and (Pos('dannexdownloadmanager', Lowercase(ProgId)) = 0) then
    Result := True;
  if RegQueryStringValue(HKCR, '{#MagnetClass}\shell\open\command', '', Command) and (Command <> '') and (Pos('dannexdownloadmanager', Lowercase(Command)) = 0) then
    Result := True;
end;

var
  { The choices' page was shown (TorrentsHeldByAnother is asked once). }
  TasksSeen: Boolean;

procedure CurPageChanged(CurPageID: Integer);
var
  S: String;
  D: Integer;
begin
  case CurPageID of
    { Where it goes, without the free space it needs (a few hundred MB, never the question). }
    wpSelectDir:
      WizardForm.DiskSpaceLabel.Visible := False;
    { The last page before installing (no Ready page): its button installs, and says so. }
    wpSelectTasks:
      begin
        { Another torrent client opens .torrent files or magnet links: its choice stays unless
          the person ticks the box (the first time the page shows; a later visit keeps theirs). }
        if not TasksSeen then
        begin
          TasksSeen := True;
          if TorrentsHeldByAnother() then
            WizardSelectTasks('!torrents');
        end;
        WizardForm.PageNameLabel.Caption := CustomMessage('ChoicesTitle');
        WizardForm.PageDescriptionLabel.Caption := CustomMessage('ChoicesDesc');
        WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
      end;
    { The bar, not the names of the files being copied. }
    wpInstalling:
      WizardForm.FilenameLabel.Visible := False;
    wpFinished:
      begin
        { "Setup has finished installing ... on your computer.", without "The application may be
          launched by selecting the installed shortcuts"; and, when the video helpers couldn't
          be got now, that some parts finish once online (DDM gets them itself). }
        S := SetupMessage(msgFinishedLabelNoIcons);
        StringChangeEx(S, '[name]', '{#AppName}', True);
        if ToolsLater then
          S := S + #13#10#13#10 + CustomMessage('ToolsLater');
        WizardForm.FinishedLabel.Caption := S;
        WizardForm.AdjustLabelHeight(WizardForm.FinishedLabel);
        { The boxes (Start, Add to my browser) a line's space under the text, however long it is
          in this language. }
        D := WizardForm.FinishedLabel.Top + WizardForm.FinishedLabel.Height + ScaleY(16) - WizardForm.RunList.Top;
        WizardForm.RunList.Top := WizardForm.RunList.Top + D;
        WizardForm.RunList.Height := WizardForm.RunList.Height - D;
      end;
  end;
end;

{ ---- Uninstalling --------------------------------------------------------------------------- }

function InitializeUninstall(): Boolean;
begin
#ifdef TestBuild
  TestEnvironment;
#endif
  Result := True;
end;

{ Remove a class key only while it still points at us (another program may have taken over
  magnet links or .torrent files since). }
procedure ForgetIfOurs(Root: Integer; Key, Ours: String);
var
  Value: String;
begin
  if RegQueryStringValue(Root, Key + '\shell\open\command', '', Value) and (Pos(Lowercase(Ours), Lowercase(Value)) > 0) then
    RegDeleteKeyIncludingSubkeys(Root, Key);
end;

{ .torrent's default class, only while it is one of DDM's (the setup's or Torrent settings'). }
procedure ForgetTorrentDefault(Root: Integer);
var
  Value: String;
begin
  if RegQueryStringValue(Root, 'Software\Classes\{#TorrentExt}', '', Value) and ((CompareText(Value, '{#TorrentClass}') = 0) or (CompareText(Value, '{#TorrentProgId}') = 0)) then
    RegDeleteValue(Root, 'Software\Classes\{#TorrentExt}', '');
end;
{ Asked before the files go (the sign-ins are removed by DDM itself), the list and settings
  removed after. A silent uninstall keeps both. }
var
  RemoveData: Boolean;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Value, Data, Status: String;
  Code: Integer;
begin
  Data := ExpandConstant('{#DataDir}');
  if CurUninstallStep = usUninstall then
  begin
    { A running DDM saves its list and quits first: once the user has said yes to removing it,
      before its files go. }
    Status := UninstallProgressForm.StatusLabel.Caption;
    UninstallProgressForm.StatusLabel.Caption := SetupMessage(msgStatusClosingApplications);
    ExitRunningApp(ExpandConstant('{app}\{#AppExe}'), False, nil);
    UninstallProgressForm.StatusLabel.Caption := Status;
    ForgetIfOurs(HKA, 'Software\Classes\{#MagnetClass}', ExpandConstant('{app}\{#AppExe}'));
    ForgetTorrentDefault(HKA);
    { What Torrent settings wrote for the user, when everyone's were the setup's (HKA is HKLM). }
    ForgetIfOurs(HKCU, 'Software\Classes\{#MagnetClass}', ExpandConstant('{app}\{#AppExe}'));
    ForgetTorrentDefault(HKCU);
    { eD2k links, while Options -> eD2k's entry still points at this DDM. }
    ForgetIfOurs(HKCU, 'Software\Classes\{#Ed2kClass}', ExpandConstant('{app}\{#AppExe}'));
    RemoveData := False;
    if DirExists(Data) and not UninstallSilent() then
      RemoveData := MsgBox(CustomMessage('KeepData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
    { The sign-ins DDM keeps in Windows Credential Manager (only DDM's own entries). }
    if RemoveData then
      Exec(ExpandConstant('{app}\{#AppExe}'), '--forget-sign-ins', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
  if (CurUninstallStep = usPostUninstall) and RemoveData then
    DelTree(Data, True, True, True);
end;
