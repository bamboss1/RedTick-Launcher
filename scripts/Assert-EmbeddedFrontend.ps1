#Requires -Version 7.3
param(
    [Parameter(Mandatory)][string]$Program,
    [Parameter(Mandatory)][string]$Dist
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# Local and distribution builds share a version and Cargo target. The supplied
# skin changes the hashed Vite entry, stored in Tauri's embedded asset table.
$index = Get-Content -LiteralPath "$Dist/index.html" -Raw
if ($index -cnotmatch 'src="/(assets/index-[a-zA-Z0-9_-]+\.js)"') {
    throw 'No hashed Vite entry point in the verified frontend.'
}
$entry = $Matches[1]
if (!(Test-Path -LiteralPath "$Dist/$entry" -PathType Leaf) -or
    ![Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($Program)).Contains($entry)) {
    throw 'The executable does not embed the verified frontend entry. Rebuild before delivery.'
}
