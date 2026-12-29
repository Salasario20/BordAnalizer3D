; Executável pequeno que chama o Python embutido, sem console.
Unicode true
Name "BordAnalizer3D"
OutFile "${PALCO}/BordAnalizer3D.exe"
Icon "${FONTE}/bordanalizer/web/icone.ico"
RequestExecutionLevel user
SilentInstall silent
AutoCloseWindow true
!include "FileFunc.nsh"
Section
  ${GetParameters} $R0
  SetOutPath "$EXEDIR\app"
  Exec '"$EXEDIR\runtime\pythonw.exe" -I -X utf8 "$EXEDIR\app\main.py" $R0'
SectionEnd
