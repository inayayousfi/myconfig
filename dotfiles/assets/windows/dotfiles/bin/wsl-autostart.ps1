# Boots a WSL distribution at logon, so its SSH server stays available. The Startup
# shortcut myconfig-wsl-autostart.lnk runs it hidden. A boot can hang or fail right after
# logon, so each try gets 2 minutes, with up to 10 tries 30 seconds apart. Every try goes
# to %LOCALAPPDATA%\myconfig\wsl-autostart.log, with the output of wsl.exe.
param([Parameter(Mandatory)][string]$Distro)

$folder = Join-Path $env:LOCALAPPDATA 'myconfig'
$log = Join-Path $folder 'wsl-autostart.log'
$null = New-Item -ItemType Directory -Force -Path $folder
$env:WSL_UTF8 = '1'

function Write-Log([string]$message) {
    Add-Content -Path $log -Encoding UTF8 -Value ('{0} {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $message)
}

if ((Test-Path $log) -and (Get-Item $log).Length -gt 1MB) { Remove-Item $log }
Write-Log "logon start: $Distro"
$tries = 10
$out = [IO.Path]::GetTempFileName()
$err = [IO.Path]::GetTempFileName()
try {
    for ($try = 1; $try -le $tries; $try++) {
        # cat /proc/uptime only succeeds once the distribution has booted.
        $process = Start-Process -FilePath wsl.exe -ArgumentList '-d', $Distro, '--exec', 'cat', '/proc/uptime' `
            -WindowStyle Hidden -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
        $null = $process.Handle
        if ($process.WaitForExit(120000)) {
            $code = $process.ExitCode
            $text = ((Get-Content $out, $err -Raw -Encoding UTF8 -ErrorAction SilentlyContinue) -join ' ').Trim()
            Write-Log "try $try exit $code $text"
            if ($code -eq 0) { exit 0 }
        } else {
            $process.Kill()
            Write-Log "try $try timed out after 120 s"
        }
        if ($try -lt $tries) { Start-Sleep -Seconds 30 }
    }
    Write-Log "gave up after $tries tries"
    exit 1
} finally {
    Remove-Item $out, $err -ErrorAction SilentlyContinue
}
