# Installs SalmOS for you alone, without admin rights, beside everything that you have:
#
#   irm https://raw.githubusercontent.com/daniprol/salmos/main/install.ps1 | iex
#
# The same command updates it, and so does `salmos update`. Both ask before they change anything that you
# have. To remove it, use `salmos uninstall`, or Settings > Apps, as for every other program. To give it
# an option, such as a version, write it like this:
#
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/daniprol/salmos/main/install.ps1))) -Version 0.2.0
#
#   %LOCALAPPDATA%\Programs\SalmOS   the program. It is added to your PATH
#   Start menu > SalmOS              the way to open it
#
# Your own files are in SalmOS in your user folder and in %LOCALAPPDATA%\SalmOS. Only an uninstall can
# delete them, and only if you choose that. To download from another place, such as a folder of your own,
# set SALMOS_FROM.
# This file has only ASCII letters, because the PowerShell of Windows reads others wrongly.

param(
    [string]$Version = 'latest',
    # Ask nothing: update at once, and leave out all that is extra.
    [switch]$NoQuestions,
    # Remove it, and ask if your files should stay. The next two answer that.
    [switch]$Uninstall,
    [switch]$KeepFiles,
    [switch]$DeleteFiles,
    # The process of `salmos update` or `salmos uninstall`, which waits for this script.
    [int]$Caller,
    # The settings of Windows started it, in a window that closes when it ends.
    [switch]$InOwnWindow
)

# Everything is in one block, so that nothing stays behind in the PowerShell that runs it.
& {
    param($wanted, $noQuestions, $uninstall, $keepFiles, $deleteFiles, $caller, $inOwnWindow)
    $ErrorActionPreference = 'Stop'

    $releases = $env:SALMOS_FROM
    if (-not $releases) { $releases = 'https://github.com/daniprol/salmos/releases' }
    $archive = 'salmos-windows-x86_64.zip'
    $program = Join-Path $env:LOCALAPPDATA 'Programs\SalmOS'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'SalmOS.lnk'
    $icon = "$([Environment]::GetFolderPath('Desktop'))\SalmOS.lnk"
    # The person's own: the workspace, the bin, the rest, and the names of the keys. The program knows
    # these places too, see crates/os-bin/src/folders.rs and brains.rs.
    $own = [ordered]@{
        "$env:USERPROFILE\SalmOS"       = 'all that you and your apps saved'
        "$env:USERPROFILE\.SalmOS-trash" = 'what you deleted'
        "$env:LOCALAPPDATA\SalmOS"      = 'windows, history, mail, and your own apps and themes'
        "$env:APPDATA\salmos"           = 'the names of your keys and passwords'
    }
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
        Write-Host -NoNewline "`n  ${salmon}?$plain $question $dim[Y/n]$plain "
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

    # Saves the checksums and the version of the release, and returns its address.
    function Find-Release($file) {
        # The first build has no number.
        $places = "$releases/latest/download", "$releases/download/rolling"
        if ($wanted -ne 'latest') { $places = , "$releases/download/v$wanted" }
        foreach ($place in $places) {
            try {
                Get-Download "$place/SHA256SUMS" $file
                # Releases up to 0.2.0 don't have this file.
                try { Get-Download "$place/VERSION" "$file.version" } catch { }
                return $place
            } catch { $problem = $_ }
        }
        if ($wanted -ne 'latest') { throw "can't find SalmOS $wanted. The versions are on $releases" }
        throw "can't download from ${releases}: $problem"
    }

    # The person decides about every change of what they have.
    function Test-Agreed($next, $before) {
        $found = "SalmOS $next"
        if (-not $next -or $next -eq $before) { $found = "another build of SalmOS $next".TrimEnd() }
        Write-Step "Found $found. You have $before"
        if ($next) { Write-Host "    What is in it: $releases/tag/v$next" }
        if ($noQuestions) { return $true }
        if (-not $canAsk) {
            throw 'nobody can answer here, so nothing was changed. To install it without a question, use ' +
                '`salmos update --yes`, or the option -NoQuestions of this script'
        }
        if (Read-Yes 'Install it now?') {
            Write-Host ''
            return $true
        }
        Write-Host "`n  Nothing was changed. You still have SalmOS $before.`n"
        $false
    }

    # Windows can't replace a program that runs.
    function Assert-Closed {
        $running = Get-Process | Where-Object {
            $_.Path -and $_.Path.StartsWith("$program\") -and $_.Id -ne $caller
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

    # Next to the final place, because a folder can't be moved to another drive.
    function New-Folder {
        $new = "$program-$([guid]::NewGuid())"
        New-Item -ItemType Directory $new | Out-Null
        $new
    }

    # Windows and virus scanners can hold a folder for a moment after a program in it has ended.
    function Move-Folder($from, $to) {
        foreach ($try in 1..20) {
            try { return [IO.Directory]::Move($from, $to) } catch {
                if ($try -eq 20) { throw }
                Start-Sleep -Milliseconds 250
            }
        }
    }

    # Moves the program to the folder $new. `Move-Item` would leave half of it behind when a file in it is in use.
    function Move-Program($new) {
        # Windows lets a program that runs move to another folder, but its own folder has to stay.
        if ($caller) { [IO.File]::Move("$program\salmos.exe", "$new\running.exe") }
        if (Test-Path -LiteralPath $program) { Move-Folder $program "$new\old" }
    }

    function Restore-Program($new) {
        if (Test-Path "$new\old") { Move-Folder "$new\old" $program }
        if (Test-Path "$new\running.exe") { [IO.File]::Move("$new\running.exe", "$program\salmos.exe") }
    }

    # Deletes the folder $new. A program in it that still runs goes when it has ended.
    function Remove-Folder($new) {
        Remove-Item -LiteralPath $new -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path "$new\running.exe") {
            $last = "Wait-Process $caller -ErrorAction SilentlyContinue; Start-Sleep 1; " +
                "Remove-Item -Recurse -Force -LiteralPath '$($new -replace "'", "''")'"
            Start-Process powershell -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', $last
        }
    }

    # Downloads the release and puts it in the place of the old program. Returns its version, or nothing
    # when nothing was changed.
    function Update-Program($before) {
        $new = New-Folder
        try {
            $from = Find-Release "$new\SHA256SUMS"
            $checksum = Get-Content "$new\SHA256SUMS" | Where-Object { $_ -match "\s\*?$archive$" }
            if (-not $checksum) { throw "this release has no $archive" }
            if ($before -and (Get-Content "$program\checksum" -ErrorAction SilentlyContinue) -eq $checksum) {
                Write-Step "That is the one you have. There is nothing to do`n"
                return
            }
            $next = $wanted -replace '^latest$', ''
            if (-not $next -and (Test-Path "$new\SHA256SUMS.version")) {
                $next = (Get-Content "$new\SHA256SUMS.version" -Raw) -replace '[^0-9a-zA-Z.-]', ''
            }
            if ($before -and -not (Test-Agreed $next $before)) { return }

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

            try {
                Move-Program $new
                Move-Folder "$new\salmos" $program
            } catch {
                Restore-Program $new
                throw "can't replace ${program}: $_. Nothing was changed"
            }
            ($version -split ' ')[1]
        } finally {
            Remove-Folder $new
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
        $about = 'A desktop where every window is live data. It goes into your user folder.'
        if ($before) { $about = "You have version $before. Looking for $($wanted -replace 'latest', 'the newest one')." }
        Write-Host "`n  $bold${salmon}SalmOS$plain`n  $dim$about$plain`n"

        $version = Update-Program $before
        if (-not $version) { return }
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
            UninstallString = "powershell -NoProfile -ExecutionPolicy Bypass -File `"$program\install.ps1`" -Uninstall -InOwnWindow"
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
        if (-not (Test-Path $program) -and -not (Test-Path $entry) -and -not (Get-OwnFiles)) {
            return Write-Host 'SalmOS is not on this computer.'
        }
        Assert-Closed
        Write-Host "`n  $bold${salmon}Remove SalmOS$plain"
        $deletes = $deleteFiles
        if (-not $keepFiles -and -not $deleteFiles -and $canAsk) {
            $choice = Read-Choice
            if (-not $choice) { return Write-Host "`n  Nothing was changed.`n" }
            $deletes = $choice -eq 'delete'
        }

        $new = New-Folder
        try {
            try { Move-Program $new } catch {
                Restore-Program $new
                throw "can't remove ${program}: $_. Nothing was changed"
            }
            if ($deletes) { Remove-Keys (Get-Item "$new\running.exe", "$new\old\salmos.exe" -ErrorAction SilentlyContinue) }
        } finally {
            Remove-Folder $new
        }
        Set-InPath $false
        foreach ($path in $shortcut, $icon, $entry) {
            if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Recurse -Force }
        }
        Write-Host ''
        Write-Step 'Removed SalmOS'
        if ($deletes) {
            # `Remove-Item` of the old PowerShell can follow a link to another folder. This doesn't.
            Get-OwnFiles | ForEach-Object { cmd /c "rd /s /q `"$_`"" }
            if (Get-OwnFiles) {
                Write-Host "`n  These files could not be deleted. Is one of them open?"
                Show-OwnFiles
                throw 'some of your files are still there'
            }
            Write-Step 'Deleted your files'
        } elseif (Get-OwnFiles) {
            Write-Host "`n  Your files are still here, and SalmOS finds them if you install it again:"
            Show-OwnFiles
        }
        Write-Host ''
    }

    function Get-OwnFiles { $own.Keys | Where-Object { Test-Path -LiteralPath $_ } }

    function Show-OwnFiles { Get-OwnFiles | ForEach-Object { Write-Host "    $_  $dim$($own[$_])$plain" } }

    # Returns 'keep' or 'delete', or nothing when the person doesn't want to remove it.
    function Read-Choice {
        if (-not (Get-OwnFiles)) {
            if (Read-Yes 'Remove it now?') { 'keep' }
            return
        }
        Write-Host "`n  Your files:"
        Show-OwnFiles
        Write-Host "`n    ${salmon}1$plain  Remove SalmOS and keep my files"
        Write-Host "    ${salmon}2$plain  Remove SalmOS and delete my files"
        Write-Host -NoNewline "`n  ${salmon}?$plain 1 or 2, or Enter to cancel: "
        $answer = (Read-Host).Trim()
        if ($answer -eq '1') { return 'keep' }
        if ($answer -ne '2') { return }
        Write-Host -NoNewline "`n  ${salmon}?$plain They can not come back. Type ${bold}delete$plain to delete them for ever: "
        if ((Read-Host).Trim() -eq 'delete') { 'delete' }
    }

    # Only the program can reach the keyring. Builds up to 0.2.0 don't know the command.
    function Remove-Keys($programs) {
        if (-not $programs -or -not (Test-Path "$env:APPDATA\salmos\keys.json")) { return }
        $ErrorActionPreference = 'Continue'
        & @($programs)[0].FullName forget-keys 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Host "`n  Keys that you entered may still be in the Credential Manager, under the name SalmOS."
        }
        $global:LASTEXITCODE = 0
    }

    try {
        if ($wanted -notmatch '^[0-9a-zA-Z.-]+$') { throw "$wanted is not a version. Write it like 0.2.0" }
        if ($keepFiles -and $deleteFiles) { throw 'choose -KeepFiles or -DeleteFiles, not both' }
        if (($keepFiles -or $deleteFiles) -and -not $uninstall) { throw '-KeepFiles and -DeleteFiles need -Uninstall' }
        if ($uninstall) { Uninstall-SalmOS } else { Install-SalmOS }
        $failed = $false
    } catch {
        $failed = $true
        Write-Host "salmos: $_" -ForegroundColor Red
    }
    if ($inOwnWindow -and $canAsk) { Read-Host '  Press Enter to close this window' | Out-Null }
    if ($failed) {
        # Without a script, `exit` would close the PowerShell of the person.
        if ($PSCommandPath) { exit 1 }
    }
} ($Version -replace '^v', '') $NoQuestions $Uninstall $KeepFiles $DeleteFiles $Caller $InOwnWindow
