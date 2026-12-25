# tests/vectors/device-ble.ps1: native/vectors/device-ble.json, the desk
# device's Bluetooth packets (docs/desk-device-spec.md 6.1): link frames cut to
# what one GATT write or notification holds, and put together again.
#
# As with device-link there is no PowerShell function for it: the PC's side is
# Rust (native/overlay/src/device/packets.rs) and the device's is C
# (device/src/link/packets.h). The Expect block is an independent reading of the
# spec, on hex text, with no code shared with either.
#
# Every case is {op, ...}. Bytes are lowercase hex:
#   cut {room, frames[]}  -> {packets[]}: the frames one after another in one
#                            direction, a packet at most `room` bytes
#   join {packets[]}      -> {bytes, end}: what was handed on before the end,
#                            '' or 'packet' (a packet that breaks a rule)
#
# Output is the same under 5.1 and pwsh 7, so each case has a plain `expect`.

function New-NvDeviceBleFrame([int]$Len) {
    # a frame of $Len bytes after its length field, as hex
    return (ConvertTo-NvHex ([BitConverter]::GetBytes([uint32]$Len))) + (-join @(for ($i = 0; $i -lt $Len; $i++) { (($i * 7 + 1) % 256).ToString('x2') }))
}

function Get-NvDeviceBleCut([int]$Room, [string[]]$Frames) {
    $n = 0
    $chars = ($Room - 1) * 2
    foreach ($f in $Frames) {
        for ($at = 0; $at -lt $f.Length; $at += $chars) {
            $part = $f.Substring($at, [math]::Min($chars, $f.Length - $at))
            $head = $n % 64
            if ($at -eq 0) { $head += 128 }
            if ($at + $part.Length -eq $f.Length) { $head += 64 }
            $head.ToString('x2') + $part
            $n++
        }
    }
}

function Get-NvDeviceBleJoin([string[]]$Packets) {
    $whole = ''   # all that was handed on
    $frame = ''   # the open frame's part of it
    $size = 0     # its characters when whole, 0 with none open
    $n = 0
    foreach ($p in $Packets) {
        $ok = $p.Length -gt 2
        if ($ok) {
            $head = [Convert]::ToInt32($p.Substring(0, 2), 16)
            $part = $p.Substring(2)
            $isFirst = ($head -band 128) -ne 0
            $isLast = ($head -band 64) -ne 0
            $ok = ($head % 64) -eq ($n % 64) -and $isFirst -eq ($size -eq 0)
            if ($ok -and $isFirst) {
                $ok = $part.Length -ge 8
                if ($ok) {
                    $size = 8 + 2 * [long][BitConverter]::ToUInt32((ConvertFrom-NvHex $part.Substring(0, 8)), 0)
                    $frame = ''
                }
            }
            if ($ok) {
                $frame += $part
                $ok = $frame.Length -le $size -and $isLast -eq ($frame.Length -eq $size)
            }
        }
        if (-not $ok) { return [ordered]@{ bytes = $whole; end = 'packet' } }
        $whole += $part
        if ($isLast) { $size = 0 }
        $n++
    }
    return [ordered]@{ bytes = $whole; end = '' }
}

Register-NvVector -Name 'device-ble' -About 'The desk device''s Bluetooth packets (docs/desk-device-spec.md 6.1), made by an independent reading of the spec, since the PC''s side is Rust and the device''s is C: a frame cut into packets of at most room bytes (cut), each with a head byte (bit 7 the frame''s first, bit 6 its last, bits 0 to 5 a number that runs on over frames and wraps at 64), and packets joined again (join), with what ends the session: a packet with nothing after its head, a number out of step, a first inside a frame or a later one outside, a first with less than the length field, more bytes than the frame has, and a last bit that does not fall on its end. input.op says which; bytes are lowercase hex.' -Cases {
    $ping = New-NvDeviceBleFrame 73
    foreach ($s in @(
            @('one packet, exactly full', 78, @($ping)),
            @('one byte too many for one packet', 77, @($ping)),
            @('the smallest room', 20, @($ping)),
            @('three frames, the number runs on', 64, @($ping, (New-NvDeviceBleFrame 1), (New-NvDeviceBleFrame 130))),
            @('the number wraps after 63', 20, @((New-NvDeviceBleFrame 1300))),
            @('the largest room', 512, @((New-NvDeviceBleFrame 1100))))) {
        [ordered]@{ name = "cut: $($s[0])"; input = [ordered]@{ op = 'cut'; room = $s[1]; frames = [object[]]$s[2] } }
    }

    $join = { param($n, $packets) [ordered]@{ name = "join: $n"; input = [ordered]@{ op = 'join'; packets = [object[]]@($packets) } } }
    $three = @(Get-NvDeviceBleCut 30 @($ping))
    & $join 'one frame in one packet' @(Get-NvDeviceBleCut 100 @($ping))
    & $join 'one frame in three' $three
    & $join 'two frames' @(Get-NvDeviceBleCut 40 @($ping, (New-NvDeviceBleFrame 5)))
    & $join 'over the wrap of the number' @(Get-NvDeviceBleCut 20 @((New-NvDeviceBleFrame 1300)))
    & $join 'a frame not finished yet' $three[0..1]
    & $join 'a length no frame has is the frame reader''s to refuse' @('80ffffffff01')
    & $join 'a length of 0 is too' @('c000000000')
    & $join 'an empty packet' @('')
    & $join 'a head and nothing else' @('80')
    & $join 'a head and nothing else inside a frame' @($three[0], '01')
    & $join 'a packet lost' @($three[0], $three[2])
    & $join 'a packet twice' @($three[0], $three[0])
    & $join 'the first number is not 0' @('c10100000000')
    & $join 'a first packet inside a frame' @($three[0], ('81' + $three[1].Substring(2)))
    & $join 'a later packet with no frame open' @('400100000000')
    & $join 'a later packet after a whole frame' @('c00100000000', '4101')
    & $join 'less than the length field in a first' @('80010000')
    & $join 'more bytes than the frame has' @('c0010000000000')
    & $join 'a last bit before the frame''s end' @('c00200000000')
    & $join 'no last bit on the frame''s end' @('800100000000')
    & $join 'more than the frame has in a later packet' @('800200000000', '410102')
} -Expect {
    param($In, $Name)
    switch ([string]$In.op) {
        'cut' { return [ordered]@{ packets = [object[]]@(Get-NvDeviceBleCut ([int]$In.room) ([string[]]@($In.frames))) } }
        'join' { return (Get-NvDeviceBleJoin ([string[]]@($In.packets))) }
        default { throw "no such op: $($In.op)" }
    }
}
