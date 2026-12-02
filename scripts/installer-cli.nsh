!include "LogicLib.nsh"
!include "x64.nsh"

!define CONF_CLI_KEY "Software\xyz.131494.configcenter\CLI"
!ifndef CONF_CLI_SOURCE
  !define CONF_CLI_SOURCE "${__FILEDIR__}\..\src-tauri\target\cli-bundle\config-center-cli.exe"
!endif

; NSIS itself is 32-bit. Always address the real System32 and native registry.
!macro CONF_CLI_BEGIN
  Push $R0
  Push $R1
  ${If} ${RunningX64}
    ${DisableX64FSRedirection}
    SetRegView 64
  ${Else}
    SetRegView 32
  ${EndIf}
!macroend

!macro CONF_CLI_END
  SetRegView lastused
  ${If} ${RunningX64}
    ${EnableX64FSRedirection}
  ${EndIf}
  Pop $R1
  Pop $R0
!macroend

!macro CONF_CLI_ABORT MESSAGE
  !insertmacro CONF_CLI_END
  SetErrorLevel 1
  MessageBox MB_OK|MB_ICONSTOP "${MESSAGE}" /SD IDOK
  Abort "${MESSAGE}"
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro CONF_CLI_BEGIN
  ${If} ${FileExists} "$WINDIR\System32\config-center-cli.exe"
    ReadRegStr $R0 HKLM "${CONF_CLI_KEY}" "InstallDir"
    ${If} $R0 != $INSTDIR
      !insertmacro CONF_CLI_ABORT "Cannot install config-center-cli: System32 already contains a CLI not owned by this installation. Uninstall its owner or move that file first."
    ${EndIf}
    nsExec::ExecToStack '"$WINDIR\System32\fc.exe" /b "$WINDIR\System32\config-center-cli.exe" "$INSTDIR\cli\config-center-cli.exe"'
    Pop $R0
    Pop $R1
    ${If} $R0 != 0
      !insertmacro CONF_CLI_ABORT "Cannot replace config-center-cli: the System32 copy differs from the installed copy or cannot be checked. Close running CLI processes and resolve that file first."
    ${EndIf}
  ${EndIf}
  !insertmacro CONF_CLI_END
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro CONF_CLI_BEGIN
  SetOutPath "$INSTDIR\cli"
  ClearErrors
  File /oname=config-center-cli.new.exe "${CONF_CLI_SOURCE}"
  ${If} ${Errors}
    !insertmacro CONF_CLI_ABORT "Cannot extract config-center-cli into the installation directory. Installation is incomplete."
  ${EndIf}
  SetOutPath "$INSTDIR"
  ClearErrors
  CopyFiles /SILENT "$INSTDIR\cli\config-center-cli.new.exe" "$WINDIR\System32\config-center-cli.exe"
  ${If} ${Errors}
    Delete "$INSTDIR\cli\config-center-cli.new.exe"
    !insertmacro CONF_CLI_ABORT "Cannot install config-center-cli into Windows System32. Close running CLI processes and retry with administrator rights. Installation is incomplete."
  ${EndIf}
  ; Keep the previous ownership reference until the global replacement succeeded.
  System::Call 'kernel32::MoveFileExW(w "$INSTDIR\cli\config-center-cli.new.exe", w "$INSTDIR\cli\config-center-cli.exe", i 9) i.s'
  Pop $R0
  ${If} $R0 == 0
    ${If} ${FileExists} "$INSTDIR\cli\config-center-cli.exe"
      CopyFiles /SILENT "$INSTDIR\cli\config-center-cli.exe" "$WINDIR\System32\config-center-cli.exe"
    ${Else}
      Delete "$WINDIR\System32\config-center-cli.exe"
    ${EndIf}
    Delete "$INSTDIR\cli\config-center-cli.new.exe"
    !insertmacro CONF_CLI_ABORT "Cannot update the installed CLI ownership reference. The previous reference was retained; installation is incomplete."
  ${EndIf}
  ClearErrors
  WriteRegStr HKLM "${CONF_CLI_KEY}" "InstallDir" "$INSTDIR"
  ${If} ${Errors}
    Delete "$WINDIR\System32\config-center-cli.exe"
    !insertmacro CONF_CLI_ABORT "Cannot record ownership of config-center-cli. Installation is incomplete."
  ${EndIf}
  !insertmacro CONF_CLI_END
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CONF_CLI_BEGIN
  ReadRegStr $R0 HKLM "${CONF_CLI_KEY}" "InstallDir"
  ${If} $R0 == $INSTDIR
    ${If} ${FileExists} "$WINDIR\System32\config-center-cli.exe"
      nsExec::ExecToStack '"$WINDIR\System32\fc.exe" /b "$WINDIR\System32\config-center-cli.exe" "$INSTDIR\cli\config-center-cli.exe"'
      Pop $R0
      Pop $R1
      ${If} $R0 == 0
        ClearErrors
        Delete "$WINDIR\System32\config-center-cli.exe"
        ${If} ${Errors}
          !insertmacro CONF_CLI_ABORT "Cannot remove the installed config-center-cli from System32. Close running CLI processes and retry uninstalling."
        ${EndIf}
      ${ElseIf} $R0 == 1
        DetailPrint "Preserving config-center-cli in System32: another file has replaced the installed CLI."
      ${Else}
        !insertmacro CONF_CLI_ABORT "Cannot verify ownership of config-center-cli in System32. Restore the installation's CLI copy and retry uninstalling."
      ${EndIf}
    ${EndIf}
    DeleteRegKey HKLM "${CONF_CLI_KEY}"
  ${EndIf}
  Delete "$INSTDIR\cli\config-center-cli.exe"
  Delete "$INSTDIR\cli\config-center-cli.new.exe"
  RMDir "$INSTDIR\cli"
  !insertmacro CONF_CLI_END
!macroend
