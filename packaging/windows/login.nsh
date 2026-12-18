; The desktop writes a quoted path, with no arguments, only by user choice.
; $0 type, $1 command, $2 byte count including the terminator, $3 result.
!define LOGIN_COMMAND '"$INSTDIR\synra-desktop.exe"'

Function un.MatchLogin
    StrCpy $3 0
    IntCmp $0 1 0 done done
    StrCmpS $1 '${LOGIN_COMMAND}' 0 done
    StrLen $4 '${LOGIN_COMMAND}'
    IntOp $4 $4 + 1
    IntOp $4 $4 * 2
    IntCmp $2 $4 0 done done
    StrCpy $3 1
    done:
FunctionEnd

!ifdef TEST_DIR
    ; Exercise the same ownership check without opening the user's Run key.
    Function un.CheckLoginFixtures
        StrCpy $0 1
        StrCpy $1 '${LOGIN_COMMAND}'
        StrLen $2 $1
        IntOp $2 $2 + 1
        IntOp $2 $2 * 2
        Call un.MatchLogin
        StrCmp $3 1 0 failed
        StrCpy $0 2
        Call un.MatchLogin
        StrCmp $3 0 0 failed
        StrCpy $0 1
        IntOp $2 $2 + 2
        Call un.MatchLogin
        StrCmp $3 0 0 failed
        IntOp $2 $2 - 2
        StrCpy $1 '"$INSTDIR\synra-unknown.exe"'
        Call un.MatchLogin
        StrCmp $3 0 0 failed
        StrCpy $1 '${LOGIN_COMMAND} --demo'
        Call un.MatchLogin
        StrCmp $3 0 0 failed
        Return
        failed:
        !insertmacro Fail "Login ownership test failed."
    FunctionEnd
!else
    !define LOGIN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
    Function un.RemoveLogin
        SetRegView 64
        ; RRF_NOEXPAND | RRF_SUBKEY_WOW6464KEY | RRF_RT_REG_SZ.
        ; Limit the result to 260 UTF-16 units and the terminator.
        System::Call 'advapi32::RegGetValueW(p 0x80000001, w "${LOGIN_KEY}", w "${ID}", i 0x10010002, *i .r0, w .r1, *i 522 .r2) i .r5'
        StrCmp $5 2 done
        StrCmp $5 3 done
        StrCmp $5 234 done
        StrCmp $5 1630 done
        StrCmp $5 0 0 failed
        Call un.MatchLogin
        StrCmp $3 1 0 done
        ClearErrors
        DeleteRegValue HKCU "${LOGIN_KEY}" "${ID}"
        IfErrors failed
        done:
        Return
        failed:
        !insertmacro Fail "Unable to check or remove the Synra startup entry. Check permissions and retry uninstall."
    FunctionEnd
!endif
