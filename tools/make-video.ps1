<#
.SYNOPSIS
    Renders the worked-examples walkthrough video.

.DESCRIPTION
    Runs the workbench in its scripted walkthrough mode, which saves one captioned frame per
    step, and joins the frames into an MP4 with the media encoder that ships with Windows.
    Nothing is downloaded or installed. Run it in Windows PowerShell 5.1 after a release build:

        ./build.ps1
        ./tools/make-video.ps1

.PARAMETER App
    The built FlexLoads.exe. Defaults to dist\FlexLoads.exe.
.PARAMETER Out
    The video to write. Defaults to docs\media\flexloads-examples.mp4.
.PARAMETER Frames
    Folder for the frames. Defaults to a folder under %TEMP%; existing frames there are reused
    when -KeepFrames is given.
#>
param(
    [string]$App,
    [string]$Out,
    [string]$Frames,
    [switch]$KeepFrames,
    [double]$CardSeconds = 3.5,
    [double]$FrameSeconds = 6.5,
    [int]$Bitrate = 900000
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $App) { $App = Join-Path $root 'dist\FlexLoads.exe' }
if (-not $Out) { $Out = Join-Path $root 'docs\media\flexloads-examples.mp4' }
if (-not $Frames) { $Frames = Join-Path $env:TEMP 'flexloads-walkthrough' }

if (-not ($KeepFrames -and (Test-Path (Join-Path $Frames 'f01_card.png')))) {
    if (Test-Path $Frames) { Remove-Item $Frames -Recurse -Force }
    $p = Start-Process $App -ArgumentList '--walkthrough', "`"$Frames`"" -PassThru
    $null = $p.Handle
    if (-not $p.WaitForExit(300000)) { Stop-Process -Id $p.Id; throw 'The walkthrough did not finish in five minutes.' }
}
$files = @(Get-ChildItem $Frames -Filter 'f*.png' | Sort-Object Name)
if ($files.Count -eq 0) { throw "No frames in $Frames" }

Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
$null = [Windows.Storage.StorageFolder, Windows.Storage, ContentType = WindowsRuntime]
$null = [Windows.Media.Editing.MediaComposition, Windows.Media.Editing, ContentType = WindowsRuntime]
$null = [Windows.Media.Editing.MediaClip, Windows.Media.Editing, ContentType = WindowsRuntime]
$null = [Windows.Media.MediaProperties.MediaEncodingProfile, Windows.Media.MediaProperties, ContentType = WindowsRuntime]
$null = [Windows.Media.Transcoding.TranscodeFailureReason, Windows.Media.Transcoding, ContentType = WindowsRuntime]

# Windows Runtime calls are asynchronous; these wait for one and return its result.
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 }
$asOperation = $asTask | Where-Object { $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
$asProgress = $asTask | Where-Object { $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperationWithProgress`2' } | Select-Object -First 1
function Wait-Operation($operation, [Type]$type) {
    $task = $asOperation.MakeGenericMethod($type).Invoke($null, @($operation))
    $null = $task.Wait(-1)
    $task.Result
}

$composition = New-Object Windows.Media.Editing.MediaComposition
# PowerShell sees the clip list as a bare COM object, so its Add method is called through the interface.
$addClip = [System.Collections.Generic.ICollection[Windows.Media.Editing.MediaClip]].GetMethod('Add')
foreach ($f in $files) {
    $file = Wait-Operation ([Windows.Storage.StorageFile]::GetFileFromPathAsync($f.FullName)) ([Windows.Storage.StorageFile])
    $seconds = if ($f.Name -like '*card*') { $CardSeconds } else { $FrameSeconds }
    $clip = Wait-Operation ([Windows.Media.Editing.MediaClip]::CreateFromImageFileAsync($file, [TimeSpan]::FromSeconds($seconds))) ([Windows.Media.Editing.MediaClip])
    $addClip.Invoke($composition.Clips, @($clip))
}

Add-Type -AssemblyName System.Drawing
$first = [Drawing.Image]::FromFile($files[0].FullName)
$width = $first.Width - ($first.Width % 2)
$height = $first.Height - ($first.Height % 2)
$first.Dispose()

$encoding = [Windows.Media.MediaProperties.MediaEncodingProfile]::CreateMp4([Windows.Media.MediaProperties.VideoEncodingQuality]::HD1080p)
$encoding.Video.Width = $width
$encoding.Video.Height = $height
$encoding.Video.Bitrate = $Bitrate
$encoding.Video.FrameRate.Numerator = 15
$encoding.Video.FrameRate.Denominator = 1
$encoding.Audio = $null

$folder = Split-Path -Parent $Out
New-Item -ItemType Directory -Force $folder | Out-Null
$target = Wait-Operation ([Windows.Storage.StorageFolder]::GetFolderFromPathAsync((Resolve-Path $folder).Path)) ([Windows.Storage.StorageFolder])
$outFile = Wait-Operation ($target.CreateFileAsync((Split-Path -Leaf $Out), [Windows.Storage.CreationCollisionOption]::ReplaceExisting)) ([Windows.Storage.StorageFile])
$render = $composition.RenderToFileAsync($outFile, [Windows.Media.Editing.MediaTrimmingPreference]::Precise, $encoding)
$task = $asProgress.MakeGenericMethod([Windows.Media.Transcoding.TranscodeFailureReason], [double]).Invoke($null, @($render))
$null = $task.Wait(-1)
if ($task.Result -ne [Windows.Media.Transcoding.TranscodeFailureReason]::None) { throw "Encoding failed: $($task.Result)" }

$item = Get-Item $Out
"{0}: {1} frames, {2:N0} s, {3} x {4}, {5:N1} MB" -f $item.Name, $files.Count, $composition.Duration.TotalSeconds, $width, $height, ($item.Length / 1MB)
