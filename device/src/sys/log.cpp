#include "log.h"

#include <Arduino.h>
#include <LittleFS.h>
#include <esp_attr.h>
#include <esp_log.h>
#include <esp_task_wdt.h>
#include <freertos/FreeRTOS.h>
#include <stdarg.h>
#include <string.h>

#include "trace.h"

namespace dlog {

namespace {

constexpr const char* kDir = "/log";
constexpr const char* kNow = "/log/log.txt";
constexpr const char* kOld = "/log/old.txt";
constexpr size_t kFileMost = 128 * 1024;
constexpr uint32_t kRing = 4096;
constexpr uint32_t kDue = kRing / 2;      // written once this much waits
constexpr uint32_t kDueMs = 60 * 1000;    // or after this long
constexpr uint32_t kFull = kRing * 3 / 4;  // written in use too, before the ring runs over
constexpr uint32_t kMagic = 0x43514C31;
constexpr size_t kLine = 200;

// RTC memory: garbage after the power was off, kept over every other reset
struct Ring {
  uint32_t magic;
  uint32_t head;     // bytes ever put in
  uint32_t written;  // of them, those in the file
  char text[kRing];
};
RTC_NOINIT_ATTR Ring g_ring;
portMUX_TYPE g_mux = portMUX_INITIALIZER_UNLOCKED;
bool g_mounted = false;
uint32_t g_wroteAt = 0;
vprintf_like_t g_before = nullptr;

void put(const char* s, size_t n) {
  portENTER_CRITICAL_SAFE(&g_mux);
  for (size_t i = 0; i < n; i++) g_ring.text[g_ring.head++ % kRing] = s[i];
  // what was never written and is now written over is lost
  if (g_ring.head - g_ring.written > kRing) g_ring.written = g_ring.head - kRing;
  portEXIT_CRITICAL_SAFE(&g_mux);
}

uint32_t waiting() {
  portENTER_CRITICAL(&g_mux);
  const uint32_t n = g_ring.head - g_ring.written;
  portEXIT_CRITICAL(&g_mux);
  return n;
}

// `text` as one line of the log, stamped
void keep(const char* text) {
  char out[kLine + 24];
  const uint32_t ms = millis();
  size_t n = snprintf(out, sizeof(out), "[%lu.%lu] ", static_cast<unsigned long>(ms / 1000),
                      static_cast<unsigned long>(ms / 100 % 10));
  for (; *text && n < sizeof(out) - 1; text++) {
    if (*text == '\r' || *text == '\n') continue;
    out[n++] = static_cast<uint8_t>(*text) < 0x20 ? ' ' : *text;
  }
  out[n++] = '\n';
  put(out, n);
}

// the core's log lines (errors only, as its libraries are built)
int hook(const char* fmt, va_list args) {
  char text[kLine];
  va_list again;
  va_copy(again, args);
  vsnprintf(text, sizeof(text), fmt, again);
  va_end(again);
  if (!strstr(text, "CQ1 ")) keep(text);
  return g_before ? g_before(fmt, args) : 0;
}

void printFile(const char* path) {
  File f = LittleFS.open(path, "r");
  if (!f) return;
  uint8_t buf[256];
  while (const size_t n = f.read(buf, sizeof(buf))) {
    Serial.write(buf, n);
    esp_task_wdt_reset();
  }
  f.close();
}

}  // namespace

void begin() {
  if (g_ring.magic != kMagic || g_ring.head - g_ring.written > kRing) {
    g_ring.head = g_ring.written = 0;
    g_ring.magic = kMagic;
  }
  g_before = esp_log_set_vprintf(hook);
}

void line(const char* fmt, ...) {
  char text[kLine];
  va_list args;
  va_start(args, fmt);
  vsnprintf(text, sizeof(text), fmt, args);
  va_end(args);
  Serial.println(text);
  keep(text);
}

void mounted(bool ok) {
  g_mounted = ok;
  if (ok) LittleFS.mkdir(kDir);
}

void flush() {
  if (!g_mounted || !waiting()) return;
  g_wroteAt = millis();
  const trace::Took took("log file");
  File f = LittleFS.open(kNow, "a");
  if (!f) return;
  char buf[256];
  for (;;) {
    portENTER_CRITICAL(&g_mux);
    const uint32_t from = g_ring.written;
    const uint32_t n = min<uint32_t>(g_ring.head - from, sizeof(buf));
    for (uint32_t i = 0; i < n; i++) buf[i] = g_ring.text[(from + i) % kRing];
    portEXIT_CRITICAL(&g_mux);
    if (!n || f.write(reinterpret_cast<uint8_t*>(buf), n) != n) break;
    portENTER_CRITICAL(&g_mux);
    // unless lines put in meanwhile have pushed it further
    if (static_cast<int32_t>(from + n - g_ring.written) > 0) g_ring.written = from + n;
    portEXIT_CRITICAL(&g_mux);
  }
  const size_t size = f.size();
  f.close();
  if (size < kFileMost) return;
  if (LittleFS.exists(kOld)) LittleFS.remove(kOld);
  LittleFS.rename(kNow, kOld);
}

void tick(bool use) {
  const uint32_t n = waiting();
  if (use && n < kFull) return;
  if (n >= kDue || (n && millis() - g_wroteAt >= kDueMs)) flush();
}

void tail(char* out, size_t cap) {
  portENTER_CRITICAL(&g_mux);
  const uint32_t n = min<uint32_t>(min<uint32_t>(g_ring.head, kRing), cap - 1);
  for (uint32_t i = 0; i < n; i++) {
    const char c = g_ring.text[(g_ring.head - n + i) % kRing];
    out[i] = c == '\n' || (c >= 0x20 && c < 0x7F) ? c : '?';
  }
  portEXIT_CRITICAL(&g_mux);
  out[n] = 0;
}

void print() {
  flush();
  if (g_mounted) {
    if (LittleFS.exists(kOld)) printFile(kOld);
    if (LittleFS.exists(kNow)) printFile(kNow);
  }
  Serial.println("==== end of log ====");
}

}  // namespace dlog
