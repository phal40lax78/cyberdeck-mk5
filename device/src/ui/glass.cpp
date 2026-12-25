#include "glass.h"

#pragma GCC optimize("O3")  // the rest is built for size

#include <Arduino_GFX_Library.h>
#include <esp_task_wdt.h>
#include <freertos/FreeRTOS.h>
#include <freertos/queue.h>
#include <freertos/semphr.h>
#include <freertos/task.h>
#include <math.h>
#include <mbedtls/base64.h>

#include <atomic>

#include "../link/mem.h"
#include "../m0/hw.h"
#include "../m0/ui.h"
#include "../skin/player.h"
#include "../sys/trace.h"
#include "../sys/wifi.h"
#include "board_175c.h"
#include "kit.h"

namespace glass {

namespace {

static_assert(kN == board::LCD_WIDTH && kN == board::LCD_HEIGHT, "the panel is not the one this is drawn for");

// The ball is seen from far off: a point r from the middle of the flat layer is
// that far along the ball's surface, and lands at R sin(r / R * kPhi) / sin(kPhi).
// That is the map makers' azimuthal equidistant picture turned into the
// orthographic one. The middle is kPhi / sin(kPhi) larger, 1.30 at 70 degrees;
// at the rim what lies across it is kPhi / tan(kPhi) as wide, 0.44.
constexpr float kPhi = 70.0f * static_cast<float>(M_PI) / 180;  // from the ball's middle to the rim
constexpr int kStrip = board::DRAW_LINES / 2;  // two of them in each draw buffer
static_assert(kStrip % 2 == 0, "the panel takes rows in pairs");
constexpr uint32_t kMask = 0x07E0F81F;             // RGB565 spread over 32 bits

// the character's frame: 320x256 shown 2.1 times larger, its feet at y 484
constexpr int kSrcW = 320, kSrcH = 256;
constexpr float kScale = 2.1f;
constexpr float kLeft = kC - kSrcW * kScale / 2, kTop = 484 - kSrcH * kScale;

// Where the glass looks in a flat layer, at the corners of 8 pixel cells and
// straight between them; 16 bits of fraction. PSRAM: read once a cell, and the
// 29 KB is Bluetooth's to use.
constexpr int kCell = 8, kGrid = kN / kCell + 2;
int32_t (*g_gu)[kGrid] = nullptr, (*g_gv)[kGrid] = nullptr;
int16_t g_half[kN];  // half the chord at a row
uint16_t g_at[kN];   // where a column looks in the character's row, 5 bits of fraction
uint8_t g_dim[kN];

constexpr uint32_t kUnderMs = 1000;
constexpr uint32_t kDrewUs = 3000;  // drawing for this long: something moves

// Where a flat layer has anything drawn: a bit for each cell of kUsedW by kCell
// pixels. What has nothing is neither cleared nor bent, and that is most of a page:
// PSRAM is what drawing waits for.
constexpr int kUsedW = 16, kUsedH = (kN + kCell - 1) / kCell;
static_assert((kN + kUsedW - 1) / kUsedW <= 32);

constexpr int kDirty = 32;
struct Sheet {
  lv_layer_t layer;     // LVGL's, for what pen.h leaves to it
  lv_draw_buf_t buf;
  Draw draw;
  uint32_t* flat;       // ARGB8888, premultiplied
  uint16_t* bent;       // RGB565, premultiplied
  uint8_t* alpha;       // 0 to 32
  uint32_t used[kUsedH];
  uint32_t tiles[kN];   // a bit for each 16 pixels of a bent row with anything in it
  lv_area_t dirty[kDirty];
  int dirtyN;
  lv_area_t slid;  // slide()'s area, and how far it is to go
  int by;
  bool late;  // some of `dirty` waits until it is seen
  bool moved;  // between draw() and bend(): slide()'s area was moved
};
Sheet g_sheet[2] = {};
Sheet* g_drawing = nullptr;

// The part of the glass that shows Over: in each row the columns from g_a to one
// before g_b, or with g_outside all but those. Its edge is a line that is straight
// in the flat layer, so it is bent as the page is.
constexpr float kTenX = 0.857f, kTenY = 0.515f;  // from 10 o'clock in
From g_from = From::Right;
int g_seen = 0;  // how far the edge has come, in flat pixels
int16_t g_a[kN] = {}, g_b[kN] = {};
bool g_outside = false;

bool g_ok = false;
bool g_on = false;
bool g_all = false;             // the whole picture is to be sent
int g_y0 = kN, g_y1 = 0;        // else these rows
int g_x0 = kN, g_x1 = 0;        // and of them these columns
bool g_still = false;

// The frame that is on its way to the panel, as compose() reads it: the next one is
// drawn into the flat layers meanwhile. The bent layers and the character's picture
// are not kept twice, so finish() comes before either is touched.
struct Shown {
  int16_t a[kN], b[kN];
  uint8_t dim[kN];
  bool outside;
  const uint16_t* frame;
  int x0, x1;
};
Shown g_show = {};
bool g_going = false;  // it is not all out yet
lv_obj_t* g_img = nullptr;      // the player's
lv_obj_t* g_blank = nullptr;
const uint16_t* g_frame = nullptr;

#if CHATQ_DEV
Cost g_cost{};
#endif

inline uint32_t spread(uint16_t c) { return (c | (static_cast<uint32_t>(c) << 16)) & kMask; }

void touchRows(int y0, int y1, int x0 = 0, int x1 = kN) {
  g_y0 = min(g_y0, y0);
  g_y1 = max(g_y1, y1);
  g_x0 = min(g_x0, x0);
  g_x1 = max(g_x1, x1);
}

// the bits of the columns x1 to x2
uint32_t columns(int x1, int x2) {
  const int a = x1 / kUsedW, b = x2 / kUsedW;
  return (UINT32_MAX >> (31 - (b - a))) << a;
}

int sizeOf(const lv_area_t& a) { return (a.x2 - a.x1 + 1) * (a.y2 - a.y1 + 1); }
bool within(const lv_area_t& a, const lv_area_t& o) { return a.x1 >= o.x1 && a.x2 <= o.x2 && a.y1 >= o.y1 && a.y2 <= o.y2; }
lv_area_t joined(const lv_area_t& a, const lv_area_t& b) {
  return {min(a.x1, b.x1), min(a.y1, b.y1), max(a.x2, b.x2), max(a.y2, b.y2)};
}

void toDraw(Sheet& s, lv_area_t a) {
  a = {max<int32_t>(a.x1, 0), max<int32_t>(a.y1, 0), min<int32_t>(a.x2, kN - 1), min<int32_t>(a.y2, kN - 1)};
  if (a.x1 > a.x2 || a.y1 > a.y2) return;
  for (int i = 0; i < s.dirtyN;) {
    const lv_area_t& o = s.dirty[i];
    if (within(a, o)) return;
    const lv_area_t both = joined(a, o);
    if (sizeOf(both) > sizeOf(a) + sizeOf(o) && s.dirtyN < kDirty) {
      i++;
      continue;
    }
    a = both;  // no dearer in one, or there is no room; and it may now join one passed over
    s.dirty[i] = s.dirty[--s.dirtyN];
    i = 0;
  }
  s.dirty[s.dirtyN++] = a;
}

void wipe(Sheet& s, const lv_area_t& a) {
  const uint32_t over = columns(a.x1, a.x2);
  const int in0 = (a.x1 + kUsedW - 1) / kUsedW, in1 = a.x2 == kN - 1 ? (kN - 1) / kUsedW : (a.x2 + 1) / kUsedW - 1;
  const uint32_t whole = in0 <= in1 ? columns(in0 * kUsedW, in1 * kUsedW) : 0;
  for (int j = a.y1 / kCell; j <= a.y2 / kCell; j++) {
    const int y1 = max<int>(a.y1, j * kCell), y2 = min<int>(a.y2, j * kCell + kCell - 1);
    for (uint32_t bits = s.used[j] & over; bits;) {
      const int from = __builtin_ctz(bits), n = __builtin_ctz(~(bits >> from));  // a run of them; column 31 is never used
      bits &= ~(((1u << n) - 1) << from);
      const int x1 = max<int>(a.x1, from * kUsedW), x2 = min<int>(a.x2, (from + n) * kUsedW - 1);
      for (int y = y1; y <= y2; y++) memset(s.flat + y * kN + x1, 0, (x2 - x1 + 1) * 4);
    }
    if (y1 == j * kCell && y2 == min(kN, (j + 1) * kCell) - 1) s.used[j] &= ~whole;
  }
}

// ---- the bend

}  // namespace

// where a point of the flat layer lands on the glass
void toGlass(float x, float y, float& ox, float& oy) {
  const float dx = x - kC, dy = y - kC, r = min(hypotf(dx, dy), kC);
  const float f = r < 0.01f ? kPhi / sinf(kPhi) : kC * sinf(r / kC * kPhi) / sinf(kPhi) / r;
  ox = kC + dx * f;
  oy = kC + dy * f;
}

namespace {

// the rows of Over's edge: g_a and g_b
void layEdge() {
  // from the bottom it is what a page from the top would leave
  const bool low = g_from == From::Bottom, top = low || g_from == From::Top, ten = g_from == From::Ten;
  const float at = low || g_from == From::Right ? kN - g_seen : g_seen, off = at - kC;
  const float half = sqrtf(max(0.0f, kC * kC - off * off));  // of the line, to the rim
  g_outside = g_seen && top && (off < 0) != low;
  int16_t cross[kN];  // where the edge crosses a row; from Top, how far from the middle
  // rows the line does not reach are all on one side of it
  for (int16_t& c : cross) c = off > 0 ? kN : 0;
  constexpr float ux = kTenX, uy = kTenY;
  if (ten) {  // above the line's upper end, and below its lower one
    const float up = kC + off * uy - half * ux, low = kC + off * uy + half * ux;
    for (int r = 0; r < kN; r++) {
      if (r + 0.5f < up) cross[r] = off > -kC * uy ? kN : 0;
      else if (r + 0.5f > low) cross[r] = off > kC * uy ? kN : 0;
    }
  }
  constexpr int kSteps = 48;
  float px = 0, py = 0;
  for (int i = 0; i <= kSteps; i++) {
    float x, y;
    const float s = half * (2.0f * i / kSteps - 1);
    if (top) toGlass(kC + half * i / kSteps, at, x, y);
    else if (ten) toGlass(kC + off * ux - s * uy, kC + off * uy + s * ux, x, y);
    else toGlass(at, kC + s, x, y);
    if (top && !i) {  // for Top, on either side of the line's middle
      for (int r = 0; r < kN; r++) cross[r] = off < 0 ? (r + 0.5f < y ? 0 : kN) : (r + 0.5f < y ? kN : 0);
    }
    if (i) {
      const float y0 = min(py, y), y1 = max(py, y);
      for (int r = max(0, static_cast<int>(ceilf(y0 - 0.5f))); r < kN && r + 0.5f < y1; r++) {
        const float k = (r + 0.5f - py) / (y - py), c = px + (x - px) * k;
        cross[r] = static_cast<int16_t>(lroundf(top ? c - kC : c));
      }
    }
    px = x, py = y;
  }
  for (int y = 0; y < kN; y++) {
    const int c = cross[y];
    if (!g_seen) g_a[y] = g_b[y] = kN;
    else if (top) g_a[y] = max(0, kN / 2 - c), g_b[y] = min(kN, kN / 2 + c);
    else if (g_from == From::Right) g_a[y] = c, g_b[y] = kN;
    else g_a[y] = 0, g_b[y] = c;
  }
}

lv_area_t bentArea(const lv_area_t& a) {
  float x1 = kN, y1 = kN, x2 = 0, y2 = 0;
  auto add = [&](float x, float y) {
    float ox, oy;
    toGlass(x, y, ox, oy);
    x1 = min(x1, ox), y1 = min(y1, oy), x2 = max(x2, ox), y2 = max(y2, oy);
  };
  for (float x = a.x1; x < a.x2 + 4; x += 4) add(min<float>(x, a.x2 + 1), a.y1), add(min<float>(x, a.x2 + 1), a.y2 + 1);
  for (float y = a.y1; y < a.y2 + 4; y += 4) add(a.x1, min<float>(y, a.y2 + 1)), add(a.x2 + 1, min<float>(y, a.y2 + 1));
  lv_area_t o;
  o.x1 = max(0, static_cast<int>(x1) - 2) & ~15;  // whole tiles
  o.y1 = max(0, static_cast<int>(y1) - 2);
  o.x2 = min(kN - 1, (static_cast<int>(x2) + 2) | 15);
  o.y2 = min(kN - 1, static_cast<int>(y2) + 2);
  return o;
}

// the tiles of rows gy * kCell on, 16 pixels each, whose place in the flat layer has anything drawn
uint32_t liveTiles(const Sheet& s, int gy, int x1, int x2) {
  uint32_t live = 0;
  for (int t = x1 >> 4; t <= x2 >> 4; t++) {
    const int gx = t * (16 / kCell);
    int32_t u0 = INT32_MAX, u1 = 0, v0 = INT32_MAX, v1 = 0;
    for (int j = gy; j <= gy + 1; j++) {
      for (int i = gx; i <= min(gx + 16 / kCell, kGrid - 1); i++) {
        u0 = min(u0, g_gu[j][i]), u1 = max(u1, g_gu[j][i]), v0 = min(v0, g_gv[j][i]), v1 = max(v1, g_gv[j][i]);
      }
    }
    const uint32_t over = columns(max<int>((u0 >> 16) - 1, 0), min<int>((u1 >> 16) + 2, kN - 1));
    for (int j = max<int>((v0 >> 16) - 1, 0) / kCell; j <= min<int>((v1 >> 16) + 2, kN - 1) / kCell; j++) {
      if (s.used[j] & over) {
        live |= 1u << t;
        break;
      }
    }
  }
  return live;
}

constexpr uint32_t kTwo = 0x00FF00FF, kHalf = 0x00800080;

// Two pixels side by side become the red and blue, and the alpha and green, of
// the point `f` sixteenths between them, times 16. The difference may be below
// zero in either half: the sum puts back what it borrowed.
inline __attribute__((always_inline)) void two(uint32_t& a, uint32_t& b, uint32_t f) {
  const uint32_t rb = a & kTwo, ag = a >> 8 & kTwo;
  const uint32_t rb1 = b & kTwo, ag1 = b >> 8 & kTwo;
  a = (rb << 4) + (rb1 - rb) * f;
  b = (ag << 4) + (ag1 - ag) * f;
}

// `n` pixels of one cell of the grid; what comes back is 0 if none shows. A
// function of its own, and two hints, because the loop is most of the cost of a
// page: in one piece with bend() the compiler ran out of registers and did the
// blend before it asked if there was anything to blend.
uint32_t IRAM_ATTR __attribute__((noinline)) bendRun(const uint32_t* flat, int32_t u, int32_t v, int32_t du, int32_t dv,
                                                     uint16_t* out, uint8_t* alpha, int n) {
  uint32_t any = 0;
  for (; n; n--, out++, alpha++, u += du, v += dv) {
    uint32_t wide = kN;
    asm("" : "+r"(wide));  // a product, not five shifts and sums
    const uint32_t* p = flat + (v >> 16) * wide + (u >> 16);
    uint32_t rb = p[0], ag = p[1], rb2 = p[kN], ag2 = p[kN + 1];
    // most of a page is empty, or inside a filled shape
    if (!((rb ^ ag) | (rb ^ rb2) | (rb ^ ag2))) {
      if (!rb) {
        *alpha = 0;
        continue;
      }
      ag = rb & 0xFF00FF00;
      rb = rb << 8;
    } else {
      asm("" : "+r"(rb), "+r"(ag), "+r"(rb2), "+r"(ag2));  // nothing below is done ahead of the test
      // two channels at a time; six products, where a weight for each corner takes eight
      const uint32_t fx = u >> 12 & 15, fy = v >> 12 & 15;
      two(rb, ag, fx);
      two(rb2, ag2, fx);
      rb = (rb << 4) + (rb2 - rb) * fy + kHalf;
      ag = (ag << 4) + (ag2 - ag) * fy + kHalf;
    }
    // rb: red at 24, blue at 8. ag: alpha at 24, green at 8
    const uint32_t a5 = ((ag >> 24) + 4) >> 3;
    *out = (rb >> 16 & 0xF800) | (ag >> 5 & 0x07E0) | (rb >> 11 & 31);
    *alpha = a5;
    any |= a5;
  }
  return any;
}

// rows y0 to y1 of `a`, all in one row of the grid
void IRAM_ATTR bend(Sheet& s, const lv_area_t& a, int y0, int y1) {
  const uint32_t* flat = s.flat;
  const int gy = y0 / kCell;
  const uint32_t live = liveTiles(s, gy, a.x1, a.x2), all = columns(a.x1, a.x2);
  for (int y = y0; y <= y1; y++) {
    uint16_t* out = s.bent + y * kN;
    uint8_t* outA = s.alpha + y * kN;
    uint32_t bits = s.tiles[y] & ~all;
    const int ty = y % kCell;
    const int left = max<int>(a.x1, (kN / 2 - g_half[y]) & ~15), right = min<int>(a.x2, kN / 2 + g_half[y]);
    for (int x0 = left; x0 <= right; x0 += 16) {
      if (!(live >> (x0 >> 4) & 1)) continue;
      uint32_t any = 0;
      // no min() in here: the library's are built for size, and not inlined into this
      const int x9 = x0 + 16 < kN ? x0 + 16 : kN;
      for (int c = x0; c < x9; c += kCell) {
        const int gx = c / kCell, c9 = c + kCell < x9 ? c + kCell : x9;
        int32_t u = g_gu[gy][gx] + (g_gu[gy + 1][gx] - g_gu[gy][gx]) / kCell * ty;
        int32_t v = g_gv[gy][gx] + (g_gv[gy + 1][gx] - g_gv[gy][gx]) / kCell * ty;
        const int32_t du = (g_gu[gy][gx + 1] + (g_gu[gy + 1][gx + 1] - g_gu[gy][gx + 1]) / kCell * ty - u) / kCell;
        const int32_t dv = (g_gv[gy][gx + 1] + (g_gv[gy + 1][gx + 1] - g_gv[gy][gx + 1]) / kCell * ty - v) / kCell;
        any |= bendRun(flat, u, v, du, dv, out + c, outA + c, c9 - c);
      }
      if (any) bits |= 1u << (x0 >> 4);
    }
    s.tiles[y] = bits;
  }
}

// ---- the blend

// One of the panel's pixels, high byte first, of a colour spread over 32 bits
inline __attribute__((always_inline)) uint16_t panel(uint32_t v) {
  v = (v | v >> 16) & 0xFFFF;
  return static_cast<uint16_t>(v >> 8 | v << 8);
}
// `w` of 32 on the way from a to b
inline __attribute__((always_inline)) uint32_t between(uint32_t a, uint32_t b, uint32_t w) {
  return (((a << 5) + (b - a) * w) >> 5) & kMask;
}

// The three loops of compose(), each a function of its own for the reason bendRun() is one.

// `n` pixels of the character's row between two of its frame's, `wy` of 32 on the way, `d` of 32 bright
void IRAM_ATTR __attribute__((noinline)) lineOf(uint32_t* row, const uint16_t* a, const uint16_t* b, uint32_t wy,
                                                uint32_t d, int n) {
  if (d == 32) {
    for (; n; n--) *row++ = between(spread(*a++), spread(*b++), wy);
  } else {
    for (; n; n--) *row++ = (between(spread(*a++), spread(*b++), wy) * d >> 5) & kMask;
  }
}

// `n` pixels of the character alone
void IRAM_ATTR __attribute__((noinline)) plainRun(uint16_t* out, const uint32_t* row, const uint16_t* at, int n) {
  for (; n; n--) {
    const uint32_t t = *at++;
    const uint32_t* p = row + (t >> 5);
    *out++ = panel(between(p[0], p[1], t & 31));
  }
}

// `n` pixels of the character under a layer
void IRAM_ATTR __attribute__((noinline)) underRun(uint16_t* out, const uint32_t* row, const uint16_t* at,
                                                  const uint16_t* hud, const uint8_t* alpha, int n) {
  for (; n; n--, out++, at++, hud++) {
    const uint32_t w = *alpha++;
    if (w == 32) {
      *out = __builtin_bswap16(*hud);
      continue;
    }
    const uint32_t t = *at;
    const uint32_t* p = row + (t >> 5);
    uint32_t v = between(p[0], p[1], t & 31);
    if (w) v = ((v * (32 - w) >> 5) & kMask) + spread(*hud);
    *out = panel(v);
  }
}

// Rows y0 to y1 of the glass, x0 to x1, high byte first for the panel.
void IRAM_ATTR compose(int y0, int y1, int x0, int x1, uint16_t* out) {
  static uint32_t rows[2][kSrcW + 1];  // one for each core
  uint32_t* row = rows[xPortGetCoreID()];
  const int s0 = g_at[x0] >> 5, s1 = min((g_at[x1 - 1] >> 5) + 1, kSrcW - 1);
  for (int y = y0; y < y1; y++) {
    const uint32_t d = g_show.frame ? 32 - g_show.dim[y] : 0;
    if (d) {
      const float sy = (y + 0.5f - kTop) / kScale - 0.5f;
      const int iy = static_cast<int>(sy);
      const uint16_t* a = g_show.frame + iy * kSrcW;
      const uint16_t* b = a + (iy < kSrcH - 1 ? kSrcW : 0);
      lineOf(row + s0, a + s0, b + s0, static_cast<uint32_t>((sy - iy) * 32), d, s1 - s0 + 1);
    }
    const int o0 = g_show.a[y], o1 = g_show.b[y];
    for (int x = x0; x < x1;) {
      const bool in = x >= o0 && x < o1, over = in != g_show.outside;
      const Sheet& s = g_sheet[over ? Over : Base];
      const int end = in ? min(o1, x1) : x < o0 ? min(o0, x1) : x1;
      // as far as the tiles are all empty, or none is
      const uint32_t tiles = s.tiles[y];
      const bool any = tiles >> (x >> 4) & 1;
      int x9 = (x | 15) + 1;
      while (x9 < end && (tiles >> (x9 >> 4) & 1) == any) x9 += 16;
      if (x9 > end) x9 = end;
      const int n = x9 - x;
      if (!any) {
        if (d) plainRun(out, row, g_at + x, n);
        else memset(out, 0, n * 2);
      } else if (d) {
        underRun(out, row, g_at + x, s.bent + y * kN + x, s.alpha + y * kN + x, n);
      } else {
        const uint16_t* hud = s.bent + y * kN + x;
        const uint8_t* alpha = s.alpha + y * kN + x;
        for (int i = 0; i < n; i++) out[i] = alpha[i] ? __builtin_bswap16(hud[i]) : 0;
      }
      out += n;
      x = x9;
    }
  }
}

struct Strip {
  int y0, y1, x0, x1;
};
constexpr int kStrips = (kN + kStrip - 1) / kStrip;

// only the part of a strip the round glass shows, and of that what changed;
// both ends even, as the panel wants them
Strip stripOf(int i) {
  Strip s;
  s.y0 = i * kStrip;
  s.y1 = min(kN, s.y0 + kStrip);
  const int h = max(g_half[s.y0], g_half[s.y1 - 1]);
  const int wide = s.y0 <= kN / 2 && s.y1 > kN / 2 ? kN / 2 : h;
  s.x0 = max(max(0, kN / 2 - wide), g_show.x0) & ~1;
  s.x1 = min(min(kN, kN / 2 + wide + 1), g_show.x1 + 1) & ~1;
  if (s.x1 <= s.x0) s.x1 = s.x0 = 0;
  return s;
}

constexpr int kBufs = hw::kSends;
struct Filled {
  int8_t buf, strip;
};
SemaphoreHandle_t g_go = nullptr, g_bendDone = nullptr, g_filled = nullptr;
QueueHandle_t g_ready = nullptr, g_free = nullptr;
std::atomic<int> g_next{0};
int g_last = 0;                         // one past the frame's last strip
int g_strips = 0;                       // of the frame: g_next may have moved before it is sent
Sheet* g_bendSheet = nullptr;  // set: the next go is half a bend, not a frame
lv_area_t g_bendArea;
std::atomic<int> g_bendRow{0};  // the grid's next

uint16_t* bufferOf(int i) { return ui::drawBuffer(i >> 1) + (i & 1) * kStrip * kN; }

// one strip more, if there is one and a buffer for it
bool fill(TickType_t wait) {
  int8_t buf;
  if (g_next >= g_last || xQueueReceive(g_free, &buf, wait) != pdTRUE) return false;
  const int i = g_next++;
  if (i >= g_last) {
    xQueueSend(g_free, &buf, 0);
    return false;
  }
  const Strip s = stripOf(i);
  if (s.x0 < s.x1) compose(s.y0, s.y1, s.x0, s.x1, bufferOf(buf));
  const Filled f = {buf, static_cast<int8_t>(i)};
  xQueueSend(g_ready, &f, 0);
  return true;
}

// `s`, not g_bendSheet: the composer clears that as soon as no row is left to take, and
// the other core may still have the last one before it (a panic, seen on 2026-12-25).
void bendSome(Sheet& s) {
  const lv_area_t& a = g_bendArea;
  for (int j; (j = g_bendRow++) <= a.y2 / kCell;) {
    bend(s, a, max<int>(a.y1, j * kCell), min<int>(a.y2, j * kCell + kCell - 1));
  }
}

// both cores, a row of the grid each in turn
void bendBoth(Sheet& s, const lv_area_t& a) {
  g_bendArea = a;
  g_bendRow = a.y1 / kCell;
  g_bendSheet = &s;
  const bool alone = wlan::joining();  // core 0 would keep the piece it took until the radio is done
  if (!alone) xSemaphoreGive(g_go);
  bendSome(s);
  if (!alone) xSemaphoreTake(g_bendDone, portMAX_DELAY);
}

// Blends and sends g_show, with the other core if that one calls fill(). The bus sends
// what is ready by itself: here it is only handed the next strip between two blends.
void sendFrame() {
  int left = g_strips, flying = 0;
  auto done = [&](int8_t buf) {
    xQueueSend(g_free, &buf, 0);
    left--;
  };
  auto send = [&](const Filled& f) {
    const Strip s = stripOf(f.strip);
    if (s.x0 == s.x1) return done(f.buf);
    hw::send(f.buf, s.x0, s.y0, s.x1 - s.x0, s.y1 - s.y0, bufferOf(f.buf));
    flying++;
  };
  while (left) {
    Filled f;
    if (xQueueReceive(g_ready, &f, 0) == pdTRUE) {
      send(f);
      continue;
    }
    int sent = flying ? hw::sent(false) : -1;
    if (sent < 0) {
      if (fill(0)) continue;
      if (!flying) {  // the other core has what is left
        xQueueReceive(g_ready, &f, portMAX_DELAY);
        send(f);
        continue;
      }
      sent = hw::sent(true);
    }
    flying--;
    done(static_cast<int8_t>(sent));
  }
}

void composer(void*) {
  for (;;) {
    xSemaphoreTake(g_go, portMAX_DELAY);
    if (g_bendSheet) {
      bendSome(*g_bendSheet);
      g_bendSheet = nullptr;
      xSemaphoreGive(g_bendDone);
    } else {
      sendFrame();
      xSemaphoreGive(g_filled);
    }
  }
}

// Until the last frame is out, helping with it
void finish() {
  if (!g_going) return;
  while (g_next < g_last) fill(pdMS_TO_TICKS(20));
  xSemaphoreTake(g_filled, portMAX_DELAY);
  g_going = false;
}

// Rows y0 to y1 of the glass as they are now, by the task on core 0. finish() is to
// have been called.
void present(int y0, int y1) {
  memcpy(g_show.a, g_a, sizeof(g_a));
  memcpy(g_show.b, g_b, sizeof(g_b));
  memcpy(g_show.dim, g_dim, sizeof(g_dim));
  g_show.outside = g_outside;
  g_show.frame = g_frame;
  g_show.x0 = g_x0, g_show.x1 = g_x1;
  g_last = (y1 + kStrip - 1) / kStrip;
  g_next = y0 / kStrip;
  g_strips = g_last - g_next;
  g_bendSheet = nullptr;
  if (wlan::joining()) return sendFrame();  // core 0 is the radio's
  g_going = true;
  xSemaphoreGive(g_go);
}

// ---- the parts together

bool nextFrame(const char* mood) {
  const bool shown = skin::player::tick(mood);
  const auto* d = static_cast<const lv_image_dsc_t*>(lv_image_get_src(g_img));
  const uint16_t* f = shown && d ? reinterpret_cast<const uint16_t*>(d->data) : nullptr;
  if (f == g_frame) return false;
  g_frame = f;
  return true;
}

// What slide() asked for since the last drawing, in one go. False: nothing moved.
bool move(Sheet& s) {
  const lv_area_t& f = s.slid;
  const int dy = s.by, high = f.y2 - f.y1 + 1, n = abs(dy);
  if (!dy) return false;
  s.by = 0;
  if (n >= high) {
    toDraw(s, f);
    return false;
  }
  const uint32_t over = columns(f.x1, f.x2);
  uint32_t was[kUsedH];
  memcpy(was, s.used, sizeof(was));
  const size_t row = (f.x2 - f.x1 + 1) * 4;
  for (int i = 0; i < high - n; i++) {
    const int to = dy > 0 ? f.y2 - i : f.y1 + i, from = to - dy;
    if (!((was[to / kCell] | was[from / kCell]) & over)) continue;
    memcpy(s.flat + to * kN + f.x1, s.flat + from * kN + f.x1, row);
    s.used[to / kCell] |= was[from / kCell] & over;
  }
  // a cell all of whose rows came from empty ones is empty; the rest may say more than is there
  const int in0 = (f.x1 + kUsedW - 1) / kUsedW, in1 = f.x2 == kN - 1 ? (kN - 1) / kUsedW : (f.x2 + 1) / kUsedW - 1;
  const uint32_t whole = in0 <= in1 ? columns(in0 * kUsedW, in1 * kUsedW) : 0;
  for (int j = (f.y1 + kCell - 1) / kCell; (j + 1) * kCell - 1 <= f.y2; j++) {
    const int a = j * kCell - dy, b = a + kCell - 1;
    if (a < f.y1 || b > f.y2) continue;
    s.used[j] &= ~whole | was[a / kCell] | was[b / kCell];
  }
  lv_area_t in = f;
  if (dy > 0) in.y2 = f.y1 + n - 1;
  else in.y1 = f.y2 - n + 1;
  toDraw(s, in);
  return true;
}

void bendArea(Sheet& s, const lv_area_t& flat) {
  const lv_area_t a = bentArea(flat);
  if (a.x1 > a.x2 || a.y1 > a.y2) return;
  bendBoth(s, a);
  touchRows(a.y1, a.y2 + 1, a.x1, a.x2 + 1);
}

// What of Over's flat layer shows, with a little ahead of its edge
lv_area_t shown() {
  constexpr int kAhead = 24;
  const float off = g_seen - kC;
  switch (g_from) {
    case From::Right: return {max(0, kN - g_seen - kAhead), 0, kN - 1, kN - 1};
    case From::Top: return {0, 0, kN - 1, min(kN - 1, g_seen + kAhead)};
    case From::Bottom: return {0, max(0, kN - g_seen - kAhead), kN - 1, kN - 1};
    default: break;
  }
  // the box about the piece the line cuts off the disc
  const float half = sqrtf(max(0.0f, kC * kC - off * off));
  const int x = off >= kTenX * kC ? kN : static_cast<int>(kC + off * kTenX + half * kTenY);
  const int y = off >= kTenY * kC ? kN : static_cast<int>(kC + off * kTenY + half * kTenX);
  return {0, 0, min(kN - 1, x + kAhead), min(kN - 1, y + kAhead)};
}

// Leaves in `dirty` what lies in `box`; the rest goes to `rest`, and how many that is comes back.
int cutTo(Sheet& s, const lv_area_t& box, lv_area_t* rest) {
  int n = 0, in = 0;
  auto keep = [&](int32_t x1, int32_t y1, int32_t x2, int32_t y2) {
    if (x1 <= x2 && y1 <= y2) rest[n++] = {x1, y1, x2, y2};
  };
  for (int i = 0; i < s.dirtyN; i++) {
    const lv_area_t a = s.dirty[i];
    const lv_area_t c = {max(a.x1, box.x1), max(a.y1, box.y1), min(a.x2, box.x2), min(a.y2, box.y2)};
    if (c.x1 > c.x2 || c.y1 > c.y2) {
      rest[n++] = a;
      continue;
    }
    keep(a.x1, a.y1, a.x2, c.y1 - 1);
    keep(a.x1, c.y2 + 1, a.x2, a.y2);
    keep(a.x1, c.y1, c.x1 - 1, c.y2);
    keep(c.x2 + 1, c.y1, a.x2, c.y2);
    s.dirty[in++] = c;
  }
  s.dirtyN = in;
  // the strip that has come in and what changed beside it: in one, or where they meet is bent twice
  if (in > 1) {
    lv_area_t all = s.dirty[0];
    int sum = sizeOf(all);
    for (int i = 1; i < in; i++) all = joined(all, s.dirty[i]), sum += sizeOf(s.dirty[i]);
    if (sizeOf(all) <= sum + sum / 4) s.dirty[0] = all, s.dirtyN = 1;
  }
  return n;
}

lv_area_t g_rest[4 * kDirty];  // what of Over waits until it is seen
int g_restN = 0;

// What is dirty, into the flat layer: the last frame may still be on its way
void draw(Sheet& s) {
#if CHATQ_DEV
  const uint32_t t0 = micros();
#endif
  if (s.late && s.by) {  // what waits is not there to be moved
    s.by = 0;
    toDraw(s, s.slid);
  }
  s.moved = move(s);
  // A page that is still coming in is drawn as it comes: all of it at once held its first frame up.
  if (&s == &g_sheet[Over]) g_restN = g_seen < kN ? cutTo(s, shown(), g_rest) : 0;
  g_drawing = &s;
  for (int i = 0; i < s.dirtyN; i++) {
    wipe(s, s.dirty[i]);
    s.layer._clip_area = s.layer.phy_clip_area = s.dirty[i];
    if (s.draw) s.draw(&s.layer);
    settle(&s.layer);
  }
  g_drawing = nullptr;
  trace::mark(&s == g_sheet ? "base" : "over");
#if CHATQ_DEV
  const uint32_t us = micros() - t0;
  g_cost.drawUs += us;
  if (us > 20000) {
    char at[100];
    size_t n = 0;
    for (int i = 0; i < s.dirtyN && n < sizeof(at); i++) {
      const lv_area_t& a = s.dirty[i];
      n += snprintf(at + n, sizeof(at) - n, " %d,%d-%d,%d", (int)a.x1, (int)a.y1, (int)a.x2, (int)a.y2);
    }
    trace::note("drew %s:%s%s", &s == g_sheet ? "main" : "page", s.moved ? " slid" : "", at);
  }
#endif
}

// And what draw() drew into the bent one, which the last frame has to be done with
void bend(Sheet& s) {
#if CHATQ_DEV
  const uint32_t t0 = micros();
#endif
  if (s.moved) bendArea(s, s.slid);
  for (int i = 0; i < s.dirtyN; i++) {
    if (!s.moved || !within(s.dirty[i], s.slid)) bendArea(s, s.dirty[i]);
  }
  trace::mark("bend");
  s.dirtyN = 0;
  if (&s == &g_sheet[Over]) {
    for (int i = 0; i < g_restN; i++) toDraw(s, g_rest[i]);
    s.late = g_restN;
  }
#if CHATQ_DEV
  g_cost.bendUs += micros() - t0;
#endif
}

bool makeSheet(Sheet& s) {
  s.flat = static_cast<uint32_t*>(cqlink::psAlloc((kN + 1) * kN * 4));
  s.bent = static_cast<uint16_t*>(cqlink::psAlloc(kN * kN * 2));
  s.alpha = static_cast<uint8_t*>(cqlink::psAlloc(kN * kN));
  if (!s.flat || !s.bent || !s.alpha) return false;
  memset(s.flat, 0, (kN + 1) * kN * 4);
  memset(s.alpha, 0, kN * kN);
  lv_draw_buf_init(&s.buf, kN, kN, LV_COLOR_FORMAT_ARGB8888_PREMULTIPLIED, kN * 4, s.flat, kN * kN * 4);
  lv_layer_init(&s.layer);
  s.layer.draw_buf = &s.buf;
  s.layer.color_format = LV_COLOR_FORMAT_ARGB8888_PREMULTIPLIED;
  s.layer.buf_area = {0, 0, kN - 1, kN - 1};
  return true;
}

}  // namespace

bool begin(lv_obj_t* img) {
  g_img = img;
  g_gu = static_cast<int32_t(*)[kGrid]>(cqlink::psAlloc(sizeof(int32_t) * kGrid * kGrid));
  g_gv = static_cast<int32_t(*)[kGrid]>(cqlink::psAlloc(sizeof(int32_t) * kGrid * kGrid));
  if (!g_gu || !g_gv) {
    Serial.println("glass: no memory");
    return false;
  }
  for (int y = 0; y < kN; y++) {
    const float dy = y + 0.5f - kC;
    g_half[y] = static_cast<int16_t>(ceilf(sqrtf(max(0.0f, kC * kC - dy * dy))));
  }
  for (int j = 0; j < kGrid; j++) {
    for (int i = 0; i < kGrid; i++) {
      // a corner past the rim keeps the rim's own scale, so the cells there stay smooth
      const float dx = i * kCell + 0.5f - kC, dy = j * kCell + 0.5f - kC, r = hypotf(dx, dy), q = min(r, kC + 8);
      const float f = r < 0.01f ? sinf(kPhi) / kPhi : kC * asinf(q / kC * sinf(kPhi)) / kPhi / q;
      g_gu[j][i] = static_cast<int32_t>(constrain(kC + dx * f - 0.5f, 0.0f, kN - 2.0f) * 65536);
      g_gv[j][i] = static_cast<int32_t>(constrain(kC + dy * f - 0.5f, 0.0f, kN - 2.0f) * 65536);
    }
  }
  for (int x = 0; x < kN; x++) {
    const float sx = (x + 0.5f - kLeft) / kScale - 0.5f;
    g_at[x] = static_cast<uint16_t>(sx * 32);
  }
  const bool made = img && makeSheet(g_sheet[Base]) && makeSheet(g_sheet[Over]);
  g_blank = kit::screen();
  g_ready = xQueueCreate(kBufs, sizeof(Filled));
  g_free = xQueueCreate(kBufs, 1);
  g_go = xSemaphoreCreateBinary();
  g_bendDone = xSemaphoreCreateBinary();
  g_filled = xSemaphoreCreateBinary();
  if (!made || !g_ready || !g_free || !g_go || !g_bendDone || !g_filled ||
      xTaskCreatePinnedToCore(composer, "glass", 4096, nullptr, 2, nullptr, 0) != pdPASS) {
    Serial.println("glass: no memory");
    return false;
  }
  for (int8_t i = 0; i < kBufs; i++) xQueueSend(g_free, &i, 0);
  hw::beforeCommand = finish;
  g_ok = true;
  return true;
}

void take() {
  if (!g_ok || g_on) return;
  lv_screen_load(g_blank);
  lv_refr_now(lv_display_get_default());  // LVGL is done with the draw buffers
  // a wake invalidates LVGL's screen, which is the blank one: not over this
  lv_display_enable_invalidation(lv_display_get_default(), false);
  g_on = true;
  g_all = true;
}

void leave() {
  if (g_on) {
    finish();
    lv_display_enable_invalidation(lv_display_get_default(), true);
    hw::sendOver();
  }
  g_on = false;
}
bool on() { return g_on; }

void painter(Layer layer, Draw draw) {
  g_sheet[layer].draw = draw;
  dirty(layer);
}

void dirty(Layer layer) { dirty(layer, {0, 0, kN - 1, kN - 1}); }

void dirty(Layer layer, const lv_area_t& flat) {
  if (g_ok) toDraw(g_sheet[layer], flat);
}

void settle(lv_layer_t* l) {
  while (l->draw_task_head) lv_draw_dispatch_layer(nullptr, l);
}

void IRAM_ATTR drawn(int x1, int y1, int x2, int y2) {
  if (!g_drawing || x1 > x2) return;
  const uint32_t over = columns(x1, x2);
  for (int j = y1 / kCell; j <= y2 / kCell; j++) g_drawing->used[j] |= over;
}

void slide(Layer layer, const lv_area_t& f, int dy) {
  if (!g_ok) return;
  g_sheet[layer].slid = f;
  g_sheet[layer].by += dy;
}

void still() { g_still = true; }

void reveal(From from, float k) {
  const int n = static_cast<int>(lroundf(constrain(k, 0.0f, 1.0f) * kN));
  if (from == g_from && n == g_seen) return;
  g_from = from, g_seen = n;
  layEdge();
  g_all = true;
}

void dim(uint8_t (*at)(int y)) {
  for (int y = 0; y < kN; y++) {
    const uint8_t v = min<uint8_t>(at(y), 32);
    if (v == g_dim[y]) continue;
    g_dim[y] = v;
    touchRows(y, y + 1);
  }
}

bool tick(const char* mood) {
  if (!g_on || ui::dark()) {
    if (g_on) g_all = true;  // waking shows it all
    return false;
  }
#if CHATQ_DEV
  const uint32_t began = millis();
#endif
  // Under a page that covers all, with a finger on it or its list still coasting, the picture
  // stands still: a frame of the character's sends the whole glass, and the page is to keep up.
  const bool covered = g_seen >= kN, held = covered && (ui::touch().down || g_sheet[Over].by);
  trace::mark("page");
  const uint32_t t0 = micros();
  // What changes under such a page is drawn once in a while, so that little is left
  // for the first frame of the page's going.
  static uint32_t baseAt = 0;
  if (held) baseAt = millis();  // nor right after, when the next touch may come
  const bool base = !covered || (!held && !g_still && millis() - baseAt >= kUnderMs);
  if (base) {
    baseAt = millis();
    draw(g_sheet[Base]);
  }
  if (g_seen) draw(g_sheet[Over]);  // not seen: it can wait
  const bool drew = micros() - t0 >= kDrewUs;
  finish();
  trace::mark("wait");
  if (!held && !g_still && nextFrame(mood)) g_all = true;
  g_still = false;
  trace::mark("frame");
  if (base) bend(g_sheet[Base]);
  if (g_seen) bend(g_sheet[Over]);
  if (g_all) touchRows(0, kN);
  if (g_y0 >= g_y1) return false;
#if CHATQ_DEV
  const uint32_t t = micros();
#endif
  present(g_y0, g_y1);
  // While something moves the next frame is drawn beside this one's sending. Else core 0
  // has the character's next picture to decode, and both cores send.
  if (!drew) finish();
  trace::mark("send");
  g_all = false;
  g_y0 = kN, g_y1 = 0;
  g_x0 = kN, g_x1 = 0;
#if CHATQ_DEV
  g_cost.sendUs += micros() - t;
  g_cost.frames++;
  g_cost.worstMs = max<uint32_t>(g_cost.worstMs, millis() - began);
#endif
  return true;
}

void flatOf(int x, int y, float& fx, float& fy) {
  const float dx = x - kC, dy = y - kC, r = min(hypotf(dx, dy), kC);
  const float f = r < 0.01f ? 1 : kC * asinf(r / kC * sinf(kPhi)) / kPhi / r;
  fx = kC + dx * f;
  fy = kC + dy * f;
}

#if CHATQ_DEV
Cost cost() {
  const Cost c = g_cost;
  g_cost = {};
  return c;
}

void shot() {
  finish();
  static char line[(kN * 2 + 2) / 3 * 4 + 1];
  static uint16_t row[kN];
  // drawn() is to have told of every pixel, or it is neither shown nor cleared
  int stray = 0;
  for (const Sheet& s : g_sheet) {
    for (int i = 0; i < kN * kN; i++) stray += s.flat[i] >> 24 && !(s.used[i / kN / kCell] >> (i % kN / kUsedW) & 1);
  }
  Serial.printf("glass: %d stray pixels\n", stray);
  Serial.printf("shot: %d %d\n", kN, kN);
  for (int y = 0; y < kN; y++) {
    compose(y, y + 1, 0, kN, row);
    for (uint16_t& c : row) c = __builtin_bswap16(c);
    size_t n = 0;
    mbedtls_base64_encode(reinterpret_cast<unsigned char*>(line), sizeof(line), &n,
                          reinterpret_cast<const unsigned char*>(row), kN * 2);
    Serial.printf("#%d ", y);
    Serial.println(line);
    esp_task_wdt_reset();
  }
  Serial.println("shot: end");
}
#endif

}  // namespace glass
