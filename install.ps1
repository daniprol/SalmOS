# Installs SalmOS for you alone, without admin rights, beside everything that you have:
#
#   irm https://raw.githubusercontent.com/daniprol/salmos/main/install.ps1 | iex
#
# The same command updates it. To remove it, open Settings > Apps, as for every other program.
#
#   %LOCALAPPDATA%\Programs\SalmOS   the program. It is added to your PATH
#   Start menu > SalmOS              the way to open it
#
# Your own files are in SalmOS in your user folder and in %LOCALAPPDATA%\SalmOS. This script never
# touches them. For another place to download from, such as a folder of your own, set SALMOS_FROM.

param([switch]$Uninstall)

# Everything is in one block, so that nothing stays behind in the PowerShell that runs it.
& {
    param($Uninstall)
    $ErrorActionPreference = 'Stop'
    # The old PowerShell downloads very slowly while it draws the progress.
    $ProgressPreference = 'SilentlyContinue'

    $from = $env:SALMOS_FROM
    if (-not $from) { $from = 'https://github.com/daniprol/salmos/releases/download/rolling' }
    $archive = 'salmos-windows-x86_64.zip'
    $program = Join-Path $env:LOCALAPPDATA 'Programs\SalmOS'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'SalmOS.lnk'
    $entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SalmOS'

    function Get-Download($name, $file) {
        if (Test-Path -LiteralPath $from) {
            Copy-Item -LiteralPath (Join-Path $from $name) $file
        } else {
            Invoke-WebRequest "$from/$name" -OutFile $file -UseBasicParsing
        }
    }

    # Windows can't replace a program that runs.
    function Assert-Closed {
        $running = Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith("$program\") }
        if ($running) { throw 'SalmOS is open. Close it and try again. Nothing was changed' }
    }

    # Changes only our own part of the PATH, and keeps variables such as %USERPROFILE% in the rest.
    function Set-InPath($isThere) {
        $key = Get-Item 'HKCU:\Environment'
        $old = $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
        $parts = @($old -split ';' | Where-Object { $_ -and $_ -ne $program })
        if ($isThere) { $parts += $program }
        Set-ItemProperty 'HKCU:\Environment' Path ($parts -join ';') -Type ExpandString
        # Windows tells other programs about a change only when it is made in this way.
        [Environment]::SetEnvironmentVariable('SALMOS_INSTALLED', $null, 'User')
    }

    function Install-SalmOS {
        if (-not [Environment]::Is64BitOperatingSystem) { throw 'SalmOS needs a 64-bit Windows' }
        if ([Environment]::OSVersion.Version.Build -lt 17763) {
            throw 'SalmOS needs Windows 10 version 1809 or newer'
        }
        Assert-Closed
        [Net.ServicePointManager]::SecurityProtocol =
            [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

        # Next to the final place, because a folder can't be moved to another drive.
        $new = "$program-$([guid]::NewGuid())"
        New-Item -ItemType Directory $new | Out-Null
        try {
            Write-Host "Downloading $archive"
            Get-Download $archive "$new\$archive"
            Get-Download 'SHA256SUMS' "$new\SHA256SUMS"
            $hash = (Get-FileHash "$new\$archive" -Algorithm SHA256).Hash
            $published = Get-Content "$new\SHA256SUMS" | Where-Object { $_ -match "\s\*?$archive$" }
            if (-not $published -or ($published -split '\s')[0] -ne $hash) {
                throw 'the download is damaged: its checksum is not the published one. Nothing was changed'
            }
            Expand-Archive -LiteralPath "$new\$archive" $new
            $version = & "$new\salmos\salmos.exe" --version
            if ($LASTEXITCODE -ne 0) { throw "the program doesn't run here. Nothing was changed" }

            # `Move-Item` would leave half of a folder behind when a file in it is in use.
            if (Test-Path -LiteralPath $program) { [IO.Directory]::Move($program, "$new\old") }
            try {
                [IO.Directory]::Move("$new\salmos", $program)
            } catch {
                if (Test-Path "$new\old") { [IO.Directory]::Move("$new\old", $program) }
                throw
            }
        } finally {
            Remove-Item -LiteralPath $new -Recurse -Force -ErrorAction SilentlyContinue
        }

        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
        $link.TargetPath = "$program\salmos-window.exe"
        $link.IconLocation = "$program\salmos.ico"
        $link.WorkingDirectory = $env:USERPROFILE
        $link.Description = 'A desktop where every window is live data'
        $link.Save()

        New-Item $entry -Force | Out-Null
        $values = @{
            DisplayName     = 'SalmOS'
            DisplayVersion  = ($version -split ' ')[1]
            DisplayIcon     = "$program\salmos.ico"
            Publisher       = 'SalmOS'
            InstallLocation = $program
            UninstallString = "powershell -NoProfile -ExecutionPolicy Bypass -File `"$program\install.ps1`" -Uninstall"
        }
        $values.Keys | ForEach-Object { Set-ItemProperty $entry $_ $values[$_] }
        Set-ItemProperty $entry NoModify 1 -Type DWord
        Set-ItemProperty $entry NoRepair 1 -Type DWord

        Set-InPath $true
        if (($env:Path -split ';') -notcontains $program) { $env:Path += ";$program" }
        Write-Host "Installed $version. Open SalmOS from the Start menu, or type: salmos"
    }

    function Uninstall-SalmOS {
        Assert-Closed
        Set-InPath $false
        foreach ($path in $shortcut, $entry, $program) {
            if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Recurse -Force }
        }
        Write-Host 'SalmOS is removed. Your files are still there:'
        $own = "$env:USERPROFILE\SalmOS", "$env:USERPROFILE\.SalmOS-trash",
            "$env:LOCALAPPDATA\SalmOS", "$env:APPDATA\salmos"
        $own | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { Write-Host "  $_" }
    }

    if ($Uninstall) { Uninstall-SalmOS } else { Install-SalmOS }
} $Uninstall
