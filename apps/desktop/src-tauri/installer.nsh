; With "Use Voxform in all applications" the default microphone is the virtual cable. It must not stay
; there when Voxform is gone. The program does nothing here if nothing has to be put back.
!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --release-microphone "$APPDATA\${BUNDLEID}"'
!macroend
