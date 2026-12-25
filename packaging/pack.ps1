# Puts everything that an installed SalmOS on Windows needs in one archive:
#
#   packaging\pack.ps1 target\release downloads\salmos-windows-x86_64.zip

param([string]$Programs, [string]$Archive)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

$work = Join-Path ([IO.Path]::GetTempPath()) "salmos-$([guid]::NewGuid())"
$folder = New-Item -ItemType Directory "$work\salmos"
Copy-Item "$Programs\salmos.exe", "$Programs\salmos-window.exe" $folder
Copy-Item "$root\apps", "$root\LICENSE", "$root\install.ps1", "$root\packaging\salmos.ico" $folder -Recurse
Copy-Item "$root\crates\os-look\licenses" $folder -Recurse

New-Item -ItemType Directory -Force (Split-Path $Archive) | Out-Null
Compress-Archive $folder $Archive -Force
Remove-Item $work -Recurse -Force
