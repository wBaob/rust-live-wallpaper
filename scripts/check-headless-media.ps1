param(
    [Parameter(Mandatory = $true)][string]$Mpv,
    [Parameter(Mandatory = $true)][string]$Probe,
    [string]$Ffmpeg = 'ffmpeg'
)

$ErrorActionPreference = 'Stop'
$mpvPath = (Resolve-Path -LiteralPath $Mpv).Path
$probePath = (Resolve-Path -LiteralPath $Probe).Path
$ffmpegCommand = (Get-Command $Ffmpeg -CommandType Application -ErrorAction Stop).Source
$fixtureDir = Join-Path ([System.IO.Path]::GetTempPath()) ("wallpaper-media-" + [guid]::NewGuid().ToString('N'))
New-Item -Path $fixtureDir -ItemType Directory -ErrorAction Stop | Out-Null
$shortVideo = Join-Path $fixtureDir 'short.mp4'
$regularVideo = Join-Path $fixtureDir 'regular.mp4'
$slowGif = Join-Path $fixtureDir 'slow.gif'

try {
    & $ffmpegCommand -hide_banner -loglevel error -f lavfi -i 'testsrc=size=64x64:rate=50' -frames:v 2 -an -c:v mpeg4 -n $shortVideo
    if ($LASTEXITCODE -ne 0) { throw 'Could not create the short video fixture.' }
    & $ffmpegCommand -hide_banner -loglevel error -f lavfi -i 'testsrc=size=64x64:rate=30' -frames:v 90 -an -c:v mpeg4 -n $regularVideo
    if ($LASTEXITCODE -ne 0) { throw 'Could not create the regular video fixture.' }
    & $ffmpegCommand -hide_banner -loglevel error -f lavfi -i 'testsrc=size=64x64:rate=2/3' -frames:v 2 -an -loop 0 -n $slowGif
    if ($LASTEXITCODE -ne 0) { throw 'Could not create the slow GIF fixture.' }
    foreach ($fixture in @($shortVideo, $regularVideo, $slowGif)) {
        Write-Output ("Checking " + [System.IO.Path]::GetFileName($fixture))
        & $probePath $mpvPath $fixture
        if ($LASTEXITCODE -ne 0) { throw 'A headless playback check failed.' }
    }
} finally {
    foreach ($fixture in @($shortVideo, $regularVideo, $slowGif)) {
        Remove-Item -LiteralPath $fixture -ErrorAction SilentlyContinue
    }
    Remove-Item -LiteralPath $fixtureDir -ErrorAction SilentlyContinue
}
