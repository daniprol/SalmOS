# Installs SalmOS for you alone, without admin rights, beside everything that you have:
#
#   irm https://raw.githubusercontent.com/daniprol/salmos/main/install.ps1 | iex
#
# The same command updates it, and so does `salmos update`. To remove it, open Settings > Apps, as for
# every other program. To give it an option, such as a version, write it like this:
#
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/daniprol/salmos/main/install.ps1))) -Version 0.2.0
#
#   %LOCALAPPDATA%\Programs\SalmOS   the program. It is added to your PATH
#   Start menu > SalmOS              the way to open it
#
# Your own files are in SalmOS in your user folder and in %LOCALAPPDATA%\SalmOS. This script never
# touches them. To download from another place, such as a folder of your own, set SALMOS_FROM.
# This file has only ASCII letters, because the PowerShell of Windows reads others wrongly.

param(
    [string]$Version = 'latest',
    # Ask nothing. It also asks nothing when nobody can answer.
    [switch]$NoQuestions,
    [switch]$Uninstall,
    # The process of `salmos update`, which waits for this script.
    [int]$Updater
)

# Everything is in one block, so that nothing stays behind in the PowerShell that runs it.
& {
    param($wanted, $noQuestions, $uninstall, $updater)
    $ErrorActionPreference = 'Stop'

    $releases = $env:SALMOS_FROM
    if (-not $releases) { $releases = 'https://github.com/daniprol/salmos/releases' }
    $archive = 'salmos-windows-x86_64.zip'
    $program = Join-Path $env:LOCALAPPDATA 'Programs\SalmOS'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'SalmOS.lnk'
    $icon = Join-Path ([Environment]::GetFolderPath('Desktop')) 'SalmOS.lnk'
    $entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SalmOS'

    $isSeen = -not $env:CI -and -not [Console]::IsOutputRedirected
    $canAsk = $isSeen -and -not $noQuestions -and -not [Console]::IsInputRedirected
    $salmon = $white = $bold = $dim = $plain = ''
    $tick = '-'
    if ($isSeen) { $tick = [string][char]0x221A }
    if ($isSeen -and $Host.UI.SupportsVirtualTerminal -and -not $env:NO_COLOR) {
        $salmon, $white, $bold, $dim, $plain = '38;5;209', '97', '1', '2', '0' | ForEach-Object { "$([char]27)[$($_)m" }
    }

    function Write-Step($text) { Write-Host "  $salmon$tick$plain $text" }
    function Write-Row($name, $text) { Write-Host ('  {0,-15} {1}' -f $name, $text) }

    # Enter means yes. When nobody can answer it means no.
    function Read-Yes($question) {
        if (-not $canAsk) { return $false }
        Write-Host -NoNewline "`n  $salmon?$plain $question $dim[Y/n]$plain "
        (Read-Host) -match '^\s*(y.*)?$'
    }

    # Reads piece by piece, because the bar of the old PowerShell makes a download very slow.
    function Get-Download($address, $file) {
        if (Test-Path -LiteralPath $address) { return Copy-Item -LiteralPath $address $file }
        $answer = [Net.WebRequest]::Create($address).GetResponse()
        $all = $answer.ContentLength
        $from = $answer.GetResponseStream()
        $to = [IO.File]::Create($file)
        try {
            $piece = New-Object byte[] 262144
            $drawn = -1
            while (($count = $from.Read($piece, 0, $piece.Length)) -gt 0) {
                $to.Write($piece, 0, $count)
                $percent = [int][Math]::Floor(100 * $to.Length / [Math]::Max($all, $to.Length))
                if ($isSeen -and $all -gt 1MB -and $percent -ne $drawn) {
                    $bar = ('#' * ($percent / 2.5)).PadRight(40, '.')
                    Write-Host -NoNewline ("`r  $salmon$bar$plain {0,3}%" -f $percent)
                    $drawn = $percent
                }
            }
            if ($drawn -ge 0) { Write-Host -NoNewline "`r$(' ' * 60)`r" }
        } finally {
            $to.Close()
            $answer.Close()
        }
    }

    # Saves the checksums of the release, and returns its address.
    function Find-Release($file) {
        # The first build has no number.
        $places = "$releases/latest/download", "$releases/download/rolling"
        if ($wanted -ne 'latest') { $places = , "$releases/download/v$wanted" }
        foreach ($place in $places) {
            try {
                Get-Download "$place/SHA256SUMS" $file
                return $place
            } catch { $problem = $_ }
        }
        if ($wanted -ne 'latest') { throw "can't find SalmOS $wanted. The versions are on $releases" }
        throw "can't download from ${releases}: $problem"
    }

    # Windows can't replace a program that runs.
    function Assert-Closed {
        $running = Get-Process | Where-Object {
            $_.Path -and $_.Path.StartsWith("$program\") -and $_.Id -ne $updater
        }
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

    function Save-Shortcut($path) {
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($path)
        $link.TargetPath = "$program\salmos-window.exe"
        $link.IconLocation = "$program\salmos.ico"
        $link.WorkingDirectory = $env:USERPROFILE
        $link.Description = 'A desktop where every window is live data'
        $link.Save()
    }

    # Downloads the release and puts it in the place of the old program. Returns its version, or nothing
    # when it is there already.
    function Update-Program($before) {
        # Next to the final place, because a folder can't be moved to another drive.
        $new = "$program-$([guid]::NewGuid())"
        New-Item -ItemType Directory $new | Out-Null
        try {
            $from = Find-Release "$new\SHA256SUMS"
            $checksum = Get-Content "$new\SHA256SUMS" | Where-Object { $_ -match "\s\*?$archive$" }
            if (-not $checksum) { throw "this release has no $archive" }
            if ($before -and (Get-Content "$program\checksum" -ErrorAction SilentlyContinue) -eq $checksum) { return }

            if (-not $isSeen) { Write-Host "  Downloading $archive" }
            Get-Download "$from/$archive" "$new\$archive"
            $size = [Math]::Floor((Get-Item "$new\$archive").Length / 1000000)
            Write-Step "Downloaded $archive, $size MB"
            if (($checksum -split '\s')[0] -ne (Get-FileHash "$new\$archive" -Algorithm SHA256).Hash) {
                throw 'the download is damaged: its checksum is not the published one. Nothing was changed'
            }
            Write-Step 'Checked that it is the published file'
            $ProgressPreference = 'SilentlyContinue'
            Expand-Archive -LiteralPath "$new\$archive" $new
            $version = & "$new\salmos\salmos.exe" --version
            if ($LASTEXITCODE -ne 0) { throw "the program doesn't run here. Nothing was changed" }
            Set-Content "$new\salmos\checksum" $checksum

            # `Move-Item` would leave half of a folder behind when a file in it is in use.
            try {
                # Windows lets a program that runs move to another folder, but its own folder has to stay.
                if ($updater) { [IO.File]::Move("$program\salmos.exe", "$new\running.exe") }
                if (Test-Path -LiteralPath $program) { [IO.Directory]::Move($program, "$new\old") }
                [IO.Directory]::Move("$new\salmos", $program)
            } catch {
                if (Test-Path "$new\old") { [IO.Directory]::Move("$new\old", $program) }
                if (Test-Path "$new\running.exe") { [IO.File]::Move("$new\running.exe", "$program\salmos.exe") }
                throw "can't replace ${program}: $_. Nothing was changed"
            }
            ($version -split ' ')[1]
        } finally {
            Remove-Item -LiteralPath $new -Recurse -Force -ErrorAction SilentlyContinue
            if (Test-Path "$new\running.exe") {
                $last = "Wait-Process $updater -ErrorAction SilentlyContinue; Start-Sleep 1; " +
                    "Remove-Item -Recurse -Force -LiteralPath '$($new -replace "'", "''")'"
                Start-Process powershell -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', $last
            }
        }
    }

    function Install-SalmOS {
        if (-not [Environment]::Is64BitOperatingSystem) { throw 'SalmOS needs a 64-bit Windows' }
        if ([Environment]::OSVersion.Version.Build -lt 17763) {
            throw 'SalmOS needs Windows 10 version 1809 or newer'
        }
        Assert-Closed
        [Net.ServicePointManager]::SecurityProtocol =
            [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

        $before = (Get-ItemProperty $entry -ErrorAction SilentlyContinue).DisplayVersion
        if (-not (Test-Path "$program\salmos.exe")) { $before = $null }
        $about = 'A desktop where every window is live data. It goes into your user folder, for you alone.'
        if ($before) { $about = "You have version $before. Looking for $($wanted -replace 'latest', 'the newest one')." }
        Write-Host "`n  $bold${salmon}SalmOS$plain`n  $dim$about$plain`n"

        $version = Update-Program $before
        if (-not $version) { return Write-Step "That is the one you have. There is nothing to do`n" }
        if ($before -and $before -ne $version) {
            Write-Step "Changed SalmOS $before to $version"
        } else {
            Write-Step "Installed SalmOS $version in $program"
        }

        Save-Shortcut $shortcut
        New-Item $entry -Force | Out-Null
        $values = @{
            DisplayName     = 'SalmOS'
            DisplayVersion  = $version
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
        if (-not $before) {
            Write-Step 'Added it to your Start menu and your PATH'
            if (Read-Yes 'Put an icon on your desktop too?') {
                Save-Shortcut $icon
                Write-Step 'Added the icon'
            }
        }
        Write-Goodbye $version $before
    }

    function Write-Goodbye($version, $before) {
        if ($salmon) {
            # '#' is a full block, '^' the upper half of one and '_' the lower half.
            $fish = '              ___',
                '          _######',
                '       __########_',
                "    _#############_   _##    $plain${bold}SalmOS $version is ready$plain$salmon",
                "   ### ##################    $plain${dim}Every window is live data$plain$salmon",
                '  ^######################',
                "    $white^^############^$salmon   ^##",
                "       $white^^#######^^$plain"
            $fish = $fish -join "`n" -replace '#', [char]0x2588 -replace '\^', [char]0x2580 -replace '_', [char]0x2584
            Write-Host "`n$salmon$fish"
        } else {
            Write-Host "`n  SalmOS $version is ready"
        }
        Write-Host ''
        if ($before) { return }
        Write-Row 'Open it' "from the Start menu, or type ${salmon}salmos$plain"
        Write-Row 'Try the agent' "${salmon}salmos --brain demo$plain"
        if (Test-CanUpdate) { Write-Row 'Update it' "${salmon}salmos update$plain" }
        Write-Row 'Your files' "$env:USERPROFILE\SalmOS"
        if (Read-Yes 'Open SalmOS now?') { Start-Process "$program\salmos-window.exe" -WorkingDirectory $env:USERPROFILE }
        Write-Host ''
    }

    # The first build can't.
    function Test-CanUpdate {
        $ErrorActionPreference = 'Continue'
        & "$program\salmos.exe" update --help 2>$null | Out-Null
        $LASTEXITCODE -eq 0
        $global:LASTEXITCODE = 0
    }

    function Uninstall-SalmOS {
        Assert-Closed
        Set-InPath $false
        foreach ($path in $shortcut, $icon, $entry, $program) {
            if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Recurse -Force }
        }
        Write-Host 'SalmOS is removed. Your files are still there:'
        $own = "$env:USERPROFILE\SalmOS", "$env:USERPROFILE\.SalmOS-trash",
            "$env:LOCALAPPDATA\SalmOS", "$env:APPDATA\salmos"
        $own | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { Write-Host "  $_" }
    }

    try {
        if ($wanted -notmatch '^[0-9a-zA-Z.-]+$') { throw "$wanted is not a version. Write it like 0.2.0" }
        if ($uninstall) { Uninstall-SalmOS } else { Install-SalmOS }
    } catch {
        Write-Host "salmos: $_" -ForegroundColor Red
        # Without a script, `exit` would close the PowerShell of the person.
        if ($PSCommandPath) { exit 1 }
    }
} ($Version -replace '^v', '') $NoQuestions $Uninstall $Updater
