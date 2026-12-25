# tests/vectors/jobs-when.ps1: native/vectors/jobs-when.json. What chatq -At
# 13:00 and -In 2h mean, as ConvertFrom-ChatqWhen (src/commands.ps1) reads
# them, called directly (the console's own wrapper is overlay-console's
# 'when' kind). chatq-core's when.rs answers it, and so does the console's
# model, which calls that port.
#
# input: at and in (the two parameters; null or left out = not given), now
# ("HH:mm:ss.fff", the clock's time of day) and date (the clock's day,
# "yyyy-MM-dd"; left out = the PC's own today). answer: {kind, error, days,
# time}. kind: 'none' (the function gave $null), 'time' (days = whole days
# after the clock's day, time = "HH:mm:ss.fff"), 'use' (the function's own
# throw, error = its text) or 'net' (a .NET call under it threw, in -In a
# digit that is not 0-9 or a time past the end of 9999: the text is the
# engine's, which differs by edition and language, so none is kept).
#
# Relative days, because [datetime]::TryParse of a bare time takes its day
# from DateTime.Now, which no clock seam reaches (Use-NvTimeZone says so): a
# case with no date runs on the PC's real day and says only how many days on
# from it. A case that names a day in the value gives a fixed date too.
# Culture en-US (TryParse reads it). No zone: the function adds to
# wall-clock times and compares them, so a DST change never enters.
#
# Left out, with the reason:
# - a bare "24:00": TryParse refuses it on 5.1 and reads it as the next
#   midnight on Core, and one port cannot answer both;
# - an -In part of a millisecond over half: AddMinutes, AddHours and AddDays
#   round to the nearest ms on 5.1 and cut the rest off on Core (0.00001m,
#   0.6 ms, is 1 ms and 0), so the one port cannot answer a part over half.
#   It rounds as 5.1 does, the edition the product runs;
# - a fraction that rounds past the end of 9999 ('9999-12-31 23:59:59.99999995'):
#   5.1's TryParse throws (an error text of its own), Core's answers false (the
#   function's own throw), so the one port cannot answer both;
# - the forms TryParse takes that the port refuses (a date is only yyyy-M-d or
#   M/d/yyyy; a time takes no zone suffix), each True on 5.1 en-US and left
#   out on purpose, because one port cannot read all of TryParse's leniency
#   (native/SPEC.md 8 risk 3; the console says 'not a time' for them): a month
#   and day without a year ('12/1', 'Dec 1'), a two digit year ('12/1/26'), a
#   year first with slashes ('2026/12/1'), month names ('Dec 1 2026'), a year
#   and month ('2026-12'), other separators ('12-1-2026', '12.1.2026', '1.5'),
#   a zone suffix ('13:00 +09:00', '2026-12-01 09:00 Z', '2026-12-01T09:00Z'),
#   and a time before the date ('9:00 AM 12/1/2026'). The refusal side is
#   pinned for the T joiner ('2026-12-01T09:00:00.' is False, though the same
#   dot after a space is True);
# - a passed bare time with the clock at the end of 9999 (AddDays(1) throws):
#   the bare time's day is the PC's real one, which the clock cannot match.

function Add-NvJwCase([string]$Label, $At, $In, [string]$Clock = '10:00:00.000', $Date = $null, [switch]$NoAt, [switch]$NoIn) {
    $f = [ordered]@{}
    if (-not $NoAt) { $f.at = $At }
    if (-not $NoIn) { $f.in = $In }
    $f.now = $Clock
    if ($Date) { $f.date = $Date }
    [ordered]@{ name = $Label; input = $f }
}

function Get-NvJwAnswer($In) {
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $day = if ($In.PSObject.Properties['date']) { [string]$In.date } else { [datetime]::Now.ToString('yyyy-MM-dd', $inv) }
    $at = [datetime]::ParseExact("$day $([string]$In.now)", 'yyyy-MM-dd HH:mm:ss.fff', $inv)
    # the stamp Use-NvClock takes: this PC's own offset at that wall time, so
    # the clock reads back as exactly $at
    $off = [System.TimeZoneInfo]::Local.GetUtcOffset($at)
    $stamp = $at.ToString('yyyy-MM-ddTHH:mm:ss.fff', $inv) + $(if ($off -lt [TimeSpan]::Zero) { '-' } else { '+' }) + $off.ToString('hh\:mm', $inv)
    $a = @{}
    if ($In.PSObject.Properties['at']) { $a.At = [string]$In.at }
    if ($In.PSObject.Properties['in']) { $a.In = [string]$In.in }
    $err = $null
    $r = $null
    try { $r = Use-NvClock $stamp { Use-NvCulture 'en-US' { ConvertFrom-ChatqWhen @a } } }
    catch { $err = [string]$_.Exception.Message }
    if ($null -ne $err) {
        if ($err -cmatch "^-(In|At) '") { return [ordered]@{ kind = 'use'; error = $err; days = $null; time = $null } }
        return [ordered]@{ kind = 'net'; error = $null; days = $null; time = $null }
    }
    if ($null -eq $r) { return [ordered]@{ kind = 'none'; error = $null; days = $null; time = $null } }
    return [ordered]@{
        kind = 'time'; error = $null
        days = [int](($r.Date - $at.Date).TotalDays)
        time = $r.TimeOfDay.ToString('hh\:mm\:ss\.fff', $inv)
    }
}

Register-NvVector -Name 'jobs-when' -About "ConvertFrom-ChatqWhen (src/commands.ps1) called directly: -In (the regex and unit rule, sub-ms rounding, the end of 9999), -At (the TryParse forms a person types in en-US, the day added once a bare time has passed, the ISO T joiner, a fraction of a second of any length) and the cases of neither or both, under a fixed clock and culture en-US" -Cases {
    $now = '10:00:00.000'
    $d = '2026-11-30'
    # neither, both, and what counts as not given
    Add-NvJwCase 'neither left out' $null $null -NoAt -NoIn
    Add-NvJwCase 'neither null' $null $null
    Add-NvJwCase 'neither empty' '' ''
    Add-NvJwCase 'in wins over at' '13:00' '30m'
    Add-NvJwCase 'in wins over a bad at' 'abc' '30m'
    Add-NvJwCase 'a bad in is not saved by at' '13:00' 'abc'
    Add-NvJwCase 'empty in falls to at' '13:00' ''
    Add-NvJwCase 'null in falls to at' '13:00' $null
    Add-NvJwCase 'empty at, in given' '' '45m'
    Add-NvJwCase 'at alone, in left out' '13:00' $null -NoIn
    Add-NvJwCase 'in alone, at left out' $null '2h' -NoAt
    Add-NvJwCase 'blanks in are given, and not a time' '13:00' '   '
    Add-NvJwCase 'blanks at are given, and not a time' '   ' $null
    # in: 90m, 2h, 1d
    foreach ($v in '90m', '2h', '1d', '90', '45min', '3hr', '2H', '1D', '5MIN', '3HR', '1.5h', '0.5d', '2.25m', '0', '0m', '0.0h', '007m', '  45m  ', '2 h', '1  d', '10 min', '1.5 hr') {
        Add-NvJwCase "in $v" $null $v
    }
    Add-NvJwCase 'in with an ideographic space around' $null ((U '\u3000') + '30m' + (U '\u3000'))
    Add-NvJwCase 'in a trailing new line' $null "30m`n"
    Add-NvJwCase 'in across midnight' $null '45m' '23:30:00.000'
    Add-NvJwCase 'in to the last millisecond of the day' $null '1m' '23:58:59.999'
    Add-NvJwCase 'in 2m across the year' $null '2m' '23:59:00.000' '2026-12-31'
    Add-NvJwCase 'in 24h is a day on' $null '24h'
    Add-NvJwCase 'in 1440m is a day on' $null '1440m'
    Add-NvJwCase 'in 2900000d, near the end of 9999' $null '2900000d' $now '2026-11-30'
    Add-NvJwCase 'in 3000000d, past the end of 9999' $null '3000000d' $now '2026-11-30'
    Add-NvJwCase 'in 99999999999d overflows' $null '99999999999d' $now '2026-11-30'
    Add-NvJwCase 'in 4000000000000m overflows' $null '4000000000000m' $now '2026-11-30'
    Add-NvJwCase 'in the end of 9999 by a minute' $null '1m' '23:59:00.000' '9999-12-31'
    Add-NvJwCase 'in 0 at the end of 9999' $null '0' '23:59:59.999' '9999-12-31'
    # in: not a time
    foreach ($v in 'abc', '-5m', '+5m', '1,5h', '1h30m', 'h', '5x', '5 minutes', '1e3', '.5h', '5.h', '1.2.3h', '13:00', '2m3', "2`th", '0x10', 'Infinity', '1_000') {
        Add-NvJwCase "in not a time: $v" $null $v
    }
    Add-NvJwCase 'in Hangul' $null (U '\ud55c\uae00')
    Add-NvJwCase 'in Hangul and an astral' $null (U '30\ubd84 \ud83d\ude00')
    Add-NvJwCase 'in an astral alone' $null (U '\ud83d\ude00')
    Add-NvJwCase 'in a unit after Hangul digits' $null (U '\uc77c\uc774h')
    Add-NvJwCase 'in an Arabic-Indic digit, a number the regex takes and the cast cannot' $null ((U '\u0661') + 'h')
    # at: a time of day
    foreach ($v in '13:00', '09:59', '10:00', '9:00', '0:00', '00:00', '23:59', '13:00:30', '10:00:00.5', '09:00:00.1230', '9:00:00.999', '1:00 PM', '1:00PM', '1:00 pm', '12:00 AM', '12:30 AM', '12:00 PM', '11:59 PM', '9:15:20 AM', '1 PM', '12 AM', '0:30 AM', '13:00 PM', '13:00 AM', '0:30 PM', '25:00 PM', '  13:00  ', "13:00`n") {
        Add-NvJwCase "at $v" $v $null
    }
    Add-NvJwCase 'at 10:00 when the clock is half a second on' '10:00' $null '10:00:00.500'
    Add-NvJwCase 'at 10:00 when the clock is a ms before' '10:00' $null '09:59:59.999'
    Add-NvJwCase 'at 00:05 after midnight, clock 23:59:30' '00:05' $null '23:59:30.000'
    Add-NvJwCase 'at 23:59:45, clock 23:59:30' '23:59:45' $null '23:59:30.000'
    Add-NvJwCase 'at 23:59:30, equal' '23:59:30' $null '23:59:30.000'
    Add-NvJwCase 'at 00:00, clock 00:00:00' '00:00' $null '00:00:00.000'
    Add-NvJwCase 'at 00:00, clock 00:00:00.001' '00:00' $null '00:00:00.001'
    Add-NvJwCase 'at 08:00, clock at the end of the day' '08:00' $null '23:59:59.999'
    # at: a date, alone or with a time
    foreach ($v in '2026-12-01 09:00', '2026-11-29 09:00', '2026-11-30 09:00', '2026-12-01', '2026-12-01T09:30', '2026-12-01T09:30:15', '12/1/2026 9:00 PM', '12/25/2026', '1/2/2027 23:45', '2026-1-5 08:00', '2028-02-29 12:00', '2027-02-29 12:00', '2026-12-31 23:59:59', '9999-12-31 23:59:59', '9999-12-31', '2026-11-31 09:00', '2026-13-01 09:00', '2026-00-10', '0000-01-01', '0001-01-01', '2026-12-01 25:00', '  2026-12-01 09:00  ', '2026-12-01 09:00:00.1234567') {
        Add-NvJwCase "at $v" $v $null $now $d
    }
    # at: not a time
    foreach ($v in 'noon', '25:00', '13:60', '13:00:60', '13', 'abc', '2h', ':', '13:', '13:00:', '-1:00', '13:00 sharp') {
        Add-NvJwCase "at not a time: $v" $v $null
    }
    Add-NvJwCase 'at Hangul' (U '\uc624\ud6c4 3\uc2dc') $null
    Add-NvJwCase 'at an astral' (U '\ud83d\ude00 13:00') $null
    Add-NvJwCase 'at Hangul and astral' (U '\ud55c\uae00 \ud83d\ude00') $null
    # how a date and a time are joined: ISO takes a T or t (a space around it
    # too) before an hh:mm[:ss] and nothing else; a slash date takes none
    foreach ($v in '12/1/2026T09:00', '12/1/2026t09:00', '12/1/2026 T09:00', '2026-12-01t09:00', '2026-12-01T 09:00', '2026-12-01 T09:00', '2026-12-01 t09:00', '2026-12-01T9:00', '2026-12-01T09:00 PM', '2026-12-01T09:00:00.5', '2026-12-01T09:00:00.', '2026-12-01t09:00:00.', '2026-12-01T09:00.', '2026-12-01T09:00:00.5 PM', '2026-12-01T09:00:00. PM', '2026-12-01T09:00:5', '2026-12-01T09:5', '2026-12-01T', '2026-12-01TT09:00', '2026-1-5T08:00', '2026-12-01T09:00t', '2026-12-01 9:00', '2026-12-01 09:00:00.5') {
        Add-NvJwCase "at $v" $v $null $now $d
    }
    # the shapes of a time of day
    foreach ($v in '1:5', '1:5 PM', '1:5:3', '1:05:3', '13:00:5.5', '09:00:00.', '9:00:00. PM', '1:00:00.1234567', '1:00:00.12345678', '1:00:00.12345674', '1:00:00.12345675', '1:00:00.99999995', '1:00:59.99999995', '23:59:59.99999995', '1:00:00.0000000001', '1:00:00.1234567890123', '1:60', '001:00', '1:005', '1:00:005', '1:00 P', '1:00  pm', '1:00 Pm') {
        Add-NvJwCase "at $v" $v $null
    }
    # in: a part of a millisecond; only a part under half a ms is a case
    foreach ($v in '0.00000833m', '0.0000125h', '0.0000000083h', '0.00000000578d', '1.0000083m') {
        Add-NvJwCase "in $v, under half a ms" $null $v
    }
} -Expect {
    param($In, $Name)
    return (Get-NvJwAnswer $In)
}
