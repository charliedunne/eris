; eris Windows installer (NSIS) — eris task 11.3.
; Builds dist/eris-<version>[-experimental]-setup.exe.
; Run from the repo root after `cargo build --release -p eris-cli`:
;   makensis scripts/package_windows.nsi

!ifndef VERSION
!define VERSION "0.0.0"
!endif
!ifndef SUFFIX
!define SUFFIX ""
!endif

Name "eris${SUFFIX}"
OutFile "..\dist\eris_${VERSION}${SUFFIX}_setup.exe"
InstallDir "$LOCALAPPDATA\eris"
InstallDirRegKey HKCU "Software\eris" ""
RequestExecutionLevel user

Section "eris"
    SetOutPath "$INSTDIR"
    File "..\target\release\eris.exe"
    CreateShortcut "$DESKTOP\eris.lnk" "$INSTDIR\eris.exe"
    CreateShortcut "$SMPROGRAMS\eris.lnk" "$INSTDIR\eris.exe"
    WriteRegStr HKCU "Software\eris" "" $INSTDIR
    WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
    Delete "$DESKTOP\eris.lnk"
    Delete "$SMPROGRAMS\eris.lnk"
    Delete "$INSTDIR\eris.exe"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    DeleteRegKey HKCU "Software\eris"
SectionEnd