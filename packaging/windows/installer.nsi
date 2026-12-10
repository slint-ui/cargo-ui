Unicode true
!include "MUI2.nsh"
!include "x64.nsh"

Name "Cargo UI"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Cargo UI"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\CargoUI" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

VIProductVersion "${PRODUCT_VERSION}"
VIAddVersionKey "ProductName" "Cargo UI"
VIAddVersionKey "FileDescription" "Cargo UI Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
!define MUI_ICON "${INPUT}\cargo-ui.ico"
!define MUI_UNICON "${INPUT}\cargo-ui.ico"

!insertmacro MUI_PAGE_LICENSE "${INPUT}\licenses\LICENSE-GPL"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "English"

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_OK|MB_ICONSTOP "Cargo UI requires 64-bit Windows."
        Abort
    ${EndIf}
FunctionEnd

Section "Cargo UI"
    SetShellVarContext current
    SetOutPath "$INSTDIR"
    File "${INPUT}\cargo-ui.exe"
    File /r "${INPUT}\licenses"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Cargo UI.lnk" "$INSTDIR\cargo-ui.exe" "" "$INSTDIR\cargo-ui.exe"
    !define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\CargoUI"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Cargo UI"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Slint Developers"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\cargo-ui.exe"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/slint-ui/cargo-ui"
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
    SetShellVarContext current
    Delete "$SMPROGRAMS\Cargo UI.lnk"
    Delete "$INSTDIR\cargo-ui.exe"
    Delete "$INSTDIR\Uninstall.exe"
    Delete "$INSTDIR\licenses\LICENSE-APACHE"
    Delete "$INSTDIR\licenses\LICENSE-GPL"
    Delete "$INSTDIR\licenses\LICENSE-MIT"
    Delete "$INSTDIR\licenses\Inter-OFL.txt"
    Delete "$INSTDIR\licenses\IBMPlexMono-OFL.txt"
    Delete "$INSTDIR\licenses\index.html"
    RMDir "$INSTDIR\licenses"
    RMDir "$INSTDIR"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
