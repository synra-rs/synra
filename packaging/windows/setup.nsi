Unicode true
RequestExecutionLevel user
ManifestDPIAware true
!include "LogicLib.nsh"
!include "x64.nsh"

Name "Synra"
Icon "${__FILEDIR__}\..\..\crates\desktop\windows\synra.ico"
UninstallIcon "${__FILEDIR__}\..\..\crates\desktop\windows\synra.ico"
OutFile "${OUTPUT}"
!ifdef TEST_DIR
    SetCompress off
!else
    SetCompressor /SOLID lzma
!endif
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Synra"
VIAddVersionKey "ProductVersion" "${VERSION}"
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
!include "recovery.nsh"

!macro RequireLibrary dll message
    !ifdef TEST_DIR
        ; Only isolated installers recognize these missing-file fixtures.
        IfFileExists "$EXEDIR\missing-${dll}" missing_${dll}
    !endif
    IfFileExists "$R0\${dll}" present_${dll}
    !ifdef TEST_DIR
        missing_${dll}:
    !endif
    !insertmacro Fail "${message}"
    present_${dll}:
!macroend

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
    ; Check the native system directory without loading DLLs or changing
    ; filesystem redirection for later installer operations.
    !if ${NSIS_PTR_SIZE} == 4
        StrCpy $R0 "$WINDIR\Sysnative"
    !else
        StrCpy $R0 "$SYSDIR"
    !endif
    !ifdef NEED_VCRUNTIME
        !insertmacro RequireLibrary "vcruntime140.dll" "未找到 VCRUNTIME140.dll。请安装或修复 Microsoft Visual C++ x64 运行库，再重试安装 Synra。"
    !endif
    !ifdef NEED_ICU
        !insertmacro RequireLibrary "icuuc.dll" "未找到 Windows 系统组件 icuuc.dll。请更新或修复 Windows，再重试安装 Synra。"
    !endif
    !insertmacro LockSetup
    IfFileExists "$INSTDIR\*.*" 0 fresh
    !insertmacro CheckOwner
    !insertmacro RecoverInstall
    Goto stage
    fresh:
    ; Establish ownership before extraction so even a first install can resume.
    ClearErrors
    CreateDirectory "$INSTDIR"
    IfErrors failed
    WriteINIStr "$INSTDIR\synra-install.ini" "app" "id" "${ID}"
    IfErrors failed
    stage:
    ClearErrors
    SetOutPath "$INSTDIR"
    IfErrors failed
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
    !insertmacro RemoveStaged "synra-desktop.exe.old"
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
    done:
SectionEnd

Section "Uninstall"
    ${If} $INSTDIR != "${HOME}"
        !insertmacro Fail "Unexpected installation folder."
    ${EndIf}
    !insertmacro LockSetup
    !insertmacro CheckOwner
    !insertmacro RecoverInstall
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
