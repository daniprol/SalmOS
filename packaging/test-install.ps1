# Installs, updates and removes SalmOS for the person who runs it, so it is for a computer that nobody
# uses, such as the one of a CI job:
#
#   packaging\test-install.ps1 downloads\salmos-windows-x86_64.zip

param([string]$Archive)
$ErrorActionPreference = 'Stop'
$script = Join-Path (Split-Path $PSScriptRoot) 'install.ps1'
$program = "$env:LOCALAPPDATA\Programs\SalmOS"
$data = "$env:LOCALAPPDATA\SalmOS"
$shortcut = "$([Environment]::GetFolderPath('Programs'))\SalmOS.lnk"
if ((Test-Path $program) -or (Test-Path $data)) { throw 'there is a SalmOS on this computer' }

$name = Split-Path $Archive -Leaf
$work = Join-Path ([IO.Path]::GetTempPath()) "salmos-test-$([guid]::NewGuid())"
$env:SALMOS_FROM = "$work\releases"
Expand-Archive $Archive "$work\unpacked"

# A release with our archive. With a text it is another archive that works too.
function New-Release($folder, $text) {
    $folder = New-Item -ItemType Directory "$env:SALMOS_FROM\$folder"
    Add-Content "$work\unpacked\salmos\LICENSE" $text
    Compress-Archive "$work\unpacked\salmos" "$folder\$name"
    $hash = (Get-FileHash "$folder\$name" -Algorithm SHA256).Hash.ToLower()
    "$hash  $name" | Set-Content "$folder\SHA256SUMS"
}

function Check($what, [scriptblock]$test) {
    if (-not (& $test)) { throw "FAILED: $what" }
    Write-Host "- $what"
}
function Desk {
    & "$program\salmos.exe" --headless @args | Out-Null
    $LASTEXITCODE -eq 0
}
# What the script says when it fails, or nothing.
function Get-Problem {
    $global:LASTEXITCODE = 0
    $said = & $script @args 6>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { $said }
}
function Test-Text($text) { [bool](Select-String -Path "$program\LICENSE" -Pattern $text -Quiet) }
function Get-UserPath {
    (Get-Item 'HKCU:\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames')
}

$pathBefore = Get-UserPath
New-Release 'download/rolling' 'the first'
# As a person does it: the text of the script goes to iex.
Get-Content $script -Raw | Invoke-Expression
Check 'the bundled apps are there' { Desk --run 'open calculator' --run 'type notes body my words' }
Check 'the workspace is in the home folder' { Test-Path "$HOME\SalmOS\notes\Welcome.txt" }
Check 'so is the data' { Test-Path "$data\salmos.db" }
Check 'the command works' { (Get-Command salmos).Source -eq "$program\salmos.exe" }
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
Check 'the entry in the Start menu starts it' { Test-Path $link.TargetPath }

Check 'the newest build is not downloaded again' { (& $script 6>&1 | Out-String) -match 'nothing to do' }
New-Release 'latest/download' 'the newest'
Set-Content "$env:SALMOS_FROM\latest\download\VERSION" '9.2.0'
New-Release 'download/v9.1.0' 'one with a number'
$said = & "$program\salmos.exe" update | Out-String
Check 'nothing is updated without a yes' { $LASTEXITCODE -ne 0 -and -not (Test-Text 'the newest') }
Check 'and it says which version there is, and how to get it' {
    $said -match 'Found SalmOS 9\.2\.0' -and $said -match 'update --yes'
}
& "$program\salmos.exe" update --yes
Check 'an update works while the program that asks for it runs' { $LASTEXITCODE -eq 0 -and (Test-Text 'the newest') }
& "$program\salmos.exe" update v9.1.0 --yes
Check 'it can get the version that you name' { $LASTEXITCODE -eq 0 -and (Test-Text 'one with a number') }
Check 'a version that is not there is refused' { (Get-Problem -Version 9.9.9) -match "can't find SalmOS 9.9.9" }
Check 'an update keeps what was written' { Desk --run 'assert my words' }
Check 'the PATH has it once' { @((Get-UserPath) -split ';' -eq $program).Count -eq 1 }

Start-Process $link.TargetPath
$window = $null
foreach ($try in 1..60) {
    $window = Get-Process salmos -ErrorAction SilentlyContinue | Where-Object MainWindowTitle -eq 'SalmOS'
    if ($window) { break }
    Start-Sleep -Milliseconds 500
}
Check 'the Start menu opens the window' { $window }
$problem = Get-Problem
Check 'an open SalmOS is not replaced' { $problem -match 'Close it' }
$problem = Get-Problem -Uninstall -DeleteFiles
Check 'and not removed' { $problem -match 'Close it' -and (Test-Path "$data\salmos.db") }
Get-Process salmos, salmos-window -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 1

$files = @(Get-ChildItem $program -Recurse).Count
$used = [IO.File]::Open("$program\LICENSE", 'Open', 'Read', 'None')
$problem = Get-Problem -NoQuestions
$removal = Get-Problem -Uninstall -DeleteFiles
$used.Close()
Check 'an update that fails is an error' { $problem }
Check 'and so is a removal, which deletes nothing then' { $removal -and (Test-Path "$data\salmos.db") }
Check 'and it leaves all of the old program' { @(Get-ChildItem $program -Recurse).Count -eq $files }
# The program that asked for an update is deleted a moment after it has ended.
foreach ($try in 1..40) {
    if (@(Get-ChildItem (Split-Path $program) -Filter 'SalmOS*').Count -eq 1) { break }
    Start-Sleep -Milliseconds 500
}
Check 'and nothing else' { @(Get-ChildItem (Split-Path $program) -Filter 'SalmOS*').Count -eq 1 }

Add-Content "$env:SALMOS_FROM\latest\download\$name" 'damaged'
Check 'a damaged download is refused' { (Get-Problem -NoQuestions) -match 'checksum' }
Check 'and the old program still works' { Desk --run tree }

$entry = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SalmOS'
cmd /c $entry.UninstallString
Check 'the program is gone' { -not (Test-Path $program) -and -not (Test-Path $shortcut) }
Check 'the PATH is as before' { (Get-UserPath).TrimEnd(';') -eq "$pathBefore".TrimEnd(';') }
Check "the person's files are not gone" { Test-Path "$HOME\SalmOS\notes\Welcome.txt" }

# Again, and now with the files. One of them can't be written, and a link goes to a folder of somebody else.
Remove-Item "$env:SALMOS_FROM\latest" -Recurse
& $script
Check 'a new installation finds the files' { Desk --run 'assert my words' }
$outside = New-Item -ItemType Directory "$work\outside"
Set-Content "$outside\mine.txt" 'mine'
New-Item -ItemType Junction "$HOME\SalmOS\link" -Value $outside | Out-Null
Set-ItemProperty "$HOME\SalmOS\notes\Welcome.txt" IsReadOnly $true
New-Item -ItemType Directory "$env:APPDATA\salmos" -Force | Out-Null
Set-Content "$env:APPDATA\salmos\keys.json" '{"keys":{"openai":"sk-old"}}'
& "$program\salmos.exe" uninstall --delete-files
Check 'the program can remove itself' { $LASTEXITCODE -eq 0 -and -not (Test-Path $program) }
Check 'and all files' {
    $left = "$HOME\SalmOS", "$HOME\.SalmOS-trash", $data, "$env:APPDATA\salmos" | Where-Object { Test-Path $_ }
    -not $left
}
Check 'but nothing that a link in them points to' { Test-Path "$outside\mine.txt" }
foreach ($try in 1..40) {
    if (-not (Get-ChildItem (Split-Path $program) -Filter 'SalmOS*')) { break }
    Start-Sleep -Milliseconds 500
}
Check 'and nothing is left over' { -not (Get-ChildItem (Split-Path $program) -Filter 'SalmOS*') }
