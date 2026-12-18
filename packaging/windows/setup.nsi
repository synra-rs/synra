Unicode true
RequestExecutionLevel user
ManifestDPIAware true
!include "LogicLib.nsh"
!include "x64.nsh"

Name "Synra"
OutFile "${OUTPUT}"
!ifdef TEST_DIR
    SetCompress off
!else
    SetCompressor /SOLID lzma
!endif
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Synra"
VIAddVersionKey "FileDescription" "Synra Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Synra contributors"

!define ID "Synra.Native.Desktop"
!ifdef TEST_DIR
    !define HOME "${TEST_DIR}"
!else
    !define HOME "$LOCALAPPDATA\Programs\Synra"
    !include "shell.nsh"
!endif
InstallDir "${HOME}"
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

!macro Fail message
    MessageBox MB_ICONSTOP|MB_OK "${message}" /SD IDOK
    SetErrorLevel 1
    Abort
!macroend

!include "login.nsh"
!include "link.nsh"

!macro CheckOwner
    ClearErrors
    ReadINIStr $0 "$INSTDIR\synra-install.ini" "app" "id"
    ${If} $0 != "${ID}"
        !insertmacro Fail "This folder is not a Synra installation."
    ${EndIf}
!macroend

Section "Synra"
    ${IfNot} ${RunningX64}
        !insertmacro Fail "Synra requires 64-bit Windows."
    ${EndIf}
    ${If} $INSTDIR != "${HOME}"
        !insertmacro Fail "This installer uses a fixed per-user location."
    ${EndIf}
    IfFileExists "$INSTDIR\*.*" 0 fresh
    !insertmacro CheckOwner
    fresh:
    SetOutPath "$INSTDIR"
    IfFileExists "$INSTDIR\synra-desktop.exe.new" conflict
    IfFileExists "$INSTDIR\synra-desktop.exe.old" conflict
    ClearErrors
    File /oname=synra-desktop.exe.new "${PAYLOAD}"
    IfErrors failed
    IfFileExists "$INSTDIR\synra-desktop.exe" 0 replace
    Rename "$INSTDIR\synra-desktop.exe" "$INSTDIR\synra-desktop.exe.old"
    IfErrors failed
    replace:
    Rename "$INSTDIR\synra-desktop.exe.new" "$INSTDIR\synra-desktop.exe"
    IfErrors restore
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    IfErrors rollback
    WriteINIStr "$INSTDIR\synra-install.ini" "app" "id" "${ID}"
    WriteINIStr "$INSTDIR\synra-install.ini" "app" "version" "${VERSION}"
    IfErrors rollback
    Delete "$INSTDIR\synra-desktop.exe.old"
    !ifndef TEST_DIR
        Call RegisterLink
        Call RegisterShell
    !endif
    Goto done
    rollback:
    Delete "$INSTDIR\synra-desktop.exe"
    restore:
    Rename "$INSTDIR\synra-desktop.exe.old" "$INSTDIR\synra-desktop.exe"
    failed:
    Delete "$INSTDIR\synra-desktop.exe.new"
    !insertmacro Fail "Unable to update Synra. Close the application and retry."
    conflict:
    !insertmacro Fail "An interrupted installation needs attention. Check the installation folder."
    done:
SectionEnd

Section "Uninstall"
    ${If} $INSTDIR != "${HOME}"
        !insertmacro Fail "Unexpected installation folder."
    ${EndIf}
    !insertmacro CheckOwner
    ClearErrors
    Delete "$INSTDIR\synra-desktop.exe"
    IfFileExists "$INSTDIR\synra-desktop.exe" 0 removed
    !insertmacro Fail "Close Synra and retry."
    removed:
    !ifdef TEST_DIR
        Call un.CheckLoginFixtures
        Call un.CheckLinkFixtures
    !else
        Call un.RemoveLink
        Call un.RemoveLogin
        Call un.RemoveShell
    !endif
    Delete "$INSTDIR\synra-install.ini"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
