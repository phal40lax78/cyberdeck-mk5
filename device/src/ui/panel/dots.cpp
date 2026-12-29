// Panel view's picture behind the glass's layers, in the player's place
// (skin/player.h): a slow flight over a land of teal dots between dotted towers,
// a loop of 68 frames at 12 a second, drawn by a task of its own into two RGB565
// buffers in PSRAM. The numbers are the mock's 640x512 scene, halved.
#include "../../skin/player.h"

#pragma GCC optimize("O3")  // these run for every point and pixel

#include <Arduino.h>
#include <esp_timer.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <math.h>
#include <string.h>

#include <atomic>

#include "../../link/mem.h"
#include "../../m0/ui.h"
#include "../../skin/pack.h"
#include "../kit.h"
#include "panel.h"

namespace skin {
namespace player {

namespace {

// as the player's task: beside the loop's core, and the radio preempts it
constexpr uint32_t kStack = 8192;
constexpr UBaseType_t kPriority = 1;
constexpr BaseType_t kCore = 0;
constexpr size_t kFrameBytes = kW * kH * 2;
constexpr int kFrames = 68, kFps = 12;

using hud::panel::hue;
using hud::panel::hueSeq;

// ---- the scene

constexpr float kPeriod = 3, kFar = 27;  // the land repeats every kPeriod, which one loop flies
constexpr float kF = 215, kHorizon = 107.5f;
constexpr int kReps = 11;  // of the land, to kFar

enum Colour : uint8_t { Teal, Pale, Red, kColours };
struct Point {
  float x, y, z, power;
  uint8_t colour;
};
constexpr int kPoints = 3200;  // about 2800 are made

// the near points, the middle ones and the far: each softer or weaker
constexpr int kBands = 3, kPhases = 8, kTaps = 6;
struct Band {
  float far, sigma, gain;
  int r;  // the blur reaches this far
};
constexpr Band kBand[kBands] = {{4, 0.85f, 13, 2}, {9, 0.575f, 6.5f, 1}, {kFar, 0.4f, 3.2f, 1}};

constexpr int kLut = 1536;  // of light in 1/256: past 6 nothing gets brighter

Point* g_pts = nullptr;  // PSRAM, as all the large ones
int g_count = 0;
uint16_t* g_light[kColours];  // a plane for each colour, light in 1/4096; all 0 between frames
uint16_t* g_lut = nullptr;    // for red, green and blue: a channel of the panel's in 1/256
uint16_t g_ground[kH][3];     // the glow along the horizon, by row
uint32_t g_weigh[kColours][3];  // how much of each colour's light goes to red, green and blue, in 1/256

// The theme's colours for the picture, taken by the loop task for the drawing one
struct Paint {
  uint32_t seq, accent, red, under;
  bool light;  // the dots take from a light ground, in place of giving to a dark one
};
// A point spread over its pixels and blurred, in one: the weights along one axis
// for each eighth of a pixel it may stand at, 256 in all.
uint16_t g_kern[kBands][kPhases][kTaps];

// ---- the points

uint32_t g_seed = 11;

float uniform(float a, float b) {  // xorshift, the same every start
  g_seed ^= g_seed << 13;
  g_seed ^= g_seed >> 17;
  g_seed ^= g_seed << 5;
  return a + (b - a) * ((g_seed >> 8) / 16777216.0f);
}

void put(float x, float y, float z, float power, Colour c) {
  if (g_count < kPoints) g_pts[g_count++] = {x, y, z, power, c};
}

void land() {
  for (int j = 0; j < 12; j++) {
    const float z = j * 0.25f, a = 2 * static_cast<float>(M_PI) * z / kPeriod;
    for (int i = 0; i < 116; i++) {
      const float x = -15 + i * 0.26f;
      const float side = constrain(fabsf(x) / 5, 0.0f, 1.6f);
      const float h = -1.25f + side * (0.30f * sinf(a + x * 0.9f) + 0.22f * sinf(2 * a - x * 1.4f + 1) +
                                       0.16f * sinf(3 * a + x * 0.5f));
      put(x, h, z, 0.55f + 0.9f * constrain(h + 1.35f, 0.0f, 1.0f), Teal);
    }
  }
}

// dotted sides, brighter at the edges and the top
void towers() {
  // where the mock's seed put them
  static const struct {
    float x, w, d, top;
  } kTower[5] = {{-2.62f, 0.5747f, 0.6207f, 0.366f},
                 {3.7189f, 0.6396f, 0.5084f, 0.6005f},
                 {-6.954f, 0.7417f, 0.7854f, 1.6662f},
                 {2.7439f, 0.3583f, 0.77f, 1.1305f},
                 {-2.6444f, 0.621f, 0.4876f, 1.1256f}};
  for (int k = 0; k < 5; k++) {
    const auto& t = kTower[k];
    const float s = k % 2 ? 1 : -1, cz = kPeriod * k / 5;
    uint8_t keep[32];  // a bit for each of a row's 8 dots
    int rows = 0;
    for (; rows < 32 && -1.5f + rows * 0.13f < t.top; rows++) {
      const bool cap = -1.5f + rows * 0.13f > t.top - 0.14f;
      keep[rows] = 0;
      for (int i = 0; i < 8; i++) {
        if (uniform(0, 1) < 0.72f || i == 0 || i == 7 || cap) keep[rows] |= 1 << i;
      }
    }
    for (int face = 0; face < 2; face++) {  // toward the front, and the inner side
      for (int r = 0; r < rows; r++) {
        const float y = -1.5f + r * 0.13f;
        for (int i = 0; i < 8; i++) {
          if (!(keep[r] >> i & 1)) continue;
          const float u = -1 + i * 2.0f / 7;
          const bool edge = i == 0 || i == 7 || y > t.top - 0.14f;
          const float power = (edge ? 0.8f : 0.42f) * (0.55f + 0.45f * (y + 1.5f) / (t.top + 1.5f));
          if (face) put(t.x - s * t.w, y, cz + u * t.d, power, edge ? Pale : Teal);
          else put(t.x + u * t.w, y, cz - t.d, power, edge ? Pale : Teal);
        }
      }
    }
    if (k == 2) {
      for (int i = 0; i < 5; i++) put(t.x - 0.1f + i * 0.05f, t.top + 0.18f, cz - t.d, 1.3f, Red);
    }
  }
}

// ---- once, by the task

void tables() {
  for (int b = 0; b < kBands; b++) {
    const int r = kBand[b].r;
    float g[2 * 2 + 1], sum = 0;
    for (int j = -r; j <= r; j++) {
      const float q = j / kBand[b].sigma;
      sum += g[j + r] = expf(-q * q / 2);
    }
    for (int p = 0; p < kPhases; p++) {
      const float f = static_cast<float>(p) / kPhases;
      for (int n = 0; n < 2 * r + 2; n++) {  // split between two pixels, each blurred
        const float w = (n <= 2 * r ? (1 - f) * g[n] : 0) + (n ? f * g[n - 1] : 0);
        g_kern[b][p][n] = static_cast<uint16_t>(w / sum * 256 + 0.5f);
      }
    }
  }
}

// what depends on the theme
void paint(const Paint& p) {
  // the agreed picture's: teal, pale and red light, and the horizon's glow at rest and at its most
  static constexpr float kAgreed[kColours][3] = {{.10f, .78f, .80f}, {.62f, 1, .98f}, {1, .22f, .20f}};
  static constexpr float kRest[3] = {.004f, .014f, .020f}, kGlow[3] = {.006f, .075f, .085f};
  constexpr uint32_t kAgreedAccent = 0x5EF6FF;
  float w[kColours][3], rest[3], glow[3];
  const auto part = [](uint32_t rgb, int c) { return (rgb >> (16 - 8 * c) & 255) / 255.0f; };
  float most = 0.01f, mostRed = 0.01f;
  for (int c = 0; c < 3; c++) most = max(most, part(p.accent, c)), mostRed = max(mostRed, part(p.red, c));
  for (int c = 0; c < 3; c++) {
    const float a = part(p.accent, c), r = part(p.red, c);
    if (p.light) {  // what is taken of the ground's: all but the colour's own
      w[Teal][c] = 1.05f - a;
      w[Pale][c] = 0.9f - 0.3f * a;
      w[Red][c] = 1.05f - r;
    } else if (p.accent == kAgreedAccent) {
      for (int k = 0; k < kColours; k++) w[k][c] = kAgreed[k][c];
    } else {
      w[Teal][c] = 0.8f * powf(a / most, 2.3f);
      w[Pale][c] = 0.4f + 0.6f * a / most;
      w[Red][c] = powf(r / mostRed, 1.35f);
    }
    const bool agreed = !p.light && p.accent == kAgreedAccent;
    rest[c] = agreed ? kRest[c] : 0.02f * w[Teal][c];
    glow[c] = agreed ? kGlow[c] : 0.106f * w[Teal][c];
    for (int k = 0; k < kColours; k++) g_weigh[k][c] = static_cast<uint32_t>(w[k][c] * 256 + 0.5f);
  }
  static constexpr float kMost[3] = {31, 63, 31};
  for (int i = 0; i < kLut; i++) {
    const float lit = 0.42f * (1 - expf(-i / 256.0f));  // .42 strong over the ground
    for (int c = 0; c < 3; c++) {
      const float under = part(p.under, c), to = p.light ? under * (1 - lit) : under * 0.58f + lit;
      g_lut[c * kLut + i] = static_cast<uint16_t>(to * kMost[c] * 256 + 0.5f);
    }
  }
  for (int y = 0; y < kH; y++) {
    const float q = (y - 107.25f) / 30, k = expf(-q * q);
    for (int c = 0; c < 3; c++) g_ground[y][c] = static_cast<uint16_t>((rest[c] + k * glow[c]) * 4096 + 0.5f);
  }
}

// ---- a frame

// `amp` of light about x, y
inline void splat(uint16_t* plane, int b, float x, float y, uint32_t amp) {
  const int r = kBand[b].r, n = 2 * r + 2;
  const int qx = static_cast<int>((x + 16) * kPhases + 0.5f), qy = static_cast<int>((y + 16) * kPhases + 0.5f);
  const int x0 = qx / kPhases - 16 - r, y0 = qy / kPhases - 16 - r;
  const uint16_t* wx = g_kern[b][qx % kPhases];
  const uint16_t* wy = g_kern[b][qy % kPhases];
  const int i0 = x0 < 0 ? -x0 : 0, i1 = x0 + n > kW ? kW - x0 : n;
  const int j0 = y0 < 0 ? -y0 : 0, j1 = y0 + n > kH ? kH - y0 : n;
  for (int j = j0; j < j1; j++) {
    const uint32_t a = amp * wy[j] >> 8;
    uint16_t* row = plane + (y0 + j) * kW;
    for (int i = i0; i < i1; i++) {
      const uint32_t v = row[x0 + i] + (a * wx[i] >> 8);
      row[x0 + i] = v > 0xFFFF ? 0xFFFF : v;
    }
  }
}

// the points, `t` of a loop on
void project(float t) {
  for (int rep = 0; rep < kReps; rep++) {
    const float on = rep * kPeriod - t * kPeriod;
    float last = -1e9f, per = 0, strong = 0;  // of the last depth: many points share one
    int b = 0;
    for (int i = 0; i < g_count; i++) {
      const Point& p = g_pts[i];
      const float z = p.z + on;
      if (z != last) {
        last = z;
        strong = 0;
        if (z > 0.7f && z <= kFar) {
          per = kF / z;
          b = z <= kBand[0].far ? 0 : z <= kBand[1].far ? 1 : 2;
          // fades far off and close by; a quarter, as four of the mock's pixels are one
          strong = constrain(1.25f - z * (1.25f / kFar), 0.0f, 1.0f) * constrain((z - 0.7f) / 1.2f, 0.0f, 1.0f) *
                   kBand[b].gain * 1024;
        }
      }
      if (strong <= 0) continue;
      const float x = kW / 2 - 0.25f + p.x * per;
      if (x < -4 || x > kW + 3) continue;
      const float y = kHorizon - 0.25f - p.y * per;
      if (y < -4 || y > kH + 3) continue;
      splat(g_light[p.colour], b, x, y, static_cast<uint32_t>(p.power * strong));
    }
  }
}

// the pixel of this light, `d` of 256 of the dither's step
inline uint16_t shade(uint32_t r, uint32_t g, uint32_t b, uint32_t d) {
  constexpr uint32_t kTop = kLut - 1;
  r = min(r >> 4, kTop), g = min(g >> 4, kTop), b = min(b >> 4, kTop);
  return (g_lut[r] + d) >> 8 << 11 | (g_lut[kLut + g] + d) >> 8 << 5 | (g_lut[2 * kLut + b] + d) >> 8;
}

// the planes' light in their colours onto the frame, ordered dither against bands;
// the planes are left empty
void expose(uint16_t* out) {
  static const uint8_t kBayer[4][4] = {{0, 8, 2, 10}, {12, 4, 14, 6}, {3, 11, 1, 9}, {15, 7, 13, 5}};
  uint32_t w[kColours][3];  // a copy the compiler may keep in registers
  memcpy(w, g_weigh, sizeof(w));
  for (int y = 0; y < kH; y++) {
    const uint32_t gr = g_ground[y][0], gg = g_ground[y][1], gb = g_ground[y][2];
    uint32_t d[4];
    uint16_t bare[4];  // where no point is, as most places
    for (int i = 0; i < 4; i++) {
      d[i] = kBayer[y & 3][i] * 16 + 8;
      bare[i] = shade(gr, gg, gb, d[i]);
    }
    uint16_t* teal = g_light[Teal] + y * kW;
    uint16_t* pale = g_light[Pale] + y * kW;
    uint16_t* red = g_light[Red] + y * kW;
    for (int x = 0; x < kW; x++) {
      const uint32_t t = teal[x], p = pale[x], r = red[x];
      if (!(t | p | r)) {
        *out++ = bare[x & 3];
        continue;
      }
      teal[x] = pale[x] = red[x] = 0;
      *out++ = shade(gr + ((t * w[Teal][0] + p * w[Pale][0] + r * w[Red][0]) >> 8),
                     gg + ((t * w[Teal][1] + p * w[Pale][1] + r * w[Red][1]) >> 8),
                     gb + ((t * w[Teal][2] + p * w[Pale][2] + r * w[Red][2]) >> 8), d[x & 3]);
    }
  }
}

// ---- the task and the loop

// One frame is asked for at a time: the loop task fills g_ask and says Asked,
// the task says Done, and each touches it only in its own turn.
enum class Job : uint8_t { Free, Asked, Done };
std::atomic<Job> g_job{Job::Free};
struct {
  uint32_t frame;
  int buf;      // the one not on show
  uint32_t us;  // the drawing's
  Paint paint;
} g_ask;

TaskHandle_t g_task = nullptr;
uint16_t* g_buf[2];  // PSRAM, RGB565
lv_image_dsc_t g_dsc[2];

void task(void*) {
  land();
  towers();
  for (int i = 0; i < 140; i++) {  // dust
    const float x = uniform(-8, 8), y = uniform(-1, 4), z = uniform(0, kPeriod);
    put(x, y, z, uniform(0.2f, 0.8f), Teal);
  }
  tables();
  for (uint16_t* plane : g_light) memset(plane, 0, kFrameBytes);
  for (;;) {
    if (g_job == Job::Asked) {
      static uint32_t painted = 0;  // hueSeq is past 0 from the start
      if (g_ask.paint.seq != painted) paint(g_ask.paint), painted = g_ask.paint.seq;
      const uint32_t t0 = micros();
      project(static_cast<float>(g_ask.frame) / kFrames);
      expose(g_buf[g_ask.buf]);
      g_ask.us = micros() - t0;
      g_job = Job::Done;
    }
    ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
  }
}

lv_obj_t* g_img = nullptr;
int g_front = 0;       // the buffer the image shows: the task writes the other
bool g_drawn = false;  // a frame is there
uint32_t g_asked = UINT32_MAX;
uint32_t g_shown = 0, g_sumUs = 0, g_worstUs = 0;

void report() {
#if CHATQ_DEV
  static uint32_t at = 0;
  if (!g_shown || millis() - at < 60000) return;
  at = millis();
  Serial.printf("dots: %.1f ms mean, %.1f worst; %lu frames shown; stack %lu free\n", g_sumUs / 1000.0f / g_shown,
                g_worstUs / 1000.0f, static_cast<unsigned long>(g_shown),
                static_cast<unsigned long>(uxTaskGetStackHighWaterMark(g_task)));
  g_shown = g_sumUs = g_worstUs = 0;
#endif
}

}  // namespace

lv_obj_t* build(lv_obj_t* parent) {
  g_img = lv_image_create(parent);
  lv_obj_center(g_img);
  lv_obj_set_hidden(g_img, true);

  bool got = true;
  for (int i = 0; i < 2; i++) {
    g_buf[i] = static_cast<uint16_t*>(cqlink::psAlloc(kFrameBytes));
    got = got && g_buf[i];
    g_dsc[i].header.magic = LV_IMAGE_HEADER_MAGIC;
    g_dsc[i].header.cf = LV_COLOR_FORMAT_RGB565;
    g_dsc[i].header.w = kW;
    g_dsc[i].header.h = kH;
    g_dsc[i].header.stride = kW * 2;
    g_dsc[i].data_size = kFrameBytes;
    g_dsc[i].data = reinterpret_cast<const uint8_t*>(g_buf[i]);
  }
  for (uint16_t*& plane : g_light) {
    plane = static_cast<uint16_t*>(cqlink::psAlloc(kFrameBytes));
    got = got && plane;
  }
  g_pts = static_cast<Point*>(cqlink::psAlloc(kPoints * sizeof(Point)));
  g_lut = static_cast<uint16_t*>(cqlink::psAlloc(3 * kLut * sizeof(uint16_t)));
  if (!got || !g_pts || !g_lut ||
      xTaskCreatePinnedToCore(task, "dots", kStack, nullptr, kPriority, &g_task, kCore) != pdPASS) {
    g_task = nullptr;
    Serial.println("dots: did not start");
  }
  return g_img;
}

void wear(const char*) {}  // Panel view has no skins

bool tick(const char*) {
  if (!g_task) return false;
  // LVGL reads the image's buffer only while it draws, on this task, so the other one is the task's
  if (g_job == Job::Done) {
    g_front = g_ask.buf;
    lv_image_set_src(g_img, &g_dsc[g_front]);  // invalidates
    g_drawn = true;
    g_shown++;
    g_sumUs += g_ask.us;
    g_worstUs = max(g_worstUs, g_ask.us);
    g_job = Job::Free;
  }
  report();
  kit::show(g_img, g_drawn);
  if (ui::dark() || g_job != Job::Free) return g_drawn;
  const uint32_t frame = static_cast<uint32_t>(esp_timer_get_time() * kFps / 1000000 % kFrames);
  if (frame != g_asked || g_ask.paint.seq != hueSeq) {
    g_asked = frame;
    g_ask.frame = frame;
    g_ask.buf = g_front ^ 1;
    g_ask.paint = {hueSeq, hue.accent, hue.red, hue.under, hue.light};
    g_job = Job::Asked;
    xTaskNotifyGive(g_task);
  }
  return g_drawn;
}

}  // namespace player
}  // namespace skin
