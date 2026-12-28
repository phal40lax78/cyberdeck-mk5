# tests/vectors/phone-devices.ps1: native/vectors/phone-devices.json, what
# ConvertFrom-ChatqJoinDevices (src/phone.ps1) makes of a Join listDevices
# answer, as the phone setup window's `devices` op hands it on
# (Invoke-ChatqPhoneSetupOp, src/phone-setup.ps1): a code and a message, or
# the rows. The keys, ids and names are invented.
# The Rust side is native/crates/chatq-core/src/joindevices.rs.

function New-NvJoinDevices {
    param([string]$Name, [string]$Body)
    return [ordered]@{ name = $Name; input = [ordered]@{ body = $Body } }
}

Register-NvVector -Name 'phone-devices' -About 'What ConvertFrom-ChatqJoinDevices (src/phone.ps1) makes of the body of a Join listDevices answer, mapped as the window''s devices op maps it: code and error where Join did not list (both null else), and rows of id, name, model and type, the three groups last, or none on a refusal. The values are invented.' -Cases {
    New-NvJoinDevices 'two records' '{"success":true,"records":[{"deviceId":"aaaa1111","deviceName":"Pixel 8","deviceType":1,"model":"Pixel 8 Pro"},{"deviceId":"bbbb2222","deviceName":"Tablet","deviceType":2,"model":"Tab"}]}'
    New-NvJoinDevices 'no records' '{"success":true,"records":[]}'
    New-NvJoinDevices 'records null' '{"success":true,"records":null}'
    New-NvJoinDevices 'no records key' '{"success":true}'
    New-NvJoinDevices 'one record, not in a list' '{"success":true,"records":{"deviceId":"aaaa1111","deviceName":"Pixel 8","deviceType":1,"model":"P"}}'
    New-NvJoinDevices 'a nameless device' '{"success":true,"records":[{"deviceId":"cccc3333"}]}'
    New-NvJoinDevices 'records with no id are left out' '{"success":true,"records":[null,{},{"deviceName":"x"},{"deviceId":""},{"deviceId":null},{"deviceId":0},{"deviceId":false},{"deviceId":"dddd4444"}]}'
    New-NvJoinDevices 'a number for an id and a name, a text type' '{"success":true,"records":[{"deviceId":12,"deviceName":34,"deviceType":"phone","model":true}]}'
    New-NvJoinDevices 'names with other letters' '{"success":true,"records":[{"deviceId":"eeee5555","deviceName":"\uac24\ub7ed\uc2dc","deviceType":1,"model":""}]}'
    New-NvJoinDevices 'keys in other cases' '{"Success":true,"Records":[{"DEVICEID":"ffff6666","devicename":"Phone","DeviceType":3,"Model":"M"}]}'
    New-NvJoinDevices 'the key refused' '{"success":false,"userAuthError":true}'
    New-NvJoinDevices 'the key refused wins over success' '{"success":true,"userAuthError":true,"records":[]}'
    New-NvJoinDevices 'userAuthError false' '{"success":true,"userAuthError":false,"records":[]}'
    New-NvJoinDevices 'not listed, with a message' '{"success":false,"errorMessage":"quota used up"}'
    New-NvJoinDevices 'not listed, no message' '{"success":false}'
    New-NvJoinDevices 'not listed, an empty message' '{"success":false,"errorMessage":""}'
    New-NvJoinDevices 'no success at all' '{"records":[{"deviceId":"aaaa1111"}]}'
    New-NvJoinDevices 'success as a word' '{"success":"false","records":[]}'
    New-NvJoinDevices 'success zero' '{"success":0}'
    New-NvJoinDevices 'a number for a message' '{"success":false,"errorMessage":403}'
    New-NvJoinDevices 'a text for userAuthError' '{"success":true,"userAuthError":"false","records":[]}'
    New-NvJoinDevices 'records that are a word' '{"success":true,"records":"none"}'
    New-NvJoinDevices 'a byte order mark before the object' (U '\uFEFF{"success":true,"records":[]}')
    New-NvJoinDevices 'an empty body' ''
    New-NvJoinDevices 'white space' '   '
    New-NvJoinDevices 'null' 'null'
    New-NvJoinDevices 'false' 'false'
    New-NvJoinDevices 'zero' '0'
    New-NvJoinDevices 'an empty string' '""'
    New-NvJoinDevices 'an empty list' '[]'
    New-NvJoinDevices 'an empty object' '{}'
    New-NvJoinDevices 'a word' '"sorry"'
    New-NvJoinDevices 'a number' '5'
    New-NvJoinDevices 'not JSON' '<html><body>Bad gateway</body></html>'
    New-NvJoinDevices 'cut off' '{"success":true,"records":['
} -Expect {
    param($In, $Name)
    $d = ConvertFrom-ChatqJoinDevices ([string]$In.body)
    $rows = @()
    if (-not $d.Error) { $rows = @(@($d.Devices) | ForEach-Object { [ordered]@{ id = [string]$_.Id; name = [string]$_.Name; model = [string]$_.Model; type = [string]$_.Type } }) }
    return [ordered]@{ code = $(if ($d.Code) { [string]$d.Code } else { $null }); error = $(if ($d.Error) { [string]$d.Error } else { $null }); rows = @($rows) }
}
