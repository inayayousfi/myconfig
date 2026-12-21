# Prints the state lists of the Windows guest in the form that test/vm/src/snapshot.rs reads.
# It runs in Windows PowerShell over SSH as the test account, which is an administrator.
#
# Program versions are left out: the installer upgrades packages, and removing a module does
# not downgrade what it upgraded.

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false

function Write-Entry([string] $Key, [string] $Value) {
    if ($Value) { [Console]::Out.WriteLine("$Key`t$Value") } else { [Console]::Out.WriteLine($Key) }
}

function Format-RegistryValue($Key, [string] $Name) {
    $kind = $Key.GetValueKind($Name)
    $data = $Key.GetValue($Name, $null, 'DoNotExpandEnvironmentNames')
    if ($data -is [byte[]]) { $data = ($data | ForEach-Object { $_.ToString('x2') }) -join '' }
    elseif ($data -is [array]) { $data = $data -join '|' }
    "$kind $data"
}

function Write-RegistryArea([string] $Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return }
    $keys = @(Get-Item -LiteralPath $Path) + @(Get-ChildItem -LiteralPath $Path -Recurse -ErrorAction SilentlyContinue)
    foreach ($key in $keys) {
        $name = $key.Name
        Write-Entry $name 'key'
        foreach ($value in $key.GetValueNames()) {
            Write-Entry "$name\$value" (Format-RegistryValue $key $value)
        }
    }
}

[Console]::Out.WriteLine('## programs')
$uninstall = @(
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall',
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
)
foreach ($path in $uninstall) {
    if (-not (Test-Path -LiteralPath $path)) { continue }
    foreach ($key in Get-ChildItem -LiteralPath $path) {
        $display = $key.GetValue('DisplayName')
        if ($display) { Write-Entry $display } else { Write-Entry $key.PSChildName }
    }
}

# The areas that the Windows modules change, and where programs register themselves to start.
[Console]::Out.WriteLine('## registry')
$areas = @(
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced',
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Search',
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run',
    'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts',
    'HKCU:\Software\Policies',
    'HKCU:\Console',
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run',
    'HKLM:\SOFTWARE\Policies'
)
foreach ($area in $areas) { Write-RegistryArea $area }

# The taskbar auto-hide state, which Explorer keeps in bit 0 of byte 8 of the StuckRects3
# Settings value. The rest of that value holds the taskbar position and size, which Explorer
# rewrites by itself, so only the auto-hide bit is listed.
[Console]::Out.WriteLine('## taskbar')
$stuckRects = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3'
$settings = (Get-ItemProperty -LiteralPath $stuckRects -Name Settings -ErrorAction SilentlyContinue).Settings
if ($settings -is [byte[]] -and $settings.Length -gt 8) {
    Write-Entry 'auto-hide' ([string] [bool] ($settings[8] -band 1))
} else {
    Write-Entry 'auto-hide' 'unset'
}

[Console]::Out.WriteLine('## environment')
foreach ($scope in 'User', 'Machine') {
    $variables = [Environment]::GetEnvironmentVariables($scope)
    foreach ($name in $variables.Keys) {
        if ($name -ne 'Path') { Write-Entry "$scope\$name" $variables[$name]; continue }
        # One entry per folder, so a difference names the folder.
        foreach ($folder in $variables[$name] -split ';') {
            if ($folder) { Write-Entry "$scope\Path\$($folder.TrimEnd('\'))" }
        }
    }
}

# The Defender exclusions and the apps that Controlled Folder Access allows.
[Console]::Out.WriteLine('## defender-exclusions')
$preference = Get-MpPreference
foreach ($kind in 'ExclusionPath', 'ExclusionProcess', 'ExclusionExtension', 'ControlledFolderAccessAllowedApplications') {
    foreach ($item in @($preference.$kind)) { if ($item) { Write-Entry "$kind\$item" } }
}

[Console]::Out.WriteLine('## services')
foreach ($service in Get-CimInstance -ClassName Win32_Service) {
    # Windows starts a copy of each per-user service at logon, under a name with a new ending.
    if ($service.Name -match '^(.+)_[0-9a-f]+$' -and (Test-Path "HKLM:\SYSTEM\CurrentControlSet\Services\$($Matches[1])")) { continue }
    Write-Entry $service.Name $service.StartMode
}

[Console]::Out.WriteLine('## wsl-distributions')
$lxss = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Lxss'
if (Test-Path -LiteralPath $lxss) {
    foreach ($key in Get-ChildItem -LiteralPath $lxss) {
        $name = $key.GetValue('DistributionName')
        if ($name) { Write-Entry $name }
    }
}

# The user profile and the Public and Default profiles, whose desktops the shared desktop
# module changes. Folders that are reparse points, such as the old "Application Data"
# junctions, are listed without being entered, so no folder is listed twice. A file that
# cannot be read, such as a registry hive in use, is listed as unreadable.
[Console]::Out.WriteLine('## files')
$folders = New-Object System.Collections.Stack
foreach ($root in $env:USERPROFILE, $env:PUBLIC, (Join-Path (Split-Path -Parent $env:USERPROFILE) 'Default')) {
    $folders.Push((Get-Item -LiteralPath $root -Force))
}
# The files are hashed at the same time, because an installed system holds about 100,000.
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Security.Cryptography;
using System.Threading.Tasks;

public static class InayosFiles {
    public static string[] Hash(string[] paths) {
        var hashes = new string[paths.Length];
        Parallel.For(0, paths.Length, i => {
            try {
                using (var stream = new FileStream(paths[i], FileMode.Open, FileAccess.Read,
                    FileShare.ReadWrite | FileShare.Delete, 1 << 20))
                using (var sha256 = SHA256.Create())
                    hashes[i] = BitConverter.ToString(sha256.ComputeHash(stream)).Replace("-", "").ToLowerInvariant();
            } catch (Exception) {
                hashes[i] = "unreadable";
            }
        });
        return hashes;
    }
}
'@
$files = New-Object System.Collections.Generic.List[string]
while ($folders.Count -gt 0) {
    $folder = $folders.Pop()
    Write-Entry $folder.FullName 'directory'
    try { $children = $folder.GetFileSystemInfos() } catch { continue }
    foreach ($child in $children) {
        if ($child -is [System.IO.DirectoryInfo]) {
            if ($child.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
                Write-Entry $child.FullName 'link'
            } else {
                $folders.Push($child)
            }
            continue
        }
        # The cycle allows any change of these disks, which are tens of gigabytes to read.
        if ($child.FullName -like "$env:LOCALAPPDATA\wsl\*.vhdx" -or $child.FullName -like "$env:LOCALAPPDATA\Temp\*.vhdx") {
            Write-Entry $child.FullName 'virtual disk'
            continue
        }
        $files.Add($child.FullName)
    }
}
$hashes = [InayosFiles]::Hash($files.ToArray())
for ($i = 0; $i -lt $hashes.Length; $i++) { Write-Entry $files[$i] $hashes[$i] }
