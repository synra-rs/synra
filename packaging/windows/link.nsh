; Only claim a free scheme. Do not replace an existing per-machine or per-user app.
!define LINK_KEY "Software\Classes\synra"
!define LINK_COMMAND '"$INSTDIR\synra-desktop.exe" --open-link "%1"'
!define LINK_TITLE "URL:Synra share"

; $0 command, $1 owner, $2 title, $3 URL Protocol, $4 result.
Function un.MatchLink
    StrCpy $4 0
    StrCmpS $0 '${LINK_COMMAND}' 0 done
    StrCmpS $1 '${ID}' 0 done
    StrCmpS $2 '${LINK_TITLE}' 0 done
    StrCmpS $3 "" 0 done
    StrCpy $4 1
    done:
FunctionEnd

!ifdef TEST_DIR
    ; The isolated installer never opens the live protocol keys.
    Function un.CheckLinkFixtures
        StrCpy $0 '${LINK_COMMAND}'
        StrCpy $1 '${ID}'
        StrCpy $2 '${LINK_TITLE}'
        StrCpy $3 ""
        Call un.MatchLink
        StrCmp $4 1 0 failed
        StrCpy $0 '"$INSTDIR\synra-desktop.exe" "%1"'
        Call un.MatchLink
        StrCmp $4 0 0 failed
        StrCpy $0 '${LINK_COMMAND} --profile test'
        Call un.MatchLink
        StrCmp $4 0 0 failed
        StrCpy $0 '"$INSTDIR\other.exe" --open-link "%1"'
        Call un.MatchLink
        StrCmp $4 0 0 failed
        StrCpy $0 '${LINK_COMMAND}'
        StrCpy $1 "Another app"
        Call un.MatchLink
        StrCmp $4 0 0 failed
        StrCpy $1 '${ID}'
        StrCpy $3 "changed"
        Call un.MatchLink
        StrCmp $4 0 0 failed
        Return
        failed:
        !insertmacro Fail "URL ownership test failed."
    FunctionEnd
!else
    ; /ifempty requires zero values as well as zero subkeys.
    !macro ClearLink
        DeleteRegValue HKCU "${LINK_KEY}" "URL Protocol"
        DeleteRegValue HKCU "${LINK_KEY}\shell\open\command" ""
        DeleteRegKey /ifempty HKCU "${LINK_KEY}\shell\open\command"
        DeleteRegKey /ifempty HKCU "${LINK_KEY}\shell\open"
        DeleteRegKey /ifempty HKCU "${LINK_KEY}\shell"
        DeleteRegValue HKCU "${LINK_KEY}" ""
        DeleteRegValue HKCU "${LINK_KEY}" "SynraOwner"
        DeleteRegKey /ifempty HKCU "${LINK_KEY}"
    !macroend

    Function RegisterLink
        SetRegView 64
        ; Check the merged classes view. Also require REG_CREATED_NEW_KEY
        ; when reserving the per-user key, in case another installer won.
        System::Call 'advapi32::RegOpenKeyExW(p 0x80000000, w "synra", i 0, i 0x20119, *p .r0) i .r1'
        StrCmp $1 0 existing
        StrCmp $1 2 reserve
        StrCmp $1 3 reserve
        Goto failed
        existing:
        System::Call 'advapi32::RegCloseKey(p r0)'
        Return
        reserve:
        System::Call 'advapi32::RegCreateKeyExW(p 0x80000001, w "${LINK_KEY}", i 0, p 0, i 0, i 0x20106, p 0, *p .r0, *i .r2) i .r1'
        StrCmp $1 0 0 failed
        System::Call 'advapi32::RegCloseKey(p r0)'
        StrCmp $2 1 0 done
        ClearErrors
        WriteRegStr HKCU "${LINK_KEY}" "SynraOwner" "${ID}"
        WriteRegStr HKCU "${LINK_KEY}" "" "${LINK_TITLE}"
        WriteRegStr HKCU "${LINK_KEY}\shell\open\command" "" '${LINK_COMMAND}'
        IfErrors rollback
        WriteRegStr HKCU "${LINK_KEY}" "URL Protocol" ""
        IfErrors rollback
        done:
        Return
        rollback:
        !insertmacro ClearLink
        failed:
        !insertmacro Fail "Unable to register the Synra URL handler. Check permissions and retry."
    FunctionEnd

    ; Preserve the entire registration if another application added values or verbs.
    !macro CheckLinkKey path children values
        System::Call 'advapi32::RegOpenKeyExW(p 0x80000001, w "${path}", i 0, i 0x20119, *p .r5) i .r6'
        StrCmp $6 0 0 done
        System::Call 'advapi32::RegQueryInfoKeyW(p r5, p 0, p 0, p 0, *i .r7, p 0, p 0, *i .r8, p 0, p 0, p 0, p 0) i .r6'
        System::Call 'advapi32::RegCloseKey(p r5)'
        StrCmp $6 0 0 done
        StrCmp $7 "${children}" 0 done
        StrCmp $8 "${values}" 0 done
    !macroend

    ; Only accept REG_SZ, bounded UTF-16 data and a single terminator.
    !macro ReadLinkValue path name dest
        System::Call 'advapi32::RegGetValueW(p 0x80000001, w "${path}", w "${name}", i 0x10010002, p 0, w .r5, *i 1024 .r6) i .r7'
        StrCmp $7 0 0 done
        StrLen $8 $5
        IntOp $8 $8 + 1
        IntOp $8 $8 * 2
        IntCmp $8 $6 0 done done
        StrCpy ${dest} $5
    !macroend

    Function un.RemoveLink
        SetRegView 64
        !insertmacro CheckLinkKey "${LINK_KEY}" 1 3
        !insertmacro CheckLinkKey "${LINK_KEY}\shell" 1 0
        !insertmacro CheckLinkKey "${LINK_KEY}\shell\open" 1 0
        !insertmacro CheckLinkKey "${LINK_KEY}\shell\open\command" 0 1
        !insertmacro ReadLinkValue "${LINK_KEY}\shell\open\command" "" $0
        !insertmacro ReadLinkValue "${LINK_KEY}" "SynraOwner" $1
        !insertmacro ReadLinkValue "${LINK_KEY}" "" $2
        !insertmacro ReadLinkValue "${LINK_KEY}" "URL Protocol" $3
        Call un.MatchLink
        StrCmp $4 1 0 done
        ClearErrors
        !insertmacro ClearLink
        IfErrors 0 done
        !insertmacro Fail "Unable to remove the Synra URL handler. Check permissions and retry."
        done:
    FunctionEnd
!endif
