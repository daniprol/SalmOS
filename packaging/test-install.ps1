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

$env:SALMOS_FROM = Join-Path ([IO.Path]::GetTempPath()) "downloads-$([guid]::NewGuid())"
New-Item -ItemType Directory $env:SALMOS_FROM | Out-Null
Copy-Item $Archive $env:SALMOS_FROM
$name = Split-Path $Archive -Leaf
$hash = (Get-FileHash $Archive -Algorithm SHA256).Hash.ToLower()
"$hash  $name" | Set-Content "$env:SALMOS_FROM\SHA256SUMS"

function Check($what, [scriptblock]$test) {
    if (-not (& $test)) { throw "FAILED: $what" }
    Write-Host "- $what"
}
function Desk {
    & "$program\salmos.exe" --headless @args | Out-Null
    $LASTEXITCODE -eq 0
}
function Get-UserPath {
    (Get-Item 'HKCU:\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames')
}

$pathBefore = Get-UserPath
# As a person does it: the text of the script goes to iex.
Get-Content $script -Raw | Invoke-Expression
Check 'the bundled apps are there' { Desk --run 'open calculator' --run 'type notes body my words' }
Check 'the workspace is in the home folder' { Test-Path "$HOME\SalmOS\notes\Welcome.txt" }
Check 'so is the data' { Test-Path "$data\salmos.db" }
Check 'the command works' { (Get-Command salmos).Source -eq "$program\salmos.exe" }
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
Check 'the entry in the Start menu starts it' { Test-Path $link.TargetPath }

& $script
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
$problem = try { & $script } catch { "$_" }
Check 'an open SalmOS is not replaced' { $problem -match 'Close it' }
Get-Process salmos, salmos-window -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 1

$files = @(Get-ChildItem $program -Recurse).Count
$used = [IO.File]::Open("$program\LICENSE", 'Open', 'Read', 'None')
$problem = try { & $script } catch { "$_" }
$used.Close()
Check 'an update that fails is an error' { $problem }
Check 'and it leaves all of the old program' { @(Get-ChildItem $program -Recurse).Count -eq $files }
$programs = Get-ChildItem (Split-Path $program) -Filter 'SalmOS*'
Check 'and nothing else' { @($programs).Count -eq 1 }

Add-Content "$env:SALMOS_FROM\$name" 'damaged'
$problem = try { & $script } catch { "$_" }
Check 'a damaged download is refused' { $problem -match 'checksum' }
Check 'and the old program still works' { Desk --run tree }

$entry = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SalmOS'
cmd /c $entry.UninstallString
Check 'the program is gone' { -not (Test-Path $program) -and -not (Test-Path $shortcut) }
Check 'the PATH is as before' { (Get-UserPath).TrimEnd(';') -eq "$pathBefore".TrimEnd(';') }
Check "the person's files are not gone" { Test-Path "$HOME\SalmOS\notes\Welcome.txt" }
