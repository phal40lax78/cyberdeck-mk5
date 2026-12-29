// chatq desk device, milestone M2: the link to the PC proved end to end, over
// the cable and then WiFi, with the M0 bring-up checks still on the serial port.
// Serial commands (one word per line): info power scan radius align fill jpeg
// hi-flash wipe-fs forget net log
// reboot. A line starting `CQ1 ` is the PC's
// (spec 7.2).
#include <Arduino.h>
#include <LittleFS.h>
#include <esp_partition.h>
#include <esp_task_wdt.h>
#include <lvgl.h>

#include "board_175c.h"
#include "link/cable.h"
#include "link/mem.h"
#include "link/seal.h"
#include "link/tcp.h"
#include "m0/hw.h"
#include "m0/report.h"
#include "m0/ui.h"
#include "skin/store.h"
#include "sys/guard.h"
#include "sys/log.h"
#include "sys/nvs.h"
#include "sys/trace.h"
#include "sys/wifi.h"
#include "ui/glass.h"
#include "ui/hud.h"
#include "ui/loading.h"
#if CHATQ_PANEL
#include "ui/panel/panel.h"
#endif
#include "ui/screens.h"

namespace {

namespace cable = cqlink::cable;

bool g_fsOk = false;
bool g_uiOk = false;
bool g_wdtAdded = false;

constexpr uint32_t kWdtMs = 10000;
constexpr uint32_t kBatteryMs = 10000;
constexpr uint32_t kInUseMs = 5000;  // a touch or a button this long ago
// the PC's longest cable line comes in one burst; the core's queue holds 256
constexpr size_t kSerialRx = 2048;
constexpr size_t kSerialTx = 1024;  // some lines, for a print that does not wait

// The dev build (platformio.ini) can also be seen and worked over the cable:
// `shot`, `tap X Y`, `hold X Y`, `drag X1 Y1 X2 Y2`, `boot`; `wifi 0` leaves the network
// until `wifi 1`; `crash` is one on purpose. Never in the plain build, where the tap on the
// glass is what lets a PC pair (spec 7.2).
#if CHATQ_DEV
#define DEV_COMMANDS " shot boot crash slow"
#else
#define DEV_COMMANDS ""
#endif
#define COMMANDS "info power scan radius align fill jpeg hi-flash wipe-fs forget net log reboot" DEV_COMMANDS

void setupWatchdog() {
  esp_task_wdt_config_t cfg;
  cfg.timeout_ms = kWdtMs;
  // Core 0's idle task only, as the core's own build does (sdkconfig has
  // CHECK_IDLE_TASK_CPU0 and no CPU1). The loop task runs on core 1, and a
  // format that does not yield for 10 s would trip idle task 1 even with the
  // loop task unsubscribed.
  cfg.idle_core_mask = 0x1;
  cfg.trigger_panic = true;
  esp_err_t e = esp_task_wdt_reconfigure(&cfg);
  if (e == ESP_ERR_INVALID_STATE) e = esp_task_wdt_init(&cfg);  // core did not start it
  Serial.printf("task WDT: %u ms, panic on timeout: %s\n", static_cast<unsigned>(kWdtMs),
                e == ESP_OK ? "ok" : esp_err_to_name(e));
}

void addLoopTaskToWatchdog() {
  const esp_err_t e = esp_task_wdt_add(nullptr);
  // ESP_ERR_INVALID_ARG means the Arduino core had already subscribed it.
  g_wdtAdded = (e == ESP_OK || e == ESP_ERR_INVALID_ARG);
  Serial.printf("task WDT: loop task %s (%s)\n", g_wdtAdded ? "watched" : "NOT watched", esp_err_to_name(e));
}

// A format erases the whole 20 MB partition and takes longer than the
// watchdog allows, so the loop task steps out of it for the duration.
bool formatFs() {
  if (g_wdtAdded) esp_task_wdt_delete(nullptr);
  const uint32_t t0 = millis();
  const bool ok = LittleFS.format();
  Serial.printf("LittleFS format: %s in %lu ms\n", ok ? "ok" : "FAILED", static_cast<unsigned long>(millis() - t0));
  if (g_wdtAdded) esp_task_wdt_add(nullptr);
  return ok;
}

// Mount the "fs" partition; format it once if the first mount fails (a fresh
// partition has no filesystem); then write a file, read it back, remove it.
bool fsStart() {
  bool mounted = LittleFS.begin(false, "/littlefs", 10, "fs");
  if (!mounted) {
    Serial.println("LittleFS: mount failed, formatting once (first boot is expected to do this)");
    if (g_wdtAdded) esp_task_wdt_delete(nullptr);
    const uint32_t t0 = millis();
    mounted = LittleFS.begin(true, "/littlefs", 10, "fs");
    Serial.printf("LittleFS: format and mount %s in %lu ms\n", mounted ? "ok" : "FAILED",
                  static_cast<unsigned long>(millis() - t0));
    if (g_wdtAdded) esp_task_wdt_add(nullptr);
  }
  if (!mounted) return false;

  const char* path = "/m0check.txt";
  char want[48];
  snprintf(want, sizeof(want), "chatq m0 %lu", static_cast<unsigned long>(millis()));
  File f = LittleFS.open(path, "w");
  if (!f) {
    Serial.println("LittleFS: cannot open a file for writing");
    return false;
  }
  f.print(want);
  f.close();
  f = LittleFS.open(path, "r");
  String got = f ? f.readString() : String();
  if (f) f.close();
  LittleFS.remove(path);
  const bool same = got == want;
  Serial.printf("LittleFS: write/read check %s, %lu of %lu bytes used\n", same ? "ok" : "FAILED",
                static_cast<unsigned long>(LittleFS.usedBytes()), static_cast<unsigned long>(LittleFS.totalBytes()));
  return same;
}

// after a format: the packs are gone, and `stat` must say so
void fsFormatted() {
  dlog::mounted(g_fsOk);
  skin::store::begin(g_fsOk);
  cqlink::tcp::setFsFree(skin::store::freeBytes());
}

// Proves the app can write and read flash above 16 MB: the core's prebuilt
// libraries are configured for 16 MB (spec 10.8), and the fs partition runs to
// 32 MB. Writes a pattern to the last 4 KB sector of `fs`, reads it back, then
// formats the file system, since the raw write may have hit LittleFS's blocks.
void runHiFlash() {
  const esp_partition_t* fs =
      esp_partition_find_first(ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_ANY, "fs");
  if (!fs) {
    Serial.println("hi-flash: no fs partition");
    return;
  }
  const size_t off = fs->size - 4096;
  Serial.printf("hi-flash: sector at absolute 0x%08lX\n", static_cast<unsigned long>(fs->address + off));
  constexpr size_t kSector = 4096;
  uint8_t* out = static_cast<uint8_t*>(cqlink::psAlloc(kSector * 2));
  if (!out) return;
  uint8_t* in = out + kSector;
  for (size_t i = 0; i < kSector; i++) out[i] = static_cast<uint8_t>((i * 31 + 7) ^ (i >> 8));
  dlog::mounted(false);
  skin::store::begin(false);  // the player off the files before the unmount
  LittleFS.end();
  esp_err_t e1 = esp_partition_erase_range(fs, off, 4096);
  esp_err_t e2 = esp_partition_write(fs, off, out, kSector);
  memset(in, 0, kSector);
  esp_err_t e3 = esp_partition_read(fs, off, in, kSector);
  const bool same = memcmp(in, out, kSector) == 0;
  cqlink::psFree(out);
  Serial.printf("hi-flash: erase %s, write %s, read %s, data %s\n", esp_err_to_name(e1), esp_err_to_name(e2),
                esp_err_to_name(e3), same ? "MATCHES" : "DIFFERS");
  if (formatFs()) g_fsOk = fsStart();
}

void cmdInfo() {
  report::printAll();
  hw::pmuReport();
  hw::buttonsReport();
  Serial.printf("LittleFS: %s\n", g_fsOk ? "mounted and checked" : "not working");
}

// WiFi and the link as they are now. No key and no password.
void cmdNet() {
  char ip[16];
  wlan::ip(ip, sizeof(ip));
  Serial.printf("net: WiFi %s, ip %s\n", wlan::word(wlan::state()), ip[0] ? ip : "none");
  store::Config c;
  store::get(c);
  if (c.paired()) Serial.printf("net: paired, chatq-%.5s\n", c.id);
  else Serial.println("net: not paired");
  cqlink::wipe(&c, sizeof(c));
  const cqlink::tcp::Info i = cqlink::tcp::info();
  Serial.printf("net: %s, session %s, %d waiting, Bluetooth %s, last end: %s, link stack %u bytes never used\n",
                i.listening ? "listening on 47216" : "not listening", i.proven ? "up" : "none", i.waiting, i.ble, i.lastEnd,
                static_cast<unsigned>(i.stackFree));
  // what the radios and the AES hardware can use; `info` counts the RTC memory too
  Serial.printf("net: internal RAM free %u bytes, largest piece %u, least ever %u\n",
                static_cast<unsigned>(heap_caps_get_free_size(MALLOC_CAP_DMA)),
                static_cast<unsigned>(heap_caps_get_largest_free_block(MALLOC_CAP_DMA)),
                static_cast<unsigned>(heap_caps_get_minimum_free_size(MALLOC_CAP_DMA)));
}

bool isCommand(const String& word) {
  return !word.isEmpty() && word.indexOf(' ') < 0 && strstr(" " COMMANDS " ", (" " + word + " ").c_str());
}

// PWR turns the screen off and on. BOOT wakes it, and on a lit screen is one
// step back (spec 8.2).
void onButton(hw::Button b) {
  if (b == hw::Button::None || !g_uiOk) return;
  if (ui::dark()) {
    ui::setDark(false);
  } else if (b == hw::Button::Pwr) {
    ui::setDark(true);
    Serial.println("screen off");
  } else {
    screens::boot();
  }
}

void handleCommand(const char* text) {
  String line(text);
  line.trim();
  line.toLowerCase();
  if (line.isEmpty()) return;
#if CHATQ_DEV
  int x = 0, y = 0;
  if (g_uiOk && sscanf(line.c_str(), "tap %d %d", &x, &y) == 2) {
    Serial.printf("> tap %d %d\n", x, y);
    ui::tap(static_cast<int16_t>(x), static_cast<int16_t>(y));
    return;
  }
  if (g_uiOk && sscanf(line.c_str(), "hold %d %d", &x, &y) == 2) {
    Serial.printf("> hold %d %d\n", x, y);
    ui::hold(static_cast<int16_t>(x), static_cast<int16_t>(y));
    return;
  }
  if (sscanf(line.c_str(), "bus %d", &x) == 1) {
    hw::busMhz(x);
    Serial.printf("> bus %d, restarting\n", hw::busMhz());
    Serial.flush();
    delay(100);
    ESP.restart();
  }
  if (sscanf(line.c_str(), "wifi %d", &x) == 1) {
    cqlink::tcp::noWifi(!x);
    return;
  }
  if (g_uiOk && sscanf(line.c_str(), "demo %d", &x) == 1) {
    hud::demo(x);
    return;
  }
  int x2 = 0, y2 = 0;
  if (g_uiOk && sscanf(line.c_str(), "drag %d %d %d %d", &x, &y, &x2, &y2) == 4) {
    Serial.printf("> drag %d %d %d %d\n", x, y, x2, y2);
    ui::drag(static_cast<int16_t>(x), static_cast<int16_t>(y), static_cast<int16_t>(x2), static_cast<int16_t>(y2));
    return;
  }
#endif
  // Only a command is echoed: a `CQ1 ` line that lost its start could hold the
  // WiFi password.
  if (!isCommand(line)) {
    Serial.println("commands: " COMMANDS);
    return;
  }
  Serial.printf("> %s\n", line.c_str());
  if (line == "info") {
    cmdInfo();
  } else if (line == "power") {
    hw::pmuReport();
  } else if (line == "scan") {
    hw::i2cScan();
  } else if ((line == "radius" || line == "fill" || line == "jpeg" || line == "align") && !g_uiOk) {
    Serial.println("the screens are not available (LVGL did not start)");
  } else if (line == "radius" || line == "align" || line == "fill" || line == "jpeg") {
    // the test picture stays until BOOT
    screens::chart();
    ui::setDark(false);
    if (line == "radius") ui::showRadius();
    else if (line == "align") ui::showAlign();
    else if (line == "fill") ui::runFill();
    else ui::runJpeg();
  } else if (line == "hi-flash") {
    runHiFlash();
    fsFormatted();
  } else if (line == "wipe-fs") {
    dlog::mounted(false);  // as in runHiFlash
    skin::store::begin(false);
    LittleFS.end();
    if (formatFs()) g_fsOk = fsStart();
    fsFormatted();
  } else if (line == "forget") {
    screens::forget();
  } else if (line == "net") {
    cmdNet();
  } else if (line == "log") {
    dlog::print();
#if CHATQ_DEV
  } else if (line == "crash") {
    abort();
  } else if (line == "slow") {
    trace::print();
  } else if (line == "shot") {
    if (glass::on()) glass::shot();
    else if (g_uiOk) ui::shot();
  } else if (line == "boot") {
    onButton(hw::Button::Boot);
#endif
  } else if (line == "reboot") {
    dlog::line("restart asked for over the cable");
    dlog::flush();
    Serial.flush();
    delay(100);
    ESP.restart();
  }
}

// One line at a time, the PC's to the cable and the rest to the commands.
// Nothing is echoed here, and the buffer is wiped: it may have held secrets.
void readSerial() {
  static char line[cable::kLineMax];
  static size_t n = 0;
  static bool tooLong = false;
  while (Serial.available()) {
    const char c = static_cast<char>(Serial.read());
    if (c != '\n' && c != '\r') {
      if (n < sizeof(line) - 1) line[n++] = c;
      else tooLong = true;
      continue;
    }
    line[n] = 0;
    // whoever sent a line reads the answer: that one may wait for room
    Serial.setTxTimeoutMs(cable::kAnswerWaitMs);
    if (tooLong) Serial.println("line too long, dropped");
    else if (!strncmp(line, "CQ1 ", 4)) cable::handle(line + 4, n - 4);
    else handleCommand(line);
    Serial.setTxTimeoutMs(0);
    cqlink::wipe(line, sizeof(line));
    n = 0;
    tooLong = false;
  }
}

}  // namespace

void setup() {
  // First: the two DMA draw buffers, before anything fragments internal RAM.
  const bool buffersOk = ui::allocBuffers();

  Serial.setRxBufferSize(kSerialRx);  // before begin
  Serial.setTxBufferSize(kSerialTx);
  Serial.begin(115200);
  const uint32_t t0 = millis();
  while (!Serial && millis() - t0 < 3000) delay(10);  // USB CDC: wait briefly for the host
  // A program on the PC that has read the port and closed it again leaves it full, and
  // the core tries 20 times this long before it gives a print up: at its own 100 ms the
  // lines below once took 80 s. A reader makes room well within it.
  Serial.setTxTimeoutMs(1);
  Serial.println();
  Serial.printf("=== chatq desk device, M2, firmware %s ===\n", cable::kFwVersion);
  if (!buffersOk) Serial.println("WARNING: the two DMA draw buffers did not allocate");

  dlog::begin();
  guard::begin();
#if CHATQ_DEV
  trace::begin();
#endif

  report::markValidIfRollback();
#if CHATQ_CRASH_AT_START
  // a bad update, to see it gone back from (T2-12); never in a release. After the
  // line above: before it, the bootloader itself goes back at the first crash.
  abort();
#endif
  setupWatchdog();
  report::printAll();

  hw::i2cBegin();
  hw::i2cScan();
  if (hw::pmuInit()) hw::pmuReport();
  else Serial.println("AXP2101: no answer");
  if (!hw::touchInit()) Serial.println("touch: not found");
  if (!hw::displayInit()) Serial.println("display: init failed");

  g_uiOk = buffersOk && hw::gfx && ui::init();
  if (!g_uiOk) Serial.println("LVGL: init failed, the screens are not available");
  store::begin();
#if CHATQ_PANEL
  hud::panel::wearSaved();  // before the first picture
#endif
  if (g_uiOk) loading::step(10);

  hw::brightness(store::bright());
  wlan::begin();  // the radio on before the first code (spec 10.2, random bytes)
  if (g_uiOk) {
    loading::step(35);
    screens::init();
    loading::step(65);
  }

  g_fsOk = fsStart();
  dlog::mounted(g_fsOk);
  skin::store::begin(g_fsOk);  // before the link task, which writes to it
  cqlink::tcp::begin(skin::store::freeBytes());
  if (g_uiOk) {
    loading::step(100);
    loading::chip(!store::anim());
  }
  addLoopTaskToWatchdog();
  report::printHeap("end of setup");
  Serial.println("ready. commands: " COMMANDS);
  // From here on a print never waits. The core waits up to 2 s for room once a program
  // on the PC has read the port and closed it again, and every touch would stand still.
  Serial.setTxTimeoutMs(0);
}

void loop() {
  static uint32_t batteryAt = 0;
  const uint32_t began = millis();
  esp_task_wdt_reset();
  guard::tick();
  dlog::tick(g_uiOk && !ui::dark() && lv_display_get_inactive_time(nullptr) < kInUseMs);
  trace::mark("log");
  ui::tick();
  trace::mark("lvgl");
  onButton(hw::buttonPressed());
  trace::mark("button");
  screens::tick();
  trace::mark("screens");
  // the power chip is read on this task only
  if (!batteryAt || millis() - batteryAt >= kBatteryMs) {
    batteryAt = millis();
    cqlink::tcp::setBattery(hw::batteryPercent());
  }
  trace::mark("battery");
  readSerial();
  trace::mark("serial");
#if CHATQ_DEV
  trace::pass();
#endif
  // after a pass that drew, the finger is looked at again at once
  delay(millis() - began > 10 ? 1 : 5);
}
