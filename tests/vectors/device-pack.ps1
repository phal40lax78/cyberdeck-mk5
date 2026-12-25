# tests/vectors/device-pack.ps1: native/vectors/device-pack.json, the desk
# device's skin pack (docs/desk-device-spec.md 9.3 and 9.5): a `.cqs` read, what
# is refused of one, the mood the device wears and the frame a step shows.
#
# There is no PowerShell function for it: the PC's converter is Rust
# (native/overlay/src/device/pack.rs, which runs these cases) and the device's
# reader is C (device/src/skin/). So the files are built here and the Expect
# block reads them again, an independent reading of the spec with no code
# shared with either.
#
# The packs are synthetic: five bytes stand for each JPEG (ff d8 nn ff d9), and
# each has its true SHA-256, so only the one fault of a bad case refuses it.
#
# Every case is {op, ...}:
#   good {pack}                      -> {ok, swap, id, src, box, moods, frames, fallback}
#   bad {pack}                       -> {ok:false, why}; a reader must refuse it
#   face {moods, fallback, want}     -> {face}: the mood worn
#   frame_at {play, frames, step}    -> {frame}
# A pack is base64. A `why` is the Rust reader's word: size, magic, version,
# manifest, count, frame, clip.
#
# Output is the same under 5.1 and pwsh 7, so each case has a plain `expect`.

function New-NvDevicePackManifest([string]$Moods, [string]$Swap = '') {
    if ($Swap) { $Swap = ',"swap":' + $Swap }
    return '{"v":1,"id":"tiny","name":"Tiny","version":"1.0.0","src":"0123456789abcdef","conv":1,"w":320,"h":256,"q":80,"colours":{"text":"#5EF6FF","name":"#FF7067","box":"#0B0B12","primary":"#F0B537"},"maxChars":95,"mouth":[102,169],"moods":{' + $Moods + '},"fallback":{"pleased":"ready","smug":"sad"}' + $Swap + '}'
}

# A pack of $Frames frames of five bytes each, its table $Entries long (the
# frames again from the first when it is longer). $LastSize, where given, is
# what the table says of the last entry.
function New-NvDevicePack {
    param([string]$Manifest, [int]$Frames = 6, [string]$Magic = 'CQSK', [int]$Version = 1,
        [long]$ManifestLength = -1, [int]$Entries = -1, [long]$LastAt = -1, [long]$LastSize = -1)
    $m = [Text.Encoding]::UTF8.GetBytes($Manifest)
    if ($ManifestLength -lt 0) { $ManifestLength = $m.Length }
    if ($Entries -lt 0) { $Entries = $Frames }
    $b = New-Object 'System.Collections.Generic.List[byte]'
    $b.AddRange([Text.Encoding]::ASCII.GetBytes($Magic))
    $b.AddRange([BitConverter]::GetBytes([uint16]$Version))
    $b.AddRange([BitConverter]::GetBytes([uint16]0))
    $b.AddRange([BitConverter]::GetBytes([uint32]$ManifestLength))
    $b.AddRange([BitConverter]::GetBytes([uint32]$Entries))
    $b.AddRange($m)
    $first = 16 + $m.Length + 8 * $Entries
    for ($i = 0; $i -lt $Entries; $i++) {
        $at = $first + 5 * ($i % $Frames)
        $size = 5
        if ($i -eq $Entries - 1) {
            if ($LastAt -ge 0) { $at = $LastAt }
            if ($LastSize -ge 0) { $size = $LastSize }
        }
        $b.AddRange([BitConverter]::GetBytes([uint32]$at))
        $b.AddRange([BitConverter]::GetBytes([uint32]$size))
    }
    for ($i = 0; $i -lt $Frames; $i++) { $b.AddRange([byte[]](0xFF, 0xD8, ($i % 256), 0xFF, 0xD9)) }
    $sha = [Security.Cryptography.SHA256]::Create()
    $hash = $sha.ComputeHash($b.ToArray())
    $sha.Dispose()
    $b.AddRange($hash)
    return , $b.ToArray()
}

# The reader's answer of a pack's bytes.
function Get-NvDevicePackAnswer([byte[]]$B) {
    function No([string]$why) { return [ordered]@{ ok = $false; why = $why } }
    if ($B.Length -lt 48 -or $B.Length -gt 6MB) { return (No 'size') }
    if ([Text.Encoding]::ASCII.GetString($B, 0, 4) -cne 'CQSK') { return (No 'magic') }
    if ([BitConverter]::ToUInt16($B, 4) -ne 1) { return (No 'version') }
    $m = [long][BitConverter]::ToUInt32($B, 8)
    $n = [long][BitConverter]::ToUInt32($B, 12)
    $end = $B.Length - 32
    if (16 + $m -gt $end) { return (No 'manifest') }
    if ($n -gt 8 * 120 -or 16 + $m + 8 * $n -gt $end) { return (No 'count') }
    $j = [Text.Encoding]::UTF8.GetString($B, 16, [int]$m) | ConvertFrom-Json
    $table = 16 + $m + 8 * $n
    $frames = New-Object 'System.Collections.Generic.List[object]'
    for ($i = 0; $i -lt $n; $i++) {
        $e = [int](16 + $m + 8 * $i)
        $at = [long][BitConverter]::ToUInt32($B, $e)
        $size = [long][BitConverter]::ToUInt32($B, $e + 4)
        if ($size -lt 1 -or $size -gt 48 * 1024 -or $at -lt $table -or $at + $size -gt $end) { return (No 'frame') }
        $frames.Add([ordered]@{ at = $at; size = $size })
    }
    $moods = [ordered]@{}
    foreach ($mood in 'idle', 'ready', 'pleased', 'sad', 'smug', 'angry', 'scared') {
        $p = $j.moods.PSObject.Properties[$mood]
        if (-not $p) { continue }
        $c = $p.Value
        if ($c.frames -lt 1 -or $c.frames -gt 120 -or $c.fps -lt 1 -or $c.first + $c.frames -gt $n -or 'loop', 'pingpong' -cnotcontains $c.play) { return (No 'clip') }
        $moods[$mood] = [ordered]@{ first = [int]$c.first; frames = [int]$c.frames; fps = [int]$c.fps; play = [string]$c.play }
    }
    $swap = $null
    $p = $j.PSObject.Properties['swap']
    if ($p) {
        $c = $p.Value
        if ($c.frames -lt 1 -or $c.frames -gt 120 -or $c.fps -lt 1 -or $c.first + $c.frames -gt $n) { return (No 'clip') }
        $swap = [ordered]@{ first = [int]$c.first; frames = [int]$c.frames; fps = [int]$c.fps }
    }
    $fallback = [ordered]@{}
    foreach ($p in $j.fallback.PSObject.Properties) { $fallback[$p.Name] = [string]$p.Value }
    return [ordered]@{
        ok       = $true
        swap     = $swap
        id       = [string]$j.id
        src      = [string]$j.src
        box      = [string]$j.colours.box
        moods    = $moods
        frames   = $frames.ToArray()
        fallback = $fallback
    }
}

Register-NvVector -Name 'device-pack' -About 'The desk device''s skin pack (docs/desk-device-spec.md 9.3 and 9.5), built and read by an independent reading of the spec in PowerShell, since the PC''s converter is Rust and the device''s reader is C: a small pack and what is in it (good), packs a reader must refuse (bad), the mood the device wears (face) and the frame a step shows (frame_at). The packs are synthetic, five bytes standing for each JPEG, in base64, each with its true SHA-256. input.op says which; a why is the word of the Rust reader (size, magic, version, manifest, count, frame, clip).' -Cases {
    $usual = '"idle":{"first":0,"frames":2,"fps":15,"play":"loop"},"ready":{"first":2,"frames":3,"fps":12,"play":"pingpong"},"sad":{"first":5,"frames":1,"fps":1,"play":"loop"}'
    $m = New-NvDevicePackManifest $usual
    $good = New-NvDevicePack $m
    $case = { param($op, $n, [byte[]]$bytes) [ordered]@{ name = "${op}: $n"; input = [ordered]@{ op = $op; pack = [Convert]::ToBase64String($bytes) } } }

    & $case 'good' 'three moods, six frames' $good
    & $case 'good' 'three moods and a swap clip' (New-NvDevicePack (New-NvDevicePackManifest $usual '{"first":6,"frames":2,"fps":30}') -Frames 8)
    & $case 'bad' 'a wrong magic' (New-NvDevicePack $m -Magic 'CQSX')
    & $case 'bad' 'version 2' (New-NvDevicePack $m -Version 2)
    & $case 'bad' 'a manifest length past the end' (New-NvDevicePack $m -ManifestLength 100000)
    & $case 'bad' '961 frames, one over the limit' (New-NvDevicePack $m -Entries 961)
    & $case 'bad' 'a mood of 121 frames' (New-NvDevicePack (New-NvDevicePackManifest '"idle":{"first":0,"frames":121,"fps":15,"play":"loop"}') -Frames 121)
    & $case 'bad' 'a frame outside the file' (New-NvDevicePack $m -LastAt 100000)
    & $case 'bad' 'a frame over 48 KB as the table says it' (New-NvDevicePack $m -LastSize 49153)
    & $case 'bad' 'a clip past the frame count' (New-NvDevicePack (New-NvDevicePackManifest '"idle":{"first":0,"frames":2,"fps":15,"play":"loop"},"ready":{"first":2,"frames":5,"fps":12,"play":"loop"}'))
    & $case 'bad' 'fps 0' (New-NvDevicePack (New-NvDevicePackManifest '"idle":{"first":0,"frames":2,"fps":0,"play":"loop"}'))
    & $case 'bad' 'a swap clip past the frame count' (New-NvDevicePack (New-NvDevicePackManifest $usual '{"first":5,"frames":2,"fps":30}'))
    & $case 'bad' 'the file cut short' ([byte[]]($good[0..($good.Length - 3)]))

    foreach ($s in @(
            @('its own', @('idle', 'ready', 'sad'), @{ sad = 'idle' }, 'sad'),
            @('its fallback', @('idle', 'ready', 'sad'), @{ smug = 'sad' }, 'smug'),
            @('a fallback the pack has not, so ready', @('idle', 'ready'), @{ angry = 'scared' }, 'angry'),
            @('no fallback, so ready', @('idle', 'ready'), @{}, 'pleased'),
            @('no ready, so idle', @('idle'), @{}, 'angry'),
            @('ready itself falling back to idle', @('idle'), @{ ready = 'idle' }, 'ready'))) {
        [ordered]@{ name = "face: $($s[0])"; input = [ordered]@{ op = 'face'; moods = $s[1]; fallback = $s[2]; want = $s[3] } }
    }

    foreach ($s in @(
            @('loop', 24, 0), @('loop', 24, 23), @('loop', 24, 24), @('loop', 24, 1000001),
            @('pingpong', 22, 21), @('pingpong', 22, 22), @('pingpong', 22, 41), @('pingpong', 22, 42),
            @('pingpong', 2, 3), @('pingpong', 1, 7), @('loop', 1, 7))) {
        [ordered]@{ name = "frame_at: $($s[0]), $($s[1]) frames, step $($s[2])"; input = [ordered]@{ op = 'frame_at'; play = $s[0]; frames = $s[1]; step = $s[2] } }
    }
} -Expect {
    param($In, $Name)
    switch ([string]$In.op) {
        'good' { return (Get-NvDevicePackAnswer ([Convert]::FromBase64String([string]$In.pack))) }
        'bad' { return (Get-NvDevicePackAnswer ([Convert]::FromBase64String([string]$In.pack))) }
        'face' {
            $moods = @($In.moods | ForEach-Object { [string]$_ })
            $want = [string]$In.want
            $other = [string]$In.fallback.$want
            $worn = $null
            foreach ($mood in $want, $other, 'ready', 'idle') {
                if ($mood -and $moods -ccontains $mood) { $worn = $mood; break }
            }
            return [ordered]@{ face = $worn }
        }
        'frame_at' {
            $n = [long]$In.frames
            $step = [long]$In.step
            $i = 0
            if ($n -gt 1) {
                if ([string]$In.play -ceq 'pingpong') {
                    $period = 2 * ($n - 1)
                    $i = $step % $period
                    if ($i -ge $n) { $i = $period - $i }
                }
                else { $i = $step % $n }
            }
            return [ordered]@{ frame = $i }
        }
        default { throw "no such op: $($In.op)" }
    }
}
