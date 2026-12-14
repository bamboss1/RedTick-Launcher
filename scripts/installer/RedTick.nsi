Unicode true
ManifestSupportedOS all
RequestExecutionLevel user
SetCompressor /SOLID zlib
Name "RedTick Launcher"
Caption "RedTick Launcher ${VERSION}"
BrandingText "RedTick Launcher  ${VERSION}"
InstallColors F2F2F2 303030
OutFile "artifacts\RedTick-v${VERSION}-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\RedTick Launcher"
VIProductVersion "${NUMERIC}"
VIAddVersionKey "ProductName" "RedTick Launcher"
VIAddVersionKey "FileDescription" "RedTick Launcher 安装程序"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "RedTick Launcher contributors"
VIAddVersionKey "OriginalFilename" "RedTick-v${VERSION}-Windows-x64-Setup.exe"
!include MUI2.nsh
!include x64.nsh
!include WinVer.nsh
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\local.redtick.launcher"
!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_BGCOLOR "252525"
!define MUI_TEXTCOLOR "F2F2F2"
!define MUI_WELCOMEFINISHPAGE_BITMAP "banner.bmp"
!define MUI_WELCOMEPAGE_TITLE "安装 RedTick Launcher$\r$\n${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "安装到当前用户目录，并创建开始菜单快捷方式。$\r$\n$INSTDIR$\r$\n$\r$\n不含游戏、Java 或账号。升级前请先退出游戏和启动器，备份数据并卸载旧程序。$\r$\n$\r$\n非 Minecraft 官方产品，未经 Mojang 或 Microsoft 认可。"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeAccent
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "RedTick Launcher 已安装"
!define MUI_FINISHPAGE_TEXT "请从开始菜单打开 RedTick Launcher。$\r$\n$\r$\n安装目录的 README.txt 提供首次使用说明。帮助与隐私说明位于 docs 文件夹。$\r$\n$\r$\n卸载时将保留本地游戏、存档及配置。"
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "卸载启动器和开始菜单快捷方式，保留游戏、配置、存档和备份。请先退出游戏和启动器。"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function WelcomeAccent
    SetCtlColors $mui.WelcomePage.Title "FF9999" "252525"
FunctionEnd

; Only operate on the installer's dedicated current-user directory.
!macro SafeDirectory PATH
    System::Call 'kernel32::GetFileAttributesW(w "${PATH}") i.r1'
    ${If} $1 != -1
        IntOp $2 $1 & 0x410
        ; LogicLib != compares strings. IntOp returns 16 in decimal.
        ${If} $2 != 16
            MessageBox MB_ICONSTOP "目标目录不可用或含链接。请检查安装位置。" /SD IDOK
            Abort
        ${EndIf}
    ${EndIf}
!macroend
!macro RequireMarker FAIL
    ; Do not accept a truncated, linked or foreign installation marker.
    System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR\RTL.portable") i.r1'
    IntOp $2 $1 & 0x410
    IntCmp $2 0 +2
    Goto ${FAIL}
    ClearErrors
    FileOpen $0 "$INSTDIR\RTL.portable" r
    IfErrors ${FAIL}
    FileSeek $0 0 END $2
    FileSeek $0 0 SET
    FileRead $0 $1
    FileClose $0
    IfErrors ${FAIL}
    StrCmp $2 "9" 0 ${FAIL}
    StrCmpS $1 "RedTick-1" 0 ${FAIL}
!macroend
!macro CheckLocation
    SetShellVarContext current
    SetRegView 64
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\RedTick Launcher"
    !insertmacro SafeDirectory "$LOCALAPPDATA\Programs"
    !insertmacro SafeDirectory "$INSTDIR"
    !insertmacro SafeDirectory "$INSTDIR\docs"
    !insertmacro SafeDirectory "$INSTDIR\data"
    !insertmacro SafeDirectory "$INSTDIR\logs"
    !insertmacro SafeDirectory "$SMPROGRAMS"
!macroend

Function .onInit
    !insertmacro CheckLocation
    ${IfNot} ${AtLeastWin10}
    ${OrIfNot} ${IsNativeAMD64}
        MessageBox MB_ICONSTOP "需要 Windows 10 或 11 x64。" /SD IDOK
        Abort
    ${EndIf}
    ReadRegStr $1 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
    ${If} $1 == ""
    ${OrIf} $1 == "0.0.0.0"
        ReadRegStr $1 HKCU "SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
        ${If} $1 == ""
        ${OrIf} $1 == "0.0.0.0"
            MessageBox MB_ICONSTOP "未检测到 WebView2 运行时。请从微软官网下载 Evergreen Runtime 后再安装。$\r$\nhttps://developer.microsoft.com/microsoft-edge/webview2/" /SD IDOK
            Abort
        ${EndIf}
    ${EndIf}
FunctionEnd

Section "RedTick Launcher"
    !insertmacro CheckLocation
    ReadRegStr $0 HKCU "${UNKEY}" "InstallLocation"
    StrCmp $0 "" 0 occupied
    IfFileExists "$INSTDIR\RedTick.exe" occupied
    IfFileExists "$INSTDIR\Uninstall.exe" occupied
    IfFileExists "$INSTDIR\README.txt" occupied
    IfFileExists "$INSTDIR\LICENSE" occupied
    IfFileExists "$INSTDIR\Update-RedTick.ps1" occupied
    IfFileExists "$INSTDIR\docs\LICENSES.md" occupied
    IfFileExists "$INSTDIR\docs\THIRD_PARTY.md" occupied
    IfFileExists "$INSTDIR\docs\HELP.md" occupied
    IfFileExists "$INSTDIR\docs\PRIVACY.md" occupied
    IfFileExists "$SMPROGRAMS\RedTick Launcher.lnk" occupied
    IfFileExists "$INSTDIR\RTL.portable" check_marker
    IfFileExists "$INSTDIR\*.*" occupied
    Goto extract
check_marker:
    !insertmacro RequireMarker occupied
    Goto extract
occupied:
    MessageBox MB_ICONSTOP "安装位置或快捷方式已存在。请备份数据并使用原有的卸载程序，或选择独立的便携版。" /SD IDOK
    Abort
extract:
    SetOverwrite off
    ClearErrors
    SetOutPath "$INSTDIR"
    IfFileExists "$INSTDIR\RTL.portable" +2
    File "RTL\RTL.portable"
    File "RTL\README.txt"
    File "RTL\LICENSE"
    File "RTL\Update-RedTick.ps1"
    SetOutPath "$INSTDIR\docs"
    File "RTL\docs\LICENSES.md"
    File "RTL\docs\THIRD_PARTY.md"
    File "RTL\docs\HELP.md"
    File "RTL\docs\PRIVACY.md"
    SetOutPath "$INSTDIR"
    File "RTL\RedTick.exe"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    IfErrors failed
    CreateShortcut "$SMPROGRAMS\RedTick Launcher.lnk" "$INSTDIR\RedTick.exe"
    WriteRegStr HKCU "${UNKEY}" "DisplayName" "RedTick Launcher"
    WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\RedTick.exe"
    WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
    IfErrors failed done
failed:
    MessageBox MB_ICONSTOP "安装未完成。请检查磁盘和写入权限，保留目录并另用便携版。" /SD IDOK
    Abort
done:
SectionEnd

Section "Uninstall"
    !insertmacro CheckLocation
    ReadRegStr $0 HKCU "${UNKEY}" "InstallLocation"
    StrCmp $0 "$INSTDIR" 0 failed
    !insertmacro RequireMarker failed
    IfFileExists "$INSTDIR\data\launcher.lock" 0 remove
    ClearErrors
    FileOpen $0 "$INSTDIR\data\launcher.lock" r
    IfErrors failed
    FileClose $0
remove:
    ClearErrors
    Delete "$INSTDIR\RedTick.exe"
    IfErrors failed
    Delete "$INSTDIR\README.txt"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\Update-RedTick.ps1"
    Delete "$INSTDIR\docs\LICENSES.md"
    Delete "$INSTDIR\docs\THIRD_PARTY.md"
    Delete "$INSTDIR\docs\HELP.md"
    Delete "$INSTDIR\docs\PRIVACY.md"
    Delete "$SMPROGRAMS\RedTick Launcher.lnk"
    IfErrors failed
    DeleteRegKey HKCU "${UNKEY}"
    Delete "$INSTDIR\Uninstall.exe"
    IfErrors failed done
failed:
    MessageBox MB_ICONSTOP "卸载未完成。请检查安装目录、权限及占用情况，退出游戏和启动器后重试。数据目录未删除。" /SD IDOK
    Abort
done:
SectionEnd
