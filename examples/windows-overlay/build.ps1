param(
    [string]$TargetDir = 'target',
    [switch]$PlanOnly
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$framework = Join-Path $env:WINDIR 'Microsoft.NET\assembly'
$core = Join-Path $framework 'GAC_64\PresentationCore\v4.0_4.0.0.0__31bf3856ad364e35\PresentationCore.dll'
$base = Join-Path $framework 'GAC_MSIL\WindowsBase\v4.0_4.0.0.0__31bf3856ad364e35\WindowsBase.dll'
$client = Join-Path $framework 'GAC_MSIL\UIAutomationClient\v4.0_4.0.0.0__31bf3856ad364e35\UIAutomationClient.dll'
$types = Join-Path $framework 'GAC_MSIL\UIAutomationTypes\v4.0_4.0.0.0__31bf3856ad364e35\UIAutomationTypes.dll'
$bin = Join-Path $TargetDir 'debug'
$common = @('/nologo','/platform:x64','/codepage:65001','/optimize+','/warnaserror+',
            '/r:System.Web.Extensions.dll','/r:System.Drawing.dll','/r:System.Windows.Forms.dll')
$hostFiles = 'Native.cs','Paint.cs','Host.cs','Control.cs','Verification.cs','Sketch.cs','Timing.cs','FrameClock.cs',
             'LiveCanvas.cs','LiveWindow.cs','LivePipe.cs','WindowBinding.cs','Lettering.cs','WheelGuard.cs','BatchChecks.cs','SceneDirector.cs','InkPreview.cs','Mirror.cs'
$anchorFiles = 'GuideAnchor.cs','MotionSignals.cs','AnchorFixture.cs'
function New-CompilerStep([string]$Name, [string[]]$Options, [string[]]$Sources) {
    $sourceFiles = @($Sources | ForEach-Object { Join-Path $PSScriptRoot $_ })
    $outPath = Join-Path $bin "$Name.exe"
    [ordered]@{name=$Name; executable=$compiler; arguments=$common+$Options+@("/out:$outPath")+$sourceFiles; output=$outPath}
}
$steps = @(
    [ordered]@{name='guidekit'; executable=(Get-Command cargo.exe).Source;
        arguments=@('build','--locked','--offline','--target-dir',$TargetDir); output=(Join-Path $bin 'guidekit.exe')}
    New-CompilerStep 'GuideKitOverlay' @('/target:winexe') $hostFiles
    New-CompilerStep 'ReferenceStudy' @('/target:exe','/r:System.Xaml.dll',"/r:$core","/r:$base") @('ReferenceStudy.cs')
    New-CompilerStep 'GuideAnchor' @('/target:exe',"/r:$base","/r:$client","/r:$types") $anchorFiles
)
$assets = @('ink-demo.json','sketch.json','ink-theme.json') | ForEach-Object {
    [ordered]@{source=(Join-Path $PSScriptRoot $_); destination=(Join-Path $bin $_)}
}
# Evidence runner and ordinary builds share the same commands and inputs.
if ($PlanOnly) {
    [ordered]@{cwd=$repo; steps=$steps; assets=$assets} | ConvertTo-Json -Depth 6
    return
}
Push-Location $repo
try {
    foreach ($step in $steps) {
        $arguments = $step.arguments
        & $step.executable @arguments
        if ($LASTEXITCODE) { throw "$($step.name) failed with status $LASTEXITCODE" }
    }
    foreach ($asset in $assets) { Copy-Item -LiteralPath $asset.source -Destination $asset.destination }
} finally {
    Pop-Location
}
