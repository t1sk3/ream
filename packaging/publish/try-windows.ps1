# Installs Ream with winget from manifests on this computer, and checks that
# winget and Ream's own update do not get in each other's way:
#   try-windows.ps1 OLDER NEWER SETUP
# with two folders from winget.sh, and the installer of the newer version.
# For a computer that may be changed, such as those of CI.
param([string]$Older, [string]$Newer, [string]$Setup)
$ErrorActionPreference = 'Stop'
$code = '{A2B4EF3B-0B94-4B2F-9045-84BB04D607B4}_is1'

function Version-Of($manifests) {
    (Select-String -Path "$manifests\t1sk3.Ream.yaml" -Pattern '^PackageVersion: (.*)$').Matches[0].Groups[1].Value
}
function Ask-Winget {
    Write-Host "> winget $args"
    & winget.exe @args --disable-interactivity | Where-Object { $_ -notmatch '^\s*[-\\|/]?\s*$|[█▒]' } | Tee-Object -Variable lines | Out-Host
    $script:said = $lines | Out-String
    $script:result = $LASTEXITCODE
}
function Is($version) {
    $there = @(Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$code", "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$code" -ErrorAction SilentlyContinue)
    if ($there.Count -ne 1) { throw "Ream is installed $($there.Count) times" }
    if ($there[0].DisplayVersion -ne $version) { throw "expected $version, found $($there[0].DisplayVersion)" }
    $run = Start-Process (Join-Path $there[0].InstallLocation 'ream.exe') -ArgumentList '--version' -Wait -PassThru
    if ($run.ExitCode -ne 0) { throw 'Ream does not start' }
    # Windows lists it with its version in the name.
    Ask-Winget list --name Ream --accept-source-agreements
    if ($said -notmatch [regex]::Escape($version)) { throw "winget does not see $version" }
    Write-Host "Ream $version is there"
}
$agree = '--accept-package-agreements', '--accept-source-agreements'
$old = Version-Of $Older
$new = Version-Of $Newer

Ask-Winget settings --enable LocalManifestFiles
foreach ($manifests in $Older, $Newer) {
    Ask-Winget validate --manifest $manifests
    # With a warning, it does not return 0. The winget of CI warns about the
    # address of the schema, which is the one that the schema itself gives.
    if ($said -notmatch 'Manifest validation succeeded') { throw 'the manifests are not valid' }
}

# winget brings the older version, and then the newer.
Ask-Winget install --manifest $Older @agree
if ($result -ne 0) { throw 'not installed' }
Is $old
Ask-Winget upgrade --manifest $Newer @agree
if ($result -ne 0) { throw 'not upgraded' }
Is $new

# The older one again, which then updates itself, as self_update.rs does it.
Ask-Winget uninstall --product-code $code --accept-source-agreements
if ($result -ne 0) { throw 'not uninstalled' }
Ask-Winget install --manifest $Older @agree
Is $old
# Not with -Wait, which would also wait for the Ream that it starts.
$update = Start-Process $Setup -ArgumentList '/SILENT', '/SUPPRESSMSGBOXES', '/NOCANCEL', '/update=1', '/CURRENTUSER' -PassThru
$update.WaitForExit()
Get-Process ream -ErrorAction SilentlyContinue | Stop-Process -Force
Is $new
# winget knows, and neither installs it again nor goes back.
foreach ($manifests in $Newer, $Older) {
    Ask-Winget upgrade --manifest $manifests @agree
    Is $new
}
exit 0
