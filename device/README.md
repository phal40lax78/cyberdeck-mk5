# chatq desk device firmware

This folder is the firmware for the desk device (spec: docs/desk-device-spec.md),
a Waveshare ESP32-S3-Touch-AMOLED-1.75C: round 466x466 AMOLED, CST9217
touch, AXP2101 power chip, ESP32-S3R8 with 32 MB flash and 8 MB PSRAM.

## What it is now

All of the spec's milestones. The device pairs over the USB cable, joins the
WiFi and listens on port 47216, and is on Bluetooth while the PC does not
reach it there (spec 6.1). The main screen shows the
overlay's skin, animated, with usage at 10 o'clock, alerts at 12 and the chats
down the right. A pull from each side opens a page, and a tap on a chat opens its
card (spec 8.2). All of it was seen there with the overlay's own link and
made-up chats (spec 10.9). Speech, answers and demo mode came after it. From
0.2.0 a new firmware comes over WiFi (below), 0.2.1 draws Korean, 0.3.0 has the
Settings page in the game's style, with power off, restart and a chime, and
0.3.1 says resets, clocks and the ask to continue as the panel does, 0.4.0
keeps the last four WiFi networks and joins the one it finds, and 0.5.0 takes a
new one from a phone too (spec 10.4). How to use it is
in [docs/guide-overlay.md](../docs/guide-overlay.md).

The M0 bring-up checks are still in it, on the serial commands below: the
report, the I2C scan, the AXP2101, the radius and alignment charts, the fill
test, the JPEG timing, LittleFS and the flash above 16 MB.

It runs on the board. What was seen there, and what is still to check, is in
spec 10.8 and 10.9.

Every setting in the code that nobody has checked on the board is marked
`unverified, M0 checks`. Search for that phrase to find them.

## Pairing from the PC

Use the overlay's **Settings... > Desk device** page
([docs/guide-overlay.md](../docs/guide-overlay.md), "The desk device"). Close
any serial monitor first: the port has one owner. The device shows a 6-digit
code while it is not paired (when paired: hold the character, then PAIR OR
ADD WIFI).

The page runs `chatq-overlay.exe --device-op <data>`, where `<data>` is chatq's
`data` folder, and so can you, for a test folder or an older overlay (1.6.25 to
1.6.32 have the command and no page). In PowerShell, with the two paths set:

    $exe = 'C:\path\to\chatq-overlay.exe'
    $data = 'C:\path\to\chatq\data'
    $OutputEncoding = [Text.UTF8Encoding]::new($false)
    $code = Read-Host 'Code on the device'
    $ssid = Read-Host 'WiFi name (2.4 GHz)'
    $pass = [Net.NetworkCredential]::new('', (Read-Host 'WiFi password' -AsSecureString)).Password
    @{ op = 'pair'; code = $code; ssid = $ssid; pass = $pass } | ConvertTo-Json -Compress |
      & $exe --device-op $data | Out-Host

Then tap Accept on the device within 60 s. Typed at `Read-Host`, the password
stays out of the shell's history. `op = 'wifi'` with the same fields adds a
network alone, and `@{ op = 'probe' }` only asks the device to answer. A code
lives 120 s; tap the screen for a new one. The radio is 2.4 GHz only: a 5 GHz
network shows as "no such network".

The device keeps the last four networks, newest first: the same name again
replaces its password, and a fifth drops the oldest. It goes through them from
the newest and joins the one it finds; after a lost join it tries that one
first (`src/sys/rounds.h`).

On the screen, PWR turns it off and on, a tap on a dark screen only wakes it,
and BOOT or a swipe is one step back. Hold the character for Settings: brightness, the
skin, pair again, add WiFi, forget this PC.

## Build

PlatformIO is installed under the repo's `data/` folder, never in a system
or roaming location. `platformio.ini` sets `core_dir = ../data/platformio`
for that, relative to the current folder, so run it from `device/`:

    pio run -e esp32s3-175c

On Windows, run `pio` from PowerShell or cmd, not Git Bash: PlatformIO's
ESP-IDF tool installer refuses to run while `MSYSTEM` is set, and the build
then fails with the compiler not found. Set `PYTHONUTF8=1` before
`pio run -t upload` or `esptool`, or they crash drawing the progress bar on a
non-UTF-8 console. Both were found on 2026-12-22 (spec 10.8).

Output is in `device/.pio/build/esp32s3-175c/`: `bootloader.bin`,
`partitions.bin`, `firmware.bin`. The first build downloads the platform
(pioarduino 55.03.311, Arduino-ESP32 3.3.11), LVGL, JPEGDEC, NimBLE-Arduino
and ArduinoJson, so it needs the network and takes a while. GFX, SensorLib and
XPowersLib come from `lib/`: the vendor's copies, no file edited, with files the
build never compiles removed (`NOTICE` lists them).

Options, in `build_flags` if you need them:

- `-DM0_NO_IMAGE_VERIFY` leaves out `esp_image_verify`, if it does not link.
- `-DM0_LVGL_SWAPPED=1` makes LVGL swap the bytes itself, if the colours on
  the screen come out wrong.

The test image is `test/assets/frame.jpg`, made by `test/assets/make_frame.ps1`,
and turned into `src/m0/frame_jpg.h` by `tools/jpg_to_header.py`. You only need
them again to change the image (see the headers of both).

## The Panel firmware

`src/ui/panel/` is the PC's Panel view on the round screen, in place of
Character view. It is a firmware of its own, with the same board, link and
pairing, so one device shows one or the other. **Firmware** on the PC's Desk
device page changes it, where the VSIX carries both and the device has 0.5.0 or
newer:

    pio run -e esp32s3-175c-panel

`esp32s3-175c-panel-dev` adds the commands of `-dev` below. **Update firmware**
keeps the one the device has. A Panel firmware older than 0.5.0 does not say
that it is one, and an update makes it a Character one. Its lists and pages have
run on the board; its colours by the PC's theme and its screens for an update,
charging, the clock and a reboot have not yet.

## An update over WiFi

A device with firmware 0.2.0 or newer takes the next one from the PC: **Update
firmware** on the Desk device page, then Install on its screen. For a build to
carry both, commit `device/`, raise `CHATQ_FW` in `src/link/cable.h`, build
`esp32s3-175c` and `esp32s3-175c-panel` and run, from the repo's root:

    python device/tools/image.py device/.pio/build/esp32s3-175c/firmware.bin
    python device/tools/image.py device/.pio/build/esp32s3-175c-panel/firmware.bin

They leave `chatq-device.bin` and `chatq-device.json`, and the same two of
`chatq-device-panel`, in `data/device-image`, which `tools/pack.ps1` puts into
the VSIX while HEAD's `device/` is the one they were built from. A change to anything in `device/` needs the image again.

A new firmware is on probation for its first minute. If it crashes four times
before that, the device goes back to the one before by itself. To see that
happen, build with `-DCHATQ_CRASH_AT_START`.

After any crash the device sends the PC a report, which is written to
`data/logs/device.log`: what kind, how long after the start, and the addresses
it was at. Turn those into source lines with the `firmware.elf` of the same
build:

    xtensa-esp32s3-elf-addr2line -pfiaC -e firmware.elf 4201abcd 42000001

## The fonts

`src/ui/fonts/*.c` are made with `lv_font_conv` 1.5.3; the `Opts:` line at the
top of each has its command. `font_ko14.c` to `font_ko28.c` are Korean, from
`IBMPlexSansKR-Medium.ttf` (`NOTICE` says where to get it): the 2,350
syllables of KS X 1001, which are those Python's `euc_kr` codec can encode, and
the letters U+3131 to U+3163. A Latin font names the Korean one it falls back
to with `--lv-fallback`. A font that shows a chat's words needs one; those for
figures and headings have none.

The page of the hotspot has a font of its own, `src/sys/hotspot_font.h`, made by
`tools/font_to_page.py`, which says how to run it.

## Seeing the screen from the PC

`pio run -e esp32s3-175c-dev` is the same firmware with more commands: `shot`
prints the screen, `slow` prints and empties the record of passes over 45 ms, with
what each stage took and which task had each core, and of every touch and what it
was read as, `tap X Y` touches it, `hold X Y` for 1.5 s, `drag X Y X2 Y2` pulls across it, `boot`
presses BOOT, and `demo N` shows a sample list and plays one event of it (`demo 0`
loads it, `demo 13` opens a sample permission and `demo 14` a sample question,
`demo 15` a sample line of two boxes, `demo 16` to `18` sample question
menus, which send nothing, `demo 23` the charging ring, `demo 24` the clock,
`demo 26` to `28` pretend the cable out, in and as it is,
`demo 34` blinks OPEN and sends nothing, `demo 40` to `47` show a question in
its chat's card (at rest, picked, held, sending, show-only, four long ones at
their top and scrolled, answered), `demo 48` takes the first alert away,
`demo 49` fills the usage ring, `demo 50` to `53` show the Panel firmware in the PC's
colours, dark, light and high contrast, `demo 29` is PWR, `demo 30` only tells how the screen stands, and `demo 31` to `33`
stand for **Always on** at Off, Plugged in and Always until a restart; `hud::demo` has the rest).
`tools/shot.py` sends commands, then saves the screen as a PNG, the part
outside the round glass in grey (it needs pyserial, which PlatformIO's own
Python has):

    python tools/shot.py COM5 main.png
    python tools/shot.py COM5 settings.png boot
    python tools/shot.py COM5 next.png "tap 233 300"

The picture is what is sent to the panel, not what the panel shows: brightness
and a wrong panel setting are not in it. Do not leave this build on a device in
use: a program on the PC could accept a pairing by itself.

## The link code and its vectors

`src/link/` is the device's side of the link (spec 6.2 to 6.4): framing,
sealing, the session and the messages. It holds no socket or screen code.

`pio run -e esp32s3-175c-vectors` builds a test firmware in its place: it runs
the cases of `native/vectors/device-*.json` and a few of its own, and prints
over USB, every 5 s, one line per failed case and then
`vectors: N passed, M failed`. The cases reach it as `test/vectors_link.h`
(and `vectors_pack.h` for the skin pack reader, `src/skin/pack.*`),
made by `python tools/vectors_to_c.py`; run it again when a vector changes
(the test suite runs it with `--check`).

## The first flash

Do it once, with the board on USB. It follows spec 10.6. Replace `COM5` with
the board's port. Use the esptool that PlatformIO installed (under
`data/platformio/packages/tool-esptoolpy/`) or any esptool 4.x or 5.x.

Found on the first board (spec 10.8): `esptool` reaches the ROM loader by
itself over the board's USB, so step 1's BOOT is a fallback. The platform's
`espefuse` fails to import `bitstring`; `esptool get-security-info` reads
the same security flags. The stub stops reading at two blocks
(0x4C7000, 0x4F9000): read in pieces, and read a piece that fails with
`--no-stub`.

**Never run an espefuse write command.** Secure boot and flash encryption are
one way: once their eFuses are burnt, an image that is not signed, or not
encrypted with the chip's key, never runs again. This README uses only the
read-only `espefuse summary`.

1. **Reach the ROM loader.** Hold BOOT, then plug the board in or press
   RESET, then let go. The chip waits for esptool on its USB port. Note
   whether `esptool` can also reset into it without BOOT (T2-1). Reaching
   it here is the first proof of the way back, before anything is erased.

2. **Look, change nothing.**

       espefuse --chip esp32s3 --port COM5 summary
       esptool --chip esp32s3 --port COM5 flash_id

   `summary` must show three things, or the first flash stops here:
   no secure boot, no flash encryption, and the ROM loader's download mode
   and its USB path still on. From memory, unverified, the eFuses to look at
   are `SECURE_BOOT_EN` (must be 0), `SPI_BOOT_CRYPT_CNT` (must be 0), and
   `DIS_DOWNLOAD_MODE`, `DIS_USB_JTAG`, `DIS_USB_SERIAL_JTAG_DOWNLOAD_MODE`
   (all must be 0). Copy the real names and values that your esptool prints
   into spec 10.7. `flash_id` should name a 32 MB part.

3. **Keep the vendor's demo.** Read the whole 32 MB to a file on the PC:

       esptool --chip esp32s3 --port COM5 read_flash 0 0x2000000 vendor-demo-32MB.bin

   It takes minutes. The file is the vendor's firmware: keep it, do not put
   it in this repo. Written back at offset 0 it gives the flash as it came
   (eFuses are not in it). Read the vendor's partition table from the copy:
   it is the 0xC00 bytes at offset 0x8000 (decode them with
   `gen_esp32part.py` from the Arduino core's `tools` folder) and note it.

4. **Erase the chip.**

       esptool --chip esp32s3 --port COM5 erase_flash

5. **Write the factory image at offset 0.**

       esptool --chip esp32s3 --port COM5 write_flash 0x0 chatq-device-factory.bin

Then reset: the factory file starts `app0`. Per T2-1, also try writing the
kept vendor copy back once (it should start as it came), then the factory file
again.

### Making `chatq-device-factory.bin`

The factory image is the bootloader, the partition table and the app merged
into one file, at the S3's offsets: bootloader at 0x0, partitions at 0x8000,
app at 0x10000. `otadata` (0xE000) is left blank, so the bootloader starts
`app0`.

    esptool --chip esp32s3 merge_bin -o chatq-device-factory.bin ^
      --flash_mode qio --flash_freq 80m --flash_size 32MB ^
      0x0 .pio/build/esp32s3-175c/bootloader.bin ^
      0x8000 .pio/build/esp32s3-175c/partitions.bin ^
      0x10000 .pio/build/esp32s3-175c/firmware.bin

(`^` continues a line in cmd; use `\` in a POSIX shell. esptool 5 spells the
command `merge-bin`.) `--flash_mode` and `--flash_freq` here are unverified,
M0 checks: use the ones `pio run -t upload`'s log shows for this board if
they differ.

### Getting back from a bad flash

Hold BOOT while the board resets or is plugged in. The ROM loader then waits
for esptool on USB, whatever is in the flash. Flash the factory image or the
kept vendor copy again (steps 4 and 5). That BOOT is wired to GPIO0 is the
pin table's word, second-hand; M0 confirms it (T2-1). Only an eFuse write
could remove this way back, and nothing here writes one.

`partitions16.csv` is the 16 MB fallback layout (spec 10.5), for if the
first build shows the flash cannot be used above 16 MB. The partition table
is for good: only the first flash writes it.

## The serial commands

Open the serial monitor (`pio device monitor`, 115200; the USB port is the
chip's own USB-Serial/JTAG). The board prints the report once at start. Send
one of these, one word per line (the chart and test pictures stay until BOOT):

| Command | What it does |
|---|---|
| `info` | the report again, the AXP2101 rails and the button levels |
| `power` | the AXP2101 alone: USB, battery, charger, charge setup and rails |
| `scan` | I2C scan |
| `radius` | the radius chart and touch readout |
| `align` | a labelled bar at each edge and a ring at r 231: equal bars and a whole ring mean the picture is centred on the glass |
| `fill` | R, G, B, white, black, then a moving partial rectangle |
| `jpeg` | decode and draw the 320x256 JPEG 100 times, print mean and worst |
| `hi-flash` | erase, write and read back the last 4 KB of the `fs` partition (above 16 MB), then format `fs` |
| `wipe-fs` | format the `fs` partition and check it again |
| `forget` | erase the pairing and the WiFi, then restart |
| `net` | WiFi state and address, whether paired, the session state, Bluetooth, the internal RAM left; no secrets |
| `log` | the device's own log, from before the last restart too; no secrets |
| `reboot` | restart |

The buttons work once `ready.` is printed, and each press is logged:

- **PWR, short:** screen off, then on again.
- **PWR, held 4 s:** power off, done by the AXP2101 itself. Hold it about
  half a second to start again.
- **BOOT:** one step back (above), or wakes the screen.

## What to read off, for T2-1 to T2-3

**T2-1, the board.**

- Serial report: chip is ESP32-S3 with its revision; flash is 32 MB both
  configured and physical; PSRAM is about 8 MB; every partition matches
  `partitions.csv` (spec 10.5); the running partition is `app0`; the OTA
  state; and the line that says whether `CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE`
  is defined (this settles spec 10.7's rollback question).
- `esp_image_verify` line: available or not.
- I2C scan: addresses 0x34 (AXP2101), 0x5A (touch), 0x6B (IMU), 0x40 and 0x18
  (audio), and whether 0x51 (an RTC) answers.
- AXP2101 block: VBUS, battery, charger state, rails.
- Touch: touch the radius chart; the readout shows x, y and the distance from
  the centre, and the serial prints each press and release. The INT edge count
  says whether the interrupt pin works. Note the BOOT and PWR levels from `info`.
- On the PC: the USB port appears with no driver installed; note the ids
  and which driver, and that `Serial` speaks.
- The radius chart has circles every 4 pixels from r205 to r233. The visible
  radius is the largest ring that you can still see whole at the glass.
- ESPmDNS runs only once the device is paired.

**T2-2, the redraw.** `fill` shows each colour with no green line, no shift
and no torn rows, and the moving rectangle leaves no trail. The `fill` output
counts "odd areas": flushes whose area was not even in x, y, width or height.
If that count is not 0 anywhere, and a shift or a line shows, the odd strips
are why (LVGL cuts an area into as many rows as the buffer holds, and that
number can be odd); report it. If the colours are wrong, try `-DM0_LVGL_SWAPPED=1`.

**T2-3, the JPEG.** `jpeg` prints the decode, draw and total mean and worst
times over 100 frames. The budget is 66.7 ms, a frame at 15 frames a second.
These numbers go into spec 10.5.
