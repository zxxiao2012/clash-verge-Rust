param(
    [Parameter(Mandatory = $true)][string]$Mihomo,
    [string]$Dist = "dist"
)

$ErrorActionPreference = "Stop"
$ver = (Invoke-RestMethod "https://github.com/MetaCubeX/mihomo/releases/latest/download/version.txt").Trim().TrimStart("v")
Write-Host "mihomo version: $ver"

New-Item -ItemType Directory -Force "$Dist/resources" | Out-Null

$url = "https://github.com/MetaCubeX/mihomo/releases/download/v$ver/$Mihomo-v$ver.zip"
Write-Host "download $url"
Invoke-WebRequest $url -OutFile "$env:TEMP\mihomo.zip"
Expand-Archive "$env:TEMP\mihomo.zip" -DestinationPath "$env:TEMP\mihomo-unz" -Force
$bin = Get-ChildItem "$env:TEMP\mihomo-unz" -Recurse -Filter "mihomo*" | Select-Object -First 1
Copy-Item $bin.FullName "$Dist/verge-mihomo.exe" -Force

$geo = "https://github.com/MetaCubeX/meta-rules-dat/releases/latest/download"
$files = @{
    "country.mmdb"      = "Country.mmdb"
    "GeoLite2-ASN.mmdb" = "ASN.mmdb"
    "geoip.dat"         = "geoip.dat"
    "geosite.dat"       = "geosite.dat"
}
foreach ($k in $files.Keys) {
    Invoke-WebRequest "$geo/$k" -OutFile "$Dist/resources/$($files[$k])"
}

Write-Host "sidecar ready:"
Get-ChildItem $Dist, "$Dist/resources" | Select-Object Name, Length
