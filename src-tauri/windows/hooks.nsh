; Installer hooks for Tidyclick (bundle.windows.nsis.installerHooks in tauri.conf.json).

; Before uninstalling, let Tidyclick offer to put the context menus back the way they were
; when it was first used. Tidyclick asks only if something differs, and shows no window.
; Skipped for silent and passive runs, and when a newer installer removes this version to
; upgrade it: the uninstaller then runs in place from the install folder, instead of from
; the temporary copy it makes of itself when a person uninstalls.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} $PassiveMode <> 1
  ${AndIfNot} ${Silent}
  ${AndIf} $EXEDIR != $INSTDIR
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --restore-initial'
  ${EndIf}
!macroend
