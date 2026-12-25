#include "player.h"

#include <Arduino.h>
#include <FS.h>
#include <JPEGDEC.h>
#include <esp_timer.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <string.h>

#include <atomic>
#include <new>

#include "../link/mem.h"
#include "../m0/ui.h"
#include "../sys/nvs.h"
#include "../ui/kit.h"
#include "pack.h"
#include "store.h"

namespace skin {
namespace player {

namespace {

// as the link task's, for the same file and JSON work; JPEGDEC's state is in PSRAM
constexpr uint32_t kStack = 8192;
// The loop task's priority, on the other core (the loop runs on core 1): a decode
// of about 35 ms then runs beside LVGL's drawing and the touch reads, and the
// radio's tasks on core 0 preempt it. It blocks between frames, so idle task 0,
// which the watchdog watches, gets to run.
constexpr UBaseType_t kPriority = 1;
constexpr BaseType_t kCore = 0;
constexpr size_t kFrameBytes = kW * kH * 2;
constexpr int64_t kGapUs = 500000;  // no tick for this long: the screen was elsewhere, nothing was skipped

// what the loop task needs of the worn pack
struct Worn {
  uint32_t serial;          // another at every load
  char id[store::kIdSize];  // "" when nothing is worn
  Mood face[kMoods];        // what is worn for each mood
  Clip clips[kMoods];
  Clip swap;  // frames 0: none
};

portMUX_TYPE g_mux = portMUX_INITIALIZER_UNLOCKED;
Worn g_worn = {};                  // under g_mux; the skin task writes it
char g_want[store::kIdSize] = {};  // under g_mux; the loop task writes it, and reads it without

// One frame is asked for at a time: the loop task fills g_ask and says Asked,
// the skin task says Done, and each touches it only in its own turn.
enum class Job : uint8_t { Free, Asked, Done };
std::atomic<Job> g_job{Job::Free};
struct {
  uint32_t serial, frame;
  int buf;  // the one not on show
  bool ok;
  uint32_t us;  // the decode's
} g_ask;

TaskHandle_t g_task = nullptr;
uint16_t* g_buf[2];  // PSRAM, RGB565
lv_image_dsc_t g_dsc[2];

// ---- the skin task's

Pack g_pack;
File g_file;         // the worn pack's
uint32_t g_gen = 0;  // store::generation() when the file was opened
JPEGDEC* g_jpeg = nullptr;
uint8_t* g_jpegBuf = nullptr;

bool readFile(void* ctx, uint32_t at, uint8_t* out, size_t n) {
  File& f = *static_cast<File*>(ctx);
  return f.seek(at) && f.read(out, n) == n;
}

// g_pack as the loop task is to see it
void publish(const char* id) {
  static uint32_t serial = 0;
  Worn w = {};
  w.serial = ++serial;
  strlcpy(w.id, id, sizeof(w.id));
  for (int i = 0; i < kMoods; i++) {
    w.face[i] = g_pack.face(static_cast<Mood>(i));
    w.clips[i] = g_pack.clip(static_cast<Mood>(i));
  }
  w.swap = g_pack.swap();
  store::onShow(id);
  portENTER_CRITICAL(&g_mux);
  g_worn = w;
  portEXIT_CRITICAL(&g_mux);
}

// nothing is worn any more; under the Lock
void takeOff() {
  g_pack.clear();
  g_file.close();
  publish("");
}

// Under the Lock. False: there is no such pack, and what is worn stays.
bool load(const char* id) {
  File f = store::open(id);
  if (!f) return false;
  g_file.close();
  g_file = f;
  const uint32_t t0 = millis();
  if (g_pack.load({&g_file, readFile, static_cast<uint32_t>(g_file.size())})) {
    publish(id);
    Serial.printf("skin: %s loaded, %lu frames, %lu ms\n", id, static_cast<unsigned long>(g_pack.count()),
                  static_cast<unsigned long>(millis() - t0));
  } else {
    Serial.printf("skin: %s does not load\n", id);
    takeOff();
  }
  return true;
}

// The wanted pack, or the worn one again after the files moved.
void sync() {
  static char tried[store::kIdSize] = {};
  char want[store::kIdSize];
  portENTER_CRITICAL(&g_mux);
  strlcpy(want, g_want, sizeof(want));
  portEXIT_CRITICAL(&g_mux);
  const bool moved = store::generation() != g_gen;
  if (!moved && !strcmp(want, tried)) return;
  store::Lock lock;
  g_gen = store::generation();
  strlcpy(tried, want, sizeof(tried));
  if (want[0] && (moved || strcmp(want, g_worn.id)) && load(want)) return;
  if (moved && g_worn.id[0] && !load(g_worn.id)) takeOff();
}

// JPEGDEC hands over one MCU-row group at a time, as to jpegDraw in ../m0/ui.cpp.
int draw(JPEGDRAW* p) {
  uint16_t* into = static_cast<uint16_t*>(p->pUser);
  const int n = min(p->iWidthUsed, kW - p->x);
  for (int r = 0; n > 0 && r < p->iHeight && p->y + r < kH; r++) {
    memcpy(into + (p->y + r) * kW + p->x, p->pPixels + r * p->iWidth, n * 2);
  }
  return 1;
}

bool decode(uint32_t i, uint16_t* into, uint32_t& us) {
  const Frame f = g_pack.frame(i);
  {
    store::Lock lock;
    // moved: the store may have closed the file held here
    if (store::generation() != g_gen || !readFile(&g_file, f.at, g_jpegBuf, f.size)) return false;
  }
  const uint32_t t0 = micros();
  if (!g_jpeg->openRAM(g_jpegBuf, f.size, draw)) return false;
  bool ok = g_jpeg->getWidth() == kW && g_jpeg->getHeight() == kH;
  if (ok) {
    g_jpeg->setUserPointer(into);
    g_jpeg->setPixelType(RGB565_LITTLE_ENDIAN);
    ok = g_jpeg->decode(0, 0, 0) == 1;
  }
  g_jpeg->close();
  us = micros() - t0;
  return ok;
}

void serve() {
  static uint32_t told = 0;  // the load whose broken frame was reported
  if (g_job != Job::Asked) return;
  const bool worn = g_ask.serial == g_worn.serial;  // else it is another pack's number
  g_ask.ok = worn && decode(g_ask.frame, g_buf[g_ask.buf], g_ask.us);
  if (worn && !g_ask.ok && told != g_ask.serial && store::generation() == g_gen) {
    told = g_ask.serial;
    Serial.printf("skin: %s frame %lu is broken\n", g_worn.id, static_cast<unsigned long>(g_ask.frame));
  }
  g_job = Job::Done;
}

void task(void*) {
  for (;;) {
    sync();
    serve();
    ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
  }
}

// ---- the loop task's

lv_obj_t* g_img = nullptr;
int g_front = 0;       // the buffer the image shows: the task writes the other
bool g_drawn = false;  // a frame is there
uint32_t g_serial = 0;
Mood g_face = Mood::None;
int64_t g_since = 0;             // when the face changed, us
bool g_swapping = false;         // the swap clip plays before the new face starts
uint32_t g_asked = UINT32_MAX;   // the frame last asked for
uint64_t g_step = 0;             // and its step
bool g_counting = false;         // steps passed since then were skipped
int64_t g_tickAt = 0;
uint32_t g_seenGen = 0;
char g_saved[store::kIdSize] = {};  // as NVS has it
uint32_t g_shown = 0, g_skipped = 0, g_sumUs = 0, g_worstUs = 0;

void report() {
#if CHATQ_DEV
  static uint32_t at = 0;
  if (!g_shown || millis() - at < 60000) return;
  at = millis();
  Serial.printf("skin: decode %.1f ms mean, %.1f worst; %lu frames shown, %lu skipped; stack %lu free\n",
                g_sumUs / 1000.0f / g_shown, g_worstUs / 1000.0f, static_cast<unsigned long>(g_shown),
                static_cast<unsigned long>(g_skipped),
                static_cast<unsigned long>(uxTaskGetStackHighWaterMark(g_task)));
  g_shown = g_skipped = g_sumUs = g_worstUs = 0;
#endif
}

// For the dev build's serial: a swap is over too soon to count its frames by eye.
void reportSwap(bool begins) {
#if CHATQ_DEV
  static uint32_t shown = 0;
  if (begins) {
    shown = g_shown;
    Serial.println("skin: swap begins");
  } else {
    Serial.printf("skin: swap ends, %lu frames shown\n", static_cast<unsigned long>(g_shown - shown));
  }
#endif
}

// The frame the task finished, swapped onto the screen. LVGL reads the image's
// buffer only while it draws, on this task, so the other one is the task's.
void take(const Worn& w) {
  if (g_job != Job::Done) return;
  if (g_ask.ok && g_ask.serial == w.serial) {
    g_front = g_ask.buf;
    lv_image_set_src(g_img, &g_dsc[g_front]);  // invalidates
    g_drawn = true;
    g_shown++;
    g_sumUs += g_ask.us;
    g_worstUs = max(g_worstUs, g_ask.us);
  }
  g_job = Job::Free;
}

}  // namespace

lv_obj_t* build(lv_obj_t* parent) {
  g_img = lv_image_create(parent);
  lv_obj_center(g_img);
  lv_obj_set_hidden(g_img, true);

  for (int i = 0; i < 2; i++) {
    g_buf[i] = static_cast<uint16_t*>(cqlink::psAlloc(kFrameBytes));
    g_dsc[i].header.magic = LV_IMAGE_HEADER_MAGIC;
    g_dsc[i].header.cf = LV_COLOR_FORMAT_RGB565;
    g_dsc[i].header.w = kW;
    g_dsc[i].header.h = kH;
    g_dsc[i].header.stride = kW * 2;
    g_dsc[i].data_size = kFrameBytes;
    g_dsc[i].data = reinterpret_cast<const uint8_t*>(g_buf[i]);
  }
  g_jpegBuf = static_cast<uint8_t*>(cqlink::psAlloc(kFrameMax));
  if (void* at = cqlink::psAlloc(sizeof(JPEGDEC))) g_jpeg = new (at) JPEGDEC();
  ::store::skin(g_want, sizeof(g_want));  // the pack last worn, until `cfg` says
  strlcpy(g_saved, g_want, sizeof(g_saved));
  if (!g_buf[0] || !g_buf[1] || !g_jpegBuf || !g_jpeg ||
      xTaskCreatePinnedToCore(task, "skin", kStack, nullptr, kPriority, &g_task, kCore) != pdPASS) {
    g_task = nullptr;
    Serial.println("skin: the player did not start");
  }
  return g_img;
}

void wear(const char* id) {
  if (!g_task) return;
  bool poke = false;
  if (id[0] && strcmp(id, g_want)) {
    portENTER_CRITICAL(&g_mux);
    strlcpy(g_want, id, sizeof(g_want));
    portEXIT_CRITICAL(&g_mux);
    poke = true;
  }
  if (store::generation() != g_seenGen) {
    g_seenGen = store::generation();
    poke = true;
  }
  if (poke) xTaskNotifyGive(g_task);

  char worn[store::kIdSize];
  portENTER_CRITICAL(&g_mux);
  strlcpy(worn, g_worn.id, sizeof(worn));
  portEXIT_CRITICAL(&g_mux);
  if (worn[0] && strcmp(worn, g_saved)) {
    strlcpy(g_saved, worn, sizeof(g_saved));
    ::store::saveSkin(worn);
  }
}

bool tick(const char* mood) {
  if (!g_task) return false;
  Worn w;
  portENTER_CRITICAL(&g_mux);
  w = g_worn;
  portEXIT_CRITICAL(&g_mux);
  take(w);
  report();
  if (w.serial != g_serial) {  // a new load is a new face
    g_serial = w.serial;
    g_face = Mood::None;
  }
  Mood want = moodOf(mood);
  if (want == Mood::None) want = Mood::Idle;  // "" and an unknown one, as the plain face has it
  const Mood face = w.id[0] ? w.face[static_cast<int>(want)] : Mood::None;
  if (face == Mood::None) g_drawn = false;
  kit::show(g_img, g_drawn);
  if (face == Mood::None) return false;

  const int64_t now = esp_timer_get_time();
  if (ui::dark() || now - g_tickAt > kGapUs) g_counting = false;
  g_tickAt = now;
  if (ui::dark()) return g_drawn;
  if (face != g_face) {
    g_swapping = w.swap.frames && g_face != Mood::None;  // a pack just put on has nothing to swap from
    if (g_swapping) reportSwap(true);
    g_face = face;
    g_since = now;
    g_asked = UINT32_MAX;
    g_counting = false;
  }
  if (g_job != Job::Free) return g_drawn;

  if (g_swapping) {
    const int64_t lasts = static_cast<int64_t>(w.swap.frames) * 1000000 / w.swap.fps;
    if (now - g_since >= lasts) {
      g_swapping = false;
      reportSwap(false);
      g_since += lasts;  // the face starts at its own frame 0
      g_counting = false;
    }
  }
  const Clip& c = g_swapping ? w.swap : w.clips[static_cast<int>(face)];
  const uint64_t step = static_cast<uint64_t>(now - g_since) * c.fps / 1000000;
  const uint32_t frame = c.first + frameAt(c.pingpong, c.frames, step);
  if (frame != g_asked) {  // one frame alone is decoded once
    if (g_counting && step > g_step + 1) g_skipped += step - g_step - 1;
    g_counting = true;
    g_asked = frame;
    g_step = step;
    g_ask.serial = w.serial;
    g_ask.frame = frame;
    g_ask.buf = g_front ^ 1;
    g_job = Job::Asked;
    xTaskNotifyGive(g_task);
  }
  return g_drawn;
}

}  // namespace player
}  // namespace skin
