#include "trace.h"

#if CHATQ_DEV

#include <esp_freertos_hooks.h>
#include <esp_task_wdt.h>
#include <stdarg.h>

#include "../link/mem.h"

namespace trace {

namespace {

constexpr uint32_t kLines = 600;
constexpr size_t kLine = 160;
constexpr uint32_t kSlowUs = 45000;
constexpr uint32_t kTellUs = 3000;  // a stage shorter than this is not named
constexpr int kStages = 24;

char (*g_lines)[kLine] = nullptr;
uint32_t g_head = 0;
portMUX_TYPE g_mux = portMUX_INITIALIZER_UNLOCKED;

struct Stage {
  const char* name;
  uint32_t us;
};
Stage g_stage[kStages];
int g_stages = 0;
uint32_t g_at = 0, g_began = 0;
uint32_t g_passes = 0, g_slow = 0;

// Which tasks had each core at the ticks of the pass; the loop's own are not counted.
struct Had {
  TaskHandle_t task;
  uint32_t ticks;
};
Had g_had[2][8];
uint32_t g_ticks[2] = {};
TaskHandle_t g_loop = nullptr;
void IRAM_ATTR onTick() {
  const int core = xPortGetCoreID();
  const TaskHandle_t t = xTaskGetCurrentTaskHandleForCore(core);
  g_ticks[core]++;
  if (t == g_loop) return;
  for (Had& h : g_had[core]) {
    if (h.task && h.task != t) continue;
    h.task = t, h.ticks++;
    return;
  }
}

}  // namespace

void begin() {
  g_lines = static_cast<char(*)[kLine]>(cqlink::psAlloc(kLines * kLine));
  g_loop = xTaskGetCurrentTaskHandle();
  for (int core = 0; core < 2; core++) esp_register_freertos_tick_hook_for_cpu(onTick, core);
  g_at = g_began = micros();
}

void note(const char* fmt, ...) {
  if (!g_lines) return;
  char text[kLine];
  const int n = snprintf(text, sizeof(text), "%lu ", static_cast<unsigned long>(millis()));
  va_list args;
  va_start(args, fmt);
  vsnprintf(text + n, sizeof(text) - n, fmt, args);
  va_end(args);
  portENTER_CRITICAL(&g_mux);
  const uint32_t i = g_head++ % kLines;
  portEXIT_CRITICAL(&g_mux);
  strlcpy(g_lines[i], text, kLine);
}

void mark(const char* stage) {
  const uint32_t now = micros(), us = now - g_at;
  g_at = now;
  for (int i = 0; i < g_stages; i++) {
    if (g_stage[i].name != stage) continue;
    g_stage[i].us += us;
    return;
  }
  if (g_stages < kStages) g_stage[g_stages++] = {stage, us};
}

void pass() {
  const uint32_t all = micros() - g_began;
  g_passes++;
  if (all >= kSlowUs) {
    g_slow++;
    char text[kLine - 16];
    size_t n = snprintf(text, sizeof(text), "slow %lu:", static_cast<unsigned long>(all / 1000));
    for (int i = 0; i < g_stages && n < sizeof(text); i++) {
      if (g_stage[i].us < kTellUs) continue;
      n += snprintf(text + n, sizeof(text) - n, " %s %lu", g_stage[i].name,
                    static_cast<unsigned long>(g_stage[i].us / 1000));
    }
    for (int core = 0; core < 2; core++) {
      const uint32_t t = g_ticks[core];
      if (n < sizeof(text)) n += snprintf(text + n, sizeof(text) - n, "; core %d", core);
      if (all / 1000 > t + 5 && n < sizeof(text)) n += snprintf(text + n, sizeof(text) - n, " stopped %lu", static_cast<unsigned long>(all / 1000 - t));
      for (const Had& h : g_had[core]) {
        if (h.ticks > 4 && n < sizeof(text)) n += snprintf(text + n, sizeof(text) - n, " %s %lu", pcTaskGetName(h.task), static_cast<unsigned long>(h.ticks));
      }
    }
    note("%s", text);
  }
  memset(g_had, 0, sizeof(g_had));
  g_ticks[0] = g_ticks[1] = 0;
  g_stages = 0;
  g_at = g_began = micros();
}

void print() {
  if (!g_lines) return;
  const uint32_t head = g_head;
  Serial.printf("slow: %lu passes, %lu slow, %lu lines\n", static_cast<unsigned long>(g_passes),
                static_cast<unsigned long>(g_slow), static_cast<unsigned long>(head));
  for (uint32_t i = head > kLines ? head - kLines : 0; i < head; i++) {
    Serial.println(g_lines[i % kLines]);
    esp_task_wdt_reset();
  }
  Serial.println("slow: end");
  g_passes = g_slow = g_head = 0;
}

}  // namespace trace

#endif
