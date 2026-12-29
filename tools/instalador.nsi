Unicode true
!include "MUI2.nsh"
!define NOME "BordAnalizer3D"
!define CHAVE "Software\Microsoft\Windows\CurrentVersion\Uninstall\BordAnalizer3D"
Name "${NOME}"
OutFile "${SAIDA}\BordAnalizer3D-Setup-${VERSAO}.exe"
InstallDir "$LOCALAPPDATA\Programs\BordAnalizer3D"
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 64
VIProductVersion "${VERSAO}.0"
VIAddVersionKey "ProductName" "${NOME}"
VIAddVersionKey "FileDescription" "Instalador do ${NOME}"
VIAddVersionKey "FileVersion" "${VERSAO}"
VIAddVersionKey "LegalCopyright" "Salasario20"
!define MUI_ICON "${FONTE}/bordanalizer/web/icone.ico"
!define MUI_UNICON "${FONTE}/bordanalizer/web/icone.ico"
!define MUI_WELCOMEPAGE_TEXT "$(BEMVINDO)"
!define MUI_FINISHPAGE_RUN "$INSTDIR\BordAnalizer3D.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(ABRIR)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; o primeiro vale quando o idioma do Windows não é nenhum dos três
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "PortugueseBR"
!insertmacro MUI_LANGUAGE "Portuguese"
!insertmacro MUI_LANGUAGE "German"
!macro TEXTO nome en pt de
  LangString ${nome} ${LANG_ENGLISH} "${en}"
  LangString ${nome} ${LANG_PORTUGUESEBR} "${pt}"
  LangString ${nome} ${LANG_PORTUGUESE} "${pt}"
  LangString ${nome} ${LANG_GERMAN} "${de}"
!macroend
!insertmacro TEXTO BEMVINDO "This program shows the schematic and the board in 3D side by side, layer by layer. A selection on one side is repeated on the other.$\r$\n$\r$\nThe board and schematic files are opened read-only and are never changed.$\r$\n$\r$\nAdministrator rights are not required." "Este programa mostra o esquema e a placa em 3D lado a lado, camada por camada. A seleção em um lado é repetida no outro.$\r$\n$\r$\nOs arquivos da placa e do esquema são abertos somente para leitura e nunca são alterados.$\r$\n$\r$\nNão é necessário ser administrador." "Dieses Programm zeigt den Schaltplan und die Leiterplatte in 3D nebeneinander, Lage für Lage. Eine Auswahl auf der einen Seite wird auf der anderen wiederholt.$\r$\n$\r$\nDie Leiterplatten- und Schaltplandateien werden nur zum Lesen geöffnet und nie verändert.$\r$\n$\r$\nAdministratorrechte sind nicht erforderlich."
!insertmacro TEXTO ABRIR "Open ${NOME}" "Abrir o ${NOME}" "${NOME} öffnen"
!insertmacro TEXTO PROGRAMA "Program" "Programa" "Programm"
!insertmacro TEXTO ATALHO "Desktop shortcut" "Atalho na área de trabalho" "Desktopverknüpfung"

Section "$(PROGRAMA)" S1
  SectionIn RO
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\app"
  RMDir /r "$INSTDIR\runtime"
  File /r "${PALCO}/app"
  File /r "${RUNTIME}"
  File "${PALCO}/BordAnalizer3D.exe"
  CreateDirectory "$SMPROGRAMS\${NOME}"
  CreateShortcut "$SMPROGRAMS\${NOME}\${NOME}.lnk" "$INSTDIR\BordAnalizer3D.exe"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  WriteRegStr HKCU "${CHAVE}" "DisplayName" "${NOME}"
  WriteRegStr HKCU "${CHAVE}" "DisplayVersion" "${VERSAO}"
  WriteRegStr HKCU "${CHAVE}" "DisplayIcon" "$INSTDIR\BordAnalizer3D.exe"
  WriteRegStr HKCU "${CHAVE}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegDWORD HKCU "${CHAVE}" "NoModify" 1
  WriteRegDWORD HKCU "${CHAVE}" "NoRepair" 1
SectionEnd
Section "$(ATALHO)" S2
  CreateShortcut "$DESKTOP\${NOME}.lnk" "$INSTDIR\BordAnalizer3D.exe"
SectionEnd

Section "Uninstall"
  RMDir /r "$INSTDIR\app"
  RMDir /r "$INSTDIR\runtime"
  Delete "$INSTDIR\BordAnalizer3D.exe"
  Delete "$INSTDIR\Desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NOME}\${NOME}.lnk"
  RMDir "$SMPROGRAMS\${NOME}"
  Delete "$DESKTOP\${NOME}.lnk"
  DeleteRegKey HKCU "${CHAVE}"
SectionEnd
