# 一键构建 dbManer（Windows PowerShell 5.1+ / PowerShell 7+）
# 功能与 build.sh 等价：前端构建与测试 -> Rust 质量门槛 -> release 单文件可执行程序。
# 用法：
#   .\build.ps1              # 使用 Cargo.toml 版本号
#   .\build.ps1 v1.2.3       # 将指定版本注入 dbManer --version
#   .\build.ps1 -Version v1.2.3
#   powershell -ExecutionPolicy Bypass -File .\build.ps1
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Version = $env:DBMANER_BUILD_VERSION
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $Root
# 优先使用 npm.cmd，避免某些机器上 PowerShell 执行策略拦截 npm.ps1。
$Npm = if (Get-Command npm.cmd -ErrorAction SilentlyContinue) { 'npm.cmd' } else { 'npm' }

function Write-Step {
    param([string]$Title)
    Write-Host ''
    Write-Host "====> $Title" -ForegroundColor Cyan
}

function Invoke-Checked {
    param(
        [string]$Title,
        [scriptblock]$Action
    )
    Write-Host "-> $Title"
    & $Action
    if ($LASTEXITCODE -ne 0) {
        Write-Host "步骤失败：$Title（退出码 $LASTEXITCODE）" -ForegroundColor Red
        exit $LASTEXITCODE
    }
}

# Git Bash / MSYS 的 usr\bin 中也包含 link.exe（coreutils link），会抢占 MSVC 的
# link.exe，导致所有 Rust build script 报 "link: extra operand"。先从 PATH 移除。
function Remove-GitCoreutilsFromPath {
    $entries = $env:PATH -split ';' | Where-Object {
        $_ -and $_ -notmatch '(Git|PortableGit|msys64)[\\/](usr\\bin|mingw64\\bin)'
    }
    $env:PATH = $entries -join ';'
}

function Test-MsvcLinker {
    $cmd = Get-Command link.exe -ErrorAction SilentlyContinue
    return ($null -ne $cmd -and $cmd.Source -notmatch '\\usr\\bin\\|\\mingw64\\bin\\|PortableGit')
}

# 即使 vcvars64.bat 未能自动识别 Windows SDK（例如受限环境无法执行 reg.exe），
# 也显式把 SDK 的 LIB / INCLUDE / bin 补进环境，避免 LNK1181 kernel32.lib 或找不到 rc.exe。
function Add-WindowsSdkEnvironment {
    $sdkRoot = $null
    if ($env:WindowsSdkDir) { $sdkRoot = $env:WindowsSdkDir.TrimEnd('\') }
    $pfx86 = ${env:ProgramFiles(x86)}
    if (-not $pfx86) { $pfx86 = $env:ProgramFiles }
    if (-not $sdkRoot -or -not (Test-Path -LiteralPath $sdkRoot)) {
        $sdkRoot = Join-Path $pfx86 'Windows Kits\10'
    }
    if (-not (Test-Path -LiteralPath $sdkRoot)) { return }
    $libRoot = Join-Path $sdkRoot 'Lib'
    $sdkVersion = Get-ChildItem -LiteralPath $libRoot -Directory -ErrorAction SilentlyContinue |
        Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'um\x64\kernel32.lib') } |
        Sort-Object Name -Descending |
        Select-Object -First 1
    if (-not $sdkVersion) { return }
    $ver = $sdkVersion.Name

    $addLib = @(
        (Join-Path $sdkRoot "Lib\$ver\um\x64"),
        (Join-Path $sdkRoot "Lib\$ver\ucrt\x64")
    ) | Where-Object { Test-Path -LiteralPath $_ }
    $libEntries = @($env:LIB -split ';' | Where-Object { $_ })
    foreach ($entry in $addLib) {
        if ($libEntries -notcontains $entry) { $libEntries += $entry }
    }
    $env:LIB = $libEntries -join ';'

    $addInclude = @(
        (Join-Path $sdkRoot "Include\$ver\ucrt"),
        (Join-Path $sdkRoot "Include\$ver\shared"),
        (Join-Path $sdkRoot "Include\$ver\um"),
        (Join-Path $sdkRoot "Include\$ver\winrt")
    ) | Where-Object { Test-Path -LiteralPath $_ }
    $incEntries = @($addInclude) + @($env:INCLUDE -split ';' | Where-Object { $_ })
    $env:INCLUDE = ($incEntries | Select-Object -Unique) -join ';'

    $sdkBin = Join-Path $sdkRoot "bin\$ver\x64"
    if ((Test-Path -LiteralPath $sdkBin) -and ($env:PATH -split ';' -notcontains $sdkBin)) {
        $env:PATH = "$sdkBin;$env:PATH"
    }
    if (Test-Path -LiteralPath (Join-Path $sdkBin 'rc.exe')) {
        $env:DBMANER_RC_TOOLKIT_PATH = $sdkBin
    }
    $env:WindowsSdkDir = "$sdkRoot\"
    $env:WindowsSDKLibVersion = "$ver\"
    $env:WindowsSDKVersion = "$ver\"
}

function Test-WindowsSdkLibs {
    return @($env:LIB -split ';' | Where-Object {
        $_ -and (Test-Path -LiteralPath (Join-Path $_ 'kernel32.lib'))
    }).Count -gt 0
}

function Initialize-MsvcToolchain {
    Remove-GitCoreutilsFromPath
    if (Test-MsvcLinker) {
        Add-WindowsSdkEnvironment
        return
    }

    Write-Host '正在查找 Visual Studio C++ 构建工具…'
    $programFilesX86 = ${env:ProgramFiles(x86)}
    if (-not $programFilesX86) { $programFilesX86 = $env:ProgramFiles }
    $vswhere = Join-Path $programFilesX86 'Microsoft Visual Studio\Installer\vswhere.exe'
    $installPath = $null
    if (Test-Path -LiteralPath $vswhere) {
        $installPath = (& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath |
            Select-Object -First 1)
    }
    if (-not $installPath) {
        Write-Host ''
        Write-Host '未找到 MSVC C++ 构建工具（Microsoft link.exe）。' -ForegroundColor Red
        Write-Host '当前 Rust 默认工具链为 x86_64-pc-windows-msvc，编译依赖的 build script 需要 Visual Studio Build Tools。' -ForegroundColor Yellow
        Write-Host '请先安装（勾选“使用 C++ 的桌面开发”）：' -ForegroundColor Yellow
        Write-Host '  以管理员身份打开 PowerShell 后执行：' -ForegroundColor Yellow
        Write-Host '  winget install --id Microsoft.VisualStudio.2022.BuildTools --exact --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"' -ForegroundColor Yellow
        Write-Host '若安装弹窗询问 UAC，请点击“是”（返回码 1602 表示 UAC 被拒绝）。' -ForegroundColor Yellow
        Write-Host '也可访问 https://visualstudio.microsoft.com/visual-cpp-build-tools/ 安装后重新打开终端运行 .\build.ps1' -ForegroundColor Yellow
        exit 1
    }

    $vcvars = Join-Path $installPath 'VC\Auxiliary\Build\vcvars64.bat'
    if (-not (Test-Path -LiteralPath $vcvars)) {
        Write-Host "未找到 vcvars64.bat：$vcvars" -ForegroundColor Red
        exit 1
    }
    Write-Host "加载 MSVC 环境：$vcvars"
    $vars = & cmd.exe /c "`"$vcvars`" >nul 2>&1 && set"
    if ($LASTEXITCODE -ne 0) {
        Write-Host '加载 MSVC 环境失败。' -ForegroundColor Red
        exit $LASTEXITCODE
    }
    foreach ($line in $vars) {
        if ($line -match '^([^=]+)=(.*)$') {
            $name = $Matches[1]
            $value = $Matches[2]
            if ($name -ieq 'PATH') {
                $env:PATH = $value
            }
            else {
                [Environment]::SetEnvironmentVariable($name, $value, 'Process')
            }
        }
    }
    Add-WindowsSdkEnvironment
    if (-not (Test-MsvcLinker)) {
        Write-Host 'MSVC 环境加载后仍找不到 link.exe，请检查 Visual Studio 安装。' -ForegroundColor Red
        exit 1
    }
    if (-not (Test-WindowsSdkLibs)) {
        Write-Host ''
        Write-Host '未找到 Windows SDK 链接库（kernel32.lib）。' -ForegroundColor Red
        Write-Host '请在 Visual Studio Installer 中修改 Build Tools，勾选 Windows 11 SDK（或“使用 C++ 的桌面开发”）。' -ForegroundColor Yellow
        exit 1
    }
}

Write-Step '检查 Windows 构建环境'
Initialize-MsvcToolchain

Write-Step '构建并测试前端'
Push-Location (Join-Path $Root 'web')
try {
    Invoke-Checked "$Npm ci" { & $Npm ci }
    Invoke-Checked "$Npm run build" { & $Npm run build }
    Invoke-Checked "$Npm test" { & $Npm test }
}
finally {
    Pop-Location
}

Write-Step '检查 Rust 代码格式'
Invoke-Checked 'cargo fmt --check' { cargo fmt --check }

Write-Step '运行 Clippy'
Invoke-Checked 'cargo clippy --all-targets -- -D warnings' { cargo clippy --all-targets -- -D warnings }

Write-Step '运行 Rust 测试'
Invoke-Checked 'cargo test' { cargo test }

Write-Step '编译 release 可执行文件'
if ($Version) {
    $env:DBMANER_BUILD_VERSION = $Version.Trim()
    Write-Host "注入版本号: $($env:DBMANER_BUILD_VERSION)"
}
Invoke-Checked 'cargo build --release' { cargo build --release }

Write-Step '构建完成'
$Exe = Join-Path $Root 'target\release\dbManer.exe'
if (-not (Test-Path -LiteralPath $Exe)) {
    Write-Host "未找到构建产物：$Exe" -ForegroundColor Red
    exit 1
}
$Item = Get-Item -LiteralPath $Exe
$SizeMb = [math]::Round($Item.Length / 1MB, 2)
Write-Host ("{0}  ({1} MB)" -f $Item.FullName, $SizeMb)
Write-Host "可执行文件: $($Item.FullName)"
Write-Host "运行示例:   `"$($Item.FullName)`""
