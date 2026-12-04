; Everything Search setup (was Rust Seek & Date up to 0.1.0; the light edition of Rust Taskbar): per-user, no admin
; for the app itself. It takes an old Rust Seek & Date install over: quits it, removes its files, shortcut, autostart
; value and Apps & features entry (the app moves the old data folder to its own on its first start).
;   - the files (the exe, licenses) in %LOCALAPPDATA%\Programs\<DIRNAME>; its data folder %LOCALAPPDATA%\<EXE>
;   - starting with Windows (HKCU Run value <EXE>, with --win-f) and starting right after the setup (/NORUN: not now)
;   - a Start menu shortcut that starts it
;   - Everything (voidtools) for the search page's files, only when it is missing (its own setup asks for admin)
;   - Apps & features entry; the uninstaller quits the app and removes the autostart, shortcut and files (the data
;     folder is kept)
; It never installs, starts or changes Rust Taskbar, and never changes a Windows taskbar setting.
; Built by tools\release.ps1, which reads every name from core\src\seekname.rs and passes: VERSION, STAGE,
; OUTFILE, ICON, APPNAME, APPNAME_AMP (the name with && for dialog text), EXE, APPID, DIRNAME [, EVERYTHING].
Unicode true
SetCompressor /SOLID lzma
SetCompressorDictSize 32
RequestExecutionLevel user

!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !error "VERSION not defined"
!endif
!ifndef APPNAME | EXE | APPID | DIRNAME | APPNAME_AMP
  !error "APPNAME, APPNAME_AMP, EXE, APPID and DIRNAME come from tools\release.ps1"
!endif

!define ARGS "--win-f"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPID}"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"

; the second name doubles the & so dialogs do not read it as a shortcut key
Name "${APPNAME}" "${APPNAME_AMP}"
Caption "${APPNAME} ${VERSION} Setup"
BrandingText "${APPNAME} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\${DIRNAME}"
InstallDirRegKey HKCU "Software\${APPID}" "InstallDir"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileDescription" "${APPNAME} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "Sajjad Majdi"
VIAddVersionKey "LegalCopyright" "Sajjad Majdi"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
; never offer "Reboot now": a file still in use (the old .exe of a running copy) is deleted at the next restart by
; itself. With reboot support the finish page chose "Reboot now" and one click on Finish restarted the PC (a user
; ran the setup a second time by mistake, 2026-12-04).
!define MUI_FINISHPAGE_NOREBOOTSUPPORT
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; The same version already installed and the setup opened by hand (a double-click by mistake, when the user meant
; to open the app): open the app instead of installing again. Silent runs always install.
Function .onInit
  IfSilent init_done
  ReadRegStr $R0 HKCU "${UNINST}" "DisplayVersion"
  StrCmp $R0 "${VERSION}" 0 init_done
  ReadRegStr $R1 HKCU "Software\${APPID}" "InstallDir"
  IfFileExists "$R1\${EXE}.exe" 0 init_done
  Exec '"$R1\${EXE}.exe" ${ARGS}'
  Abort
  init_done:
FunctionEnd

; the app starts when the files are in place (/NORUN: not now, e.g. for a test that checks the files only)
Function .onInstSuccess
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/NORUN" $R1
  IfErrors 0 run_done
  Sleep 300
  Exec '"$INSTDIR\${EXE}.exe" ${ARGS}'
  run_done:
FunctionEnd

Section "${APPNAME}"
!ifdef OLDEXE
  ; the old name: quit it and take its install away (it never ran next to the new one)
  ReadRegStr $R2 HKCU "Software\${OLDAPPID}" "InstallDir"
  StrCmp $R2 "" 0 +2
  StrCpy $R2 "$LOCALAPPDATA\Programs\${OLDDIR}"
  IfFileExists "$R2\${OLDEXE}.exe" 0 old_files_done
  DetailPrint "Replacing ${OLDNAME}..."
  nsExec::Exec '"$R2\${OLDEXE}.exe" --quit'
  Pop $0
  Sleep 500
  Delete /REBOOTOK "$R2\${OLDEXE}.exe"
  Delete "$R2\${OLDEXE}.exe.old"
  Delete "$R2\LICENSES.txt"
  Delete "$R2\uninstall.exe"
  RMDir /REBOOTOK "$R2"
  old_files_done:
  DeleteRegValue HKCU "${RUNKEY}" "${OLDEXE}"
  Delete "$SMPROGRAMS\${OLDNAME}.lnk"
  DeleteRegKey HKCU "Software\${OLDAPPID}"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLDAPPID}"
!endif
  SetOutPath "$INSTDIR"
  ; a running copy (this or an older version) quits first
  IfFileExists "$INSTDIR\${EXE}.exe" 0 quit_done
  DetailPrint "Closing the running ${APPNAME}..."
  nsExec::Exec '"$INSTDIR\${EXE}.exe" --quit'
  Pop $0
  Sleep 300
  quit_done:
  ; a file still in use cannot be overwritten but can be renamed: the new file always lands, the old one goes now
  ; or at the next restart
  SetOverwrite on
  Delete "$INSTDIR\${EXE}.exe.old"
  IfFileExists "$INSTDIR\${EXE}.exe" 0 +2
  Rename "$INSTDIR\${EXE}.exe" "$INSTDIR\${EXE}.exe.old"
  File "/oname=${EXE}.exe" "${STAGE}\${EXE}.exe"
  Delete /REBOOTOK "$INSTDIR\${EXE}.exe.old"
  File "${STAGE}\LICENSES.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; its data folder (settings, search history, cached occasions, the AI sign-in); the old name's folder is taken
  ; over when the new one does not exist yet (the old app has quit above)
!ifdef OLDEXE
  IfFileExists "$LOCALAPPDATA\${EXE}\*.*" data_done
  IfFileExists "$LOCALAPPDATA\${OLDEXE}\*.*" 0 data_done
  Rename "$LOCALAPPDATA\${OLDEXE}" "$LOCALAPPDATA\${EXE}"
  data_done:
!endif
  CreateDirectory "$LOCALAPPDATA\${EXE}"

  ; starts with Windows (the clock menu's "Start with Windows" turns this value off and on)
  WriteRegStr HKCU "${RUNKEY}" "${EXE}" '"$INSTDIR\${EXE}.exe" ${ARGS}'

  ; Start menu: starts it (a second copy only finds the running one and ends)
  CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\${EXE}.exe" '${ARGS}' "$INSTDIR\${EXE}.exe" 0

  WriteRegStr HKCU "Software\${APPID}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\${APPID}" "Version" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "Publisher" "Sajjad Majdi"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\${EXE}.exe"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" "$0"
SectionEnd

!ifdef EVERYTHING
; Everything (voidtools, MIT) gives the search page its files. Installed only when no Everything is found (Rust
; Taskbar's setup may have put it there already). Its own setup asks for administrator rights (it installs a service).
Section "Everything file index (voidtools)"
  ReadRegStr $R1 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Everything" "UninstallString"
  StrCmp $R1 "" 0 ev_done
  SetRegView 64
  ReadRegStr $R1 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Everything" "UninstallString"
  SetRegView 32
  StrCmp $R1 "" 0 ev_done
  IfFileExists "$PROGRAMFILES64\Everything\Everything.exe" ev_done
  IfFileExists "$PROGRAMFILES32\Everything\Everything.exe" ev_done
  IfFileExists "$LOCALAPPDATA\Programs\Everything\Everything.exe" ev_done
  InitPluginsDir
  File "/oname=$PLUGINSDIR\EverythingSetup.exe" "${EVERYTHING}"
  DetailPrint "Installing Everything by voidtools (the file index)..."
  ; ShellExecute so Windows shows the UAC prompt (a plain Exec of an elevated setup fails)
  ExecShellWait "open" "$PLUGINSDIR\EverythingSetup.exe" "/S"
  IfFileExists "$PROGRAMFILES64\Everything\Everything.exe" 0 ev_done
  Exec '"$PROGRAMFILES64\Everything\Everything.exe" -startup'
  ev_done:
SectionEnd
!endif

Section "Uninstall"
  DetailPrint "Closing ${APPNAME}..."
  nsExec::Exec '"$INSTDIR\${EXE}.exe" --quit'
  Pop $0
  Sleep 300
  DeleteRegValue HKCU "${RUNKEY}" "${EXE}"
  Delete /REBOOTOK "$INSTDIR\${EXE}.exe"
  Delete "$INSTDIR\${EXE}.exe.old"
  Delete "$INSTDIR\LICENSES.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir /REBOOTOK "$INSTDIR"
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  DeleteRegKey HKCU "Software\${APPID}"
  DeleteRegKey HKCU "${UNINST}"
  ; settings, history and the AI sign-in in %LOCALAPPDATA%\<EXE> are kept for a later install
SectionEnd
