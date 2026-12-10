[CmdletBinding()]
param([switch]$Offline)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'
$work = Join-Path $root 'target\installer'
$dist = Join-Path $root 'dist'
$binaryName = 'VietKey-HMD.exe'
$productName = 'VietKey HMD'
$upgradeCode = '{8B811525-35B4-4CBD-9E6B-8568EF16E49B}'

function Invoke-Com($Object, [string]$Name, [string]$Kind, [object[]]$Arguments) {
    $argumentsForCom = [object[]]::new($Arguments.Count)
    for ($index = 0; $index -lt $Arguments.Count; $index++) {
        $value = $Arguments[$index]
        if ($value -is [string]) {
            $argumentsForCom[$index] = $value.ToString()
        } else {
            $argumentsForCom[$index] = $value.PSObject.BaseObject
        }
    }
    try {
        $Object.GetType().InvokeMember($Name, $Kind, $null, $Object, $argumentsForCom)
    } catch {
        throw "Windows Installer $Name failed for $($Arguments[0]): $($_.Exception.Message)"
    }
}

function Write-Table([string]$Name, [string]$Columns, [string]$Types, [string]$Keys, [string[]]$Rows) {
    $data = @($Columns, $Types, "$Name|$Keys") + $Rows
    $path = Join-Path $work "$Name.idt"
    # Pipes mark column boundaries. @LONG@ becomes the MSI short/long filename separator.
    $lines = $data | ForEach-Object { $_.Replace('|', "`t").Replace('@LONG@', '|') }
    [IO.File]::WriteAllLines($path, $lines, [Text.Encoding]::ASCII)
    Invoke-Com $database Import InvokeMethod @($work, "$Name.idt")
}

Push-Location $root
try {
    $cargoArgs = @('build', '--release', '--locked', '--target', $target)
    if ($Offline) { $cargoArgs += '--offline' }
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "Cargo failed with exit code $LASTEXITCODE." }

    $version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+)"').Groups[1].Value
    if ($version -ne '0.4.0') { throw 'Assign a new MSI ProductCode before shipping a new version.' }
    $productCode = '{E8CE15B2-AB67-4453-A827-95C2FB92B09A}'
    $packageName = "VietKey-HMD-Setup-$version-x64.msi"
    $portableName = "VietKey-HMD-$version.exe"

    New-Item -Path $work, $dist -ItemType Directory -Force | Out-Null
    $exe = Get-Item (Join-Path $root "target\$target\release\vietkey-hmd.exe")
    Copy-Item -LiteralPath $exe.FullName -Destination (Join-Path $work 'AppExe') -Force
    $cab = Join-Path $work 'VietKey.cab'
    $directive = Join-Path $work 'VietKey.ddf'
    $ddf = @(
        '.Set CabinetNameTemplate=VietKey.cab'
        '.Set DiskDirectoryTemplate=.'
        '.Set Cabinet=ON'
        '.Set Compress=ON'
        '.Set CompressionType=LZX'
        '.Set CompressionMemory=21'
        'AppExe AppExe'
    )
    [IO.File]::WriteAllLines($directive, $ddf, [Text.Encoding]::ASCII)
    Push-Location $work
    try {
        & makecab.exe /F VietKey.ddf | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "MakeCab failed with exit code $LASTEXITCODE." }
    } finally {
        Pop-Location
    }

    $msi = Join-Path $work $packageName
    if (Test-Path -LiteralPath $msi) { Remove-Item -LiteralPath $msi -Force }
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = Invoke-Com $installer OpenDatabase InvokeMethod @($msi, 3)
    $summary = Invoke-Com $database SummaryInformation GetProperty @(12)
    $packageCode = [guid]::NewGuid().ToString('B').ToUpperInvariant()
    foreach ($property in @(
        @(1, 1252),
        @(2, 'Installation Database'),
        @(3, "$productName Setup"),
        @(4, $productName),
        @(7, 'x64;1033'),
        @(9, $packageCode),
        @(14, 500),
        @(15, 10),
        @(19, 2)
    )) {
        Invoke-Com $summary Property SetProperty $property
    }
    Invoke-Com $summary Persist InvokeMethod @()

    Write-Table 'Property' 'Property|Value' 's72|l0' 'Property' @(
        "ProductName|$productName"
        "Manufacturer|$productName"
        "ProductVersion|$version"
        'ProductLanguage|1033'
        "ProductCode|$productCode"
        "UpgradeCode|$upgradeCode"
        'SecureCustomProperties|VKHMDPREVIOUS'
        'ARPNOMODIFY|1'
    )
    Write-Table 'Upgrade' 'UpgradeCode|VersionMin|VersionMax|Language|Attributes|Remove|ActionProperty' 's38|S20|S20|S255|i4|S255|s72' 'UpgradeCode|VersionMin|VersionMax|Language|Attributes' @(
        "$upgradeCode||$version||0||VKHMDPREVIOUS"
    )
    Write-Table 'Directory' 'Directory|Directory_Parent|DefaultDir' 's72|S72|l255' 'Directory' @(
        'TARGETDIR||SourceDir'
        'LocalAppDataFolder|TARGETDIR|.'
        'INSTALLFOLDER|LocalAppDataFolder|VKEYHMD@LONG@VietKey HMD'
        'ProgramMenuFolder|TARGETDIR|.'
        'StartupFolder|ProgramMenuFolder|.'
    )
    Write-Table 'Feature' 'Feature|Feature_Parent|Title|Description|Display|Level|Directory_|Attributes' 's38|S38|L64|L255|I2|i2|S72|i2' 'Feature' @(
        "Complete||$productName||1|1|INSTALLFOLDER|0"
    )
    Write-Table 'Component' 'Component|ComponentId|Directory_|Attributes|Condition|KeyPath' 's72|S38|s72|i2|S255|S72' 'Component' @(
        'Application|{087AA501-9F67-49C3-B656-24F2A74EE348}|INSTALLFOLDER|260||InstallMarker'
    )
    Write-Table 'FeatureComponents' 'Feature_|Component_' 's38|s72' 'Feature_|Component_' @(
        'Complete|Application'
    )
    Write-Table 'Registry' 'Registry|Root|Key|Name|Value|Component_' 's72|i2|l255|L255|L0|s72' 'Registry' @(
        'InstallMarker|1|Software\VietKey HMD\Install|InstallFolder|[INSTALLFOLDER]|Application'
    )
    Write-Table 'AppSearch' 'Property|Signature_' 's72|s72' 'Property|Signature_' @(
        'INSTALLFOLDER|InstalledFolder'
    )
    Write-Table 'Signature' 'Signature|FileName|MinVersion|MaxVersion|MinSize|MaxSize|MinDate|MaxDate|Languages' 's72|s255|S20|S20|I4|I4|I4|I4|S255' 'Signature' @()
    Write-Table 'RegLocator' 'Signature_|Root|Key|Name|Type' 's72|i2|s255|S255|I2' 'Signature_' @(
        'InstalledFolder|1|Software\VietKey HMD\Install|InstallFolder|18'
    )
    Write-Table 'File' 'File|Component_|FileName|FileSize|Version|Language|Attributes|Sequence' 's72|s72|l255|i4|S72|S20|I2|i2' 'File' @(
        "AppExe|Application|VKEYHMD.EXE@LONG@$binaryName|$($exe.Length)|||16384|1"
    )
    Write-Table 'Shortcut' 'Shortcut|Directory_|Name|Component_|Target|Arguments|Description|Hotkey|Icon_|IconIndex|ShowCmd|WkDir|DisplayResourceDLL|DisplayResourceId|DescriptionResourceDLL|DescriptionResourceId' 's72|s72|l128|s72|s72|S255|L255|I2|S72|I2|I2|S72|S255|I2|S255|I2' 'Shortcut' @(
        "StartMenuShortcut|ProgramMenuFolder|VKEYHMD@LONG@$productName|Application|[#AppExe]||Open VietKey HMD||||1|INSTALLFOLDER||||"
    )
    Write-Table 'RemoveFile' 'FileKey|Component_|FileName|DirProperty|InstallMode' 's72|s72|L255|s72|i2' 'FileKey' @(
        'StartupShortcut|Application|VKEYHMD.LNK@LONG@VietKey HMD.lnk|StartupFolder|2'
    )
    Write-Table 'Media' 'DiskId|LastSequence|DiskPrompt|Cabinet|VolumeLabel|Source' 'i2|i2|L64|S255|S32|S72' 'DiskId' @(
        '1|1||#VietKey.cab||'
    )
    Write-Table 'InstallUISequence' 'Action|Condition|Sequence' 's72|S255|I2' 'Action' @(
        'ExecuteAction||1300'
    )
    Write-Table 'AdminExecuteSequence' 'Action|Condition|Sequence' 's72|S255|I2' 'Action' @(
        'CostInitialize||800'
        'FileCost||900'
        'CostFinalize||1000'
        'InstallValidate||1400'
        'InstallInitialize||1500'
        'InstallAdminPackage||3900'
        'InstallFiles||4000'
        'InstallFinalize||6600'
    )
    Write-Table 'InstallExecuteSequence' 'Action|Condition|Sequence' 's72|S255|I2' 'Action' @(
        'FindRelatedProducts||25'
        'AppSearch||50'
        'CostInitialize||800'
        'FileCost||900'
        'CostFinalize||1000'
        'InstallValidate||1400'
        'InstallInitialize||1500'
        'ProcessComponents||1600'
        'UnpublishFeatures||1800'
        'RemoveRegistryValues||2600'
        'RemoveShortcuts||3200'
        'RemoveFiles||3500'
        'RemoveFolders||3600'
        'InstallFiles||4000'
        'CreateShortcuts||4500'
        'WriteRegistryValues||5000'
        'RegisterUser||6000'
        'RegisterProduct||6100'
        'PublishFeatures||6300'
        'PublishProduct||6400'
        'InstallExecute||6500'
        'RemoveExistingProducts|VKHMDPREVIOUS|6550'
        'InstallFinalize||6600'
    )

    $view = Invoke-Com $database OpenView InvokeMethod @('INSERT INTO `_Streams` (`Name`, `Data`) VALUES (?, ?)')
    $record = Invoke-Com $installer CreateRecord InvokeMethod @(2)
    Invoke-Com $record StringData SetProperty @(1, 'VietKey.cab')
    Invoke-Com $record SetStream InvokeMethod @(2, $cab)
    Invoke-Com $view Execute InvokeMethod @($record)
    Invoke-Com $view Close InvokeMethod @()
    Invoke-Com $database Commit InvokeMethod @()

    foreach ($object in @($record, $view, $summary, $database, $installer)) {
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($object)
    }
    Copy-Item -LiteralPath $msi -Destination (Join-Path $dist $packageName) -Force
    Copy-Item -LiteralPath $exe.FullName -Destination (Join-Path $dist $portableName) -Force
    Get-Item (Join-Path $dist $packageName), (Join-Path $dist $portableName) | Select-Object Name, Length
} finally {
    Pop-Location
}
