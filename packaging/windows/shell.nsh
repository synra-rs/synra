; Only the real per-user installer includes this file.
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
!define TYPE "Synra.Native.Package"
!define PROG "Software\Classes\${TYPE}"
!define OPEN "Software\Classes\.synra\OpenWithProgids"
!define COMMAND '"$INSTDIR\synra-desktop.exe" "%1"'

Function RegisterShell
    SetRegView 64
    ClearErrors
    WriteRegStr HKCU "${ARP}" "DisplayName" "Synra"
    WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${ARP}" "DisplayIcon" "$INSTDIR\synra-desktop.exe"
    WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${ARP}" "NoModify" 1
    WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
    WriteRegStr HKCU "${PROG}" "" "Synra plugin package"
    WriteRegStr HKCU "${PROG}\shell\open\command" "" '${COMMAND}'
    WriteRegStr HKCU "${OPEN}" "${TYPE}" ""
    CreateShortcut "$SMPROGRAMS\Synra Native.lnk" "$INSTDIR\synra-desktop.exe"
    ${If} ${Errors}
        MessageBox MB_ICONSTOP|MB_OK "Windows integration failed. Run setup again to repair." /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
FunctionEnd

Function un.RemoveShell
    SetRegView 64
    ReadRegStr $0 HKCU "${PROG}\shell\open\command" ""
    ${If} $0 == '${COMMAND}'
        DeleteRegValue HKCU "${OPEN}" "${TYPE}"
        DeleteRegKey /ifempty HKCU "${OPEN}"
        DeleteRegKey HKCU "${PROG}"
        System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
    ${EndIf}
    ReadRegStr $0 HKCU "${ARP}" "InstallLocation"
    ${If} $0 == "$INSTDIR"
        Delete "$SMPROGRAMS\Synra Native.lnk"
        DeleteRegKey HKCU "${ARP}"
    ${EndIf}
FunctionEnd
