; Clash Verge Cust NSIS 安装脚本
; 调用: makensis /DVERSION=2.6.1 /DARCH=x64 /DDIST=dist scripts\installer.nsh
; DIST 目录需包含: clash-verge-cust.exe, verge-mihomo.exe, icon.ico, resources\

Unicode true
!include "MUI2.nsh"
!include "x64.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef ARCH
  !define ARCH "x64"
!endif
!ifndef DIST
  !define DIST "dist"
!endif

Name "Clash Verge Cust ${VERSION}"
OutFile "${DIST}\Clash.Verge.Rust_${VERSION}_${ARCH}-setup.exe"
InstallDir "$PROGRAMFILES64\Clash Verge Cust"
InstallDirRegKey HKLM "Software\ClashVergeCust" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
ShowInstDetails show

!define MUI_ABORTWARNING
!define MUI_ICON "${DIST}\icon.ico"
!define MUI_UNICON "${DIST}\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\clash-verge-cust.exe"
!define MUI_FINISHPAGE_RUN_TEXT "启动 Clash Verge Cust"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Section "Clash Verge Cust" SEC01
  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "${DIST}\clash-verge-cust.exe"
  File "${DIST}\verge-mihomo.exe"
  File "${DIST}\cv-service.exe"
  File /r "${DIST}\resources\*.*"

  CreateDirectory "$SMPROGRAMS\Clash Verge Cust"
  CreateShortcut "$SMPROGRAMS\Clash Verge Cust\Clash Verge Cust.lnk" "$INSTDIR\clash-verge-cust.exe"
  CreateShortcut "$SMPROGRAMS\Clash Verge Cust\卸载 Uninstall.lnk" "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\Clash Verge Cust.lnk" "$INSTDIR\clash-verge-cust.exe"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "Software\ClashVergeCust" "InstallDir" $INSTDIR
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\ClashVergeCust" "DisplayName" "Clash Verge Cust"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\ClashVergeCust" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\ClashVergeCust" "DisplayIcon" "$INSTDIR\clash-verge-cust.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\ClashVergeCust" "Publisher" "ClashVergeCust"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\ClashVergeCust" "UninstallString" "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
  ; 结束进程（忽略失败）；若装过服务模式则先卸载服务
  nsExec::Exec 'taskkill /F /IM clash-verge-cust.exe'
  nsExec::Exec 'taskkill /F /IM verge-mihomo.exe'
  nsExec::Exec '"$INSTDIR\cv-service.exe" --uninstall'
  nsExec::Exec 'taskkill /F /IM cv-service.exe'
  Sleep 500

  Delete "$DESKTOP\Clash Verge Cust.lnk"
  RMDir /r "$SMPROGRAMS\Clash Verge Cust"
  Delete "$INSTDIR\clash-verge-cust.exe"
  Delete "$INSTDIR\verge-mihomo.exe"
  Delete "$INSTDIR\cv-service.exe"
  RMDir /r "$INSTDIR\resources"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  ; 用户数据（%APPDATA%\clash-verge-cust）保留，由用户自行删除
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\ClashVergeCust"
  DeleteRegKey HKLM "Software\ClashVergeCust"
SectionEnd
