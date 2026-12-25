#include "guard.h"

#include <Arduino.h>
#include <ArduinoJson.h>
#include <Preferences.h>
#include <esp_attr.h>
#include <esp_core_dump.h>
#include <esp_ota_ops.h>
#include <esp_system.h>
#include <string.h>

#include "../link/cable.h"
#include "../link/mem.h"
#include "../link/snap.h"
#include "log.h"
#include "nvs.h"

namespace guard {

namespace {

constexpr const char* kSpace = "health";
constexpr uint32_t kProbationMs = 60 * 1000;
constexpr int kFaults = 4;
constexpr uint32_t kMagic = 0x43514732;
constexpr size_t kReport = 2048;  // under the 4000 bytes of an NVS text

// kept over a reset, not over a power cut
struct Crumb {
  uint32_t magic;
  uint32_t up;  // seconds
  char fw[16];
  char stage[16];
};
RTC_NOINIT_ATTR Crumb g_crumb;

bool g_probation = false;
bool g_proved = false;
char* g_report = nullptr;  // PSRAM

const char* faultWord(esp_reset_reason_t r) {
  switch (r) {
    case ESP_RST_PANIC: return "panic";
    case ESP_RST_INT_WDT: return "interrupt watchdog";
    case ESP_RST_TASK_WDT: return "task watchdog";
    case ESP_RST_WDT: return "watchdog";
    case ESP_RST_BROWNOUT: return "brownout";
    case ESP_RST_PWR_GLITCH: return "power glitch";
    case ESP_RST_CPU_LOCKUP: return "lock-up";
    default: return nullptr;
  }
}

// The report of the reset just had, from the crumb, the core's dump and the
// end of the log.
void write(Preferences& p, const char* why) {
  JsonDocument doc(cqlink::psramAllocator());
  const bool known = g_crumb.magic == kMagic;
  doc["t"] = "crash";
  doc["why"] = why;
  doc["fw"] = known ? g_crumb.fw : "";
  if (known) {
    doc["up"] = g_crumb.up;
    doc["stage"] = g_crumb.stage;
  }
  static esp_core_dump_summary_t s;  // off the stack
  if (esp_core_dump_image_check() == ESP_OK && esp_core_dump_get_summary(&s) == ESP_OK) {
    char text[96];
    s.exc_task[sizeof(s.exc_task) - 1] = 0;
    doc["task"] = s.exc_task;
    snprintf(text, sizeof(text), "%08lx", static_cast<unsigned long>(s.exc_pc));
    doc["pc"] = text;
    doc["elf"] = reinterpret_cast<const char*>(s.app_elf_sha256);
    JsonArray bt = doc["bt"].to<JsonArray>();
    for (uint32_t i = 0; i < s.exc_bt_info.depth && i < 16; i++) {
      snprintf(text, sizeof(text), "%08lx", static_cast<unsigned long>(s.exc_bt_info.bt[i]));
      bt.add(text);
    }
    if (esp_core_dump_get_panic_reason(text, sizeof(text)) == ESP_OK) doc["say"] = text;
  }
  static char last[600];
  dlog::tail(last, sizeof(last));
  doc["log"] = last;
  if (serializeJson(doc, g_report, kReport) >= kReport - 1) g_report[0] = 0;
  if (g_report[0]) p.putString("crash", g_report);
}

// The other slot, if it holds a whole image: esp_ota_set_boot_partition checks it.
void goBack(Preferences& p) {
  const esp_partition_t* other = esp_ota_get_next_update_partition(nullptr);
  p.putUChar("prob", 0);
  p.putUChar("faults", 0);
  if (!other || esp_ota_set_boot_partition(other) != ESP_OK) {
    dlog::line("guard: firmware %s keeps crashing, and there is none to go back to", cqlink::cable::kFwVersion);
    return;
  }
  dlog::line("guard: firmware %s crashed %d times, going back to the one before", cqlink::cable::kFwVersion, kFaults);
  p.end();
  Serial.flush();
  delay(100);
  ESP.restart();
}

}  // namespace

void begin() {
  g_report = static_cast<char*>(cqlink::psAlloc(kReport));
  if (!g_report) return;
  g_report[0] = 0;
  const char* why = faultWord(esp_reset_reason());
  Preferences p;
  if (!p.begin(kSpace, false)) return;
  if (why) write(p, why);  // before the first line of this run: the log's end is the last run's
  else if (p.isKey("crash")) p.getString("crash", g_report, kReport);
  // told or of no use: a later reset must not be given this dump
  size_t at, size;
  if (esp_core_dump_image_get(&at, &size) == ESP_OK) esp_core_dump_image_erase();
  dlog::line("start: firmware %s, %s", cqlink::cable::kFwVersion, why ? why : "no fault before it");

  g_crumb = Crumb{};
  strlcpy(g_crumb.fw, cqlink::cable::kFwVersion, sizeof(g_crumb.fw));
  g_crumb.magic = kMagic;

  g_probation = p.isKey("prob") && p.getUChar("prob");
  if (g_probation && why) {
    const int faults = (p.isKey("faults") ? p.getUChar("faults") : 0) + 1;
    p.putUChar("faults", faults);
    dlog::line("guard: on probation, fault %d of %d", faults, kFaults);
    if (faults >= kFaults) {
      goBack(p);
      g_probation = false;
    }
  }
  p.end();
}

void tick() {
  g_crumb.up = millis() / 1000;
  if (g_proved || millis() < kProbationMs) return;
  g_proved = true;
  if (g_probation) {
    disarm();
    g_probation = false;
    dlog::line("guard: firmware %s has run a minute, probation over", cqlink::cable::kFwVersion);
  }
  // only now: one that was gone back from must not bar the one before it
  if (allowed(cqlink::cable::kFwVersion)) store::saveMinFw(cqlink::cable::kFwVersion);
}

void stage(const char* what) { strlcpy(g_crumb.stage, what, sizeof(g_crumb.stage)); }

bool arm() {
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  const bool ok = p.putUChar("faults", 0) == 1 && p.putUChar("prob", 1) == 1;
  p.end();
  return ok;
}

void disarm() {
  Preferences p;
  if (!p.begin(kSpace, false)) return;
  p.putUChar("prob", 0);
  p.putUChar("faults", 0);
  p.end();
}

bool allowed(const char* fw) {
  char least[16];
  store::minFw(least, sizeof(least));
  unsigned a[3] = {}, b[3] = {};
  char more;
  if (sscanf(fw, "%u.%u.%u%c", &a[0], &a[1], &a[2], &more) != 3) return false;
  if (sscanf(least, "%u.%u.%u", &b[0], &b[1], &b[2]) != 3) return true;  // none yet
  for (int i = 0; i < 3; i++) {
    if (a[i] != b[i]) return a[i] > b[i];
  }
  return true;
}

const char* report() { return g_report ? g_report : ""; }

void reported() {
  if (!g_report || !g_report[0]) return;
  g_report[0] = 0;
  Preferences p;
  if (!p.begin(kSpace, false)) return;
  if (p.isKey("crash")) p.remove("crash");
  p.end();
}

}  // namespace guard
