; Recovery and replacement must never touch another installer's staged files.
; Keep the mutex handle open until the installer or uninstaller exits.
!ifdef TEST_DIR
    !define SETUP_MUTEX "Local\${ID}.IsolatedSetup"
!else
    !define SETUP_MUTEX "Local\${ID}.Setup"
!endif

!macro LockSetup
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "${SETUP_MUTEX}") p .r0 ?e'
    Pop $1
    ${If} $0 == 0
    ${OrIf} $1 == 183
        !insertmacro Fail "另一个 Synra 安装或卸载程序正在运行。请等待它结束后重试。"
    ${EndIf}
!macroend

; Windows can allow renaming a running executable but refuse to delete it
; afterwards. OPEN_EXISTING checks for exclusive write access without writing.
!macro RequireIdle name
    ${If} ${FileExists} "$INSTDIR\${name}"
        System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR\${name}") i .r0'
        IntOp $0 $0 & 0x410
        ${If} $0 != 0
            !insertmacro Fail "安装目录中存在异常的目录或链接，请检查 $INSTDIR\${name}。"
        ${EndIf}
        System::Call 'kernel32::CreateFileW(w "$INSTDIR\${name}", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p .r0'
        ${If} $0 == -1
            !insertmacro Fail "无法更新 ${name}。请从系统托盘退出 Synra 后重试。如果仍然失败，请检查安装目录的写入权限。"
        ${EndIf}
        System::Call 'kernel32::CloseHandle(p r0)'
    ${EndIf}
!macroend

!macro RemoveStaged name
    ${If} ${FileExists} "$INSTDIR\${name}"
        ClearErrors
        Delete "$INSTDIR\${name}"
        ${If} ${Errors}
            !insertmacro Fail "无法清理 $INSTDIR\${name}。请从系统托盘退出 Synra 后重试。"
        ${EndIf}
    ${EndIf}
!macroend

; Only run after validating the installation marker. A .new file can be a
; partial extraction. Only the previous payload is eligible for rollback.
!macro RecoverInstall
    !insertmacro RequireIdle "synra-desktop.exe"
    !insertmacro RequireIdle "synra-desktop.exe.old"
    !insertmacro RequireIdle "synra-desktop.exe.new"
    ${IfNot} ${FileExists} "$INSTDIR\synra-desktop.exe"
    ${AndIf} ${FileExists} "$INSTDIR\synra-desktop.exe.old"
        ClearErrors
        Rename "$INSTDIR\synra-desktop.exe.old" "$INSTDIR\synra-desktop.exe"
        ${If} ${Errors}
            !insertmacro Fail "无法恢复上次安装的 Synra。请检查 $INSTDIR 的写入权限。"
        ${EndIf}
    ${EndIf}
    !insertmacro RemoveStaged "synra-desktop.exe.new"
    !insertmacro RemoveStaged "synra-desktop.exe.old"
!macroend
