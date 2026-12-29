#include "pen.h"

#pragma GCC optimize("O3")  // as glass.cpp: these run for every pixel

#include <math.h>

#include "glass.h"

namespace pen {

namespace {

constexpr float kC = 233;
constexpr float kRad = static_cast<float>(M_PI) / 180;
constexpr uint32_t kDark = 0x800000;     // under a filled checkbox, and its `!`
constexpr uint32_t kDarkGreen = 0x0B4A33;  // the same of a green one
constexpr uint32_t kGround = 0x0A0408;   // under an empty one's outline
constexpr uint32_t kKeyRgb = 0x5EF2F8, kKeyInk = 0x0A1418;

// the character at `i`, which moves past it; the texts are good UTF-8
uint32_t next(const char* s, uint32_t* i) {
  const uint8_t c = s[(*i)++];
  if (c < 0x80) return c;
  int more = c >= 0xF0 ? 3 : c >= 0xE0 ? 2 : 1;
  uint32_t v = c & (0x3F >> more);
  for (; more && (s[*i] & 0xC0) == 0x80; more--) v = v << 6 | (s[(*i)++] & 0x3F);
  return v;
}

uint32_t shade(uint32_t c, float k) {
  return static_cast<uint32_t>((c >> 16 & 255) * k) << 16 | static_cast<uint32_t>((c >> 8 & 255) * k) << 8 |
         static_cast<uint32_t>((c & 255) * k);
}

// ---- straight onto the layer
//
// glass.h's layers are ARGB8888, premultiplied, in PSRAM. LVGL draws a filled
// shape as triangles and a slanting line through four masks: a page of them took
// 64 ms. What is drawn here is written at once, row by row.

// What was drawn before has to be there: LVGL's tasks wait until they are asked for.
using glass::settle;

inline uint32_t* pixel(lv_layer_t* l, int x, int y) {
  return reinterpret_cast<uint32_t*>(l->draw_buf->data) + y * glass::kN + x;
}

// `sa`, 1 to 255, of `rgb` over what is there; two channels at a time
inline uint32_t over(uint32_t was, uint32_t rgb, uint32_t sa) {
  if (sa == 255) return 255u << 24 | rgb;
  constexpr uint32_t kTwo = 0x00FF00FF;
  const uint32_t s = sa + (sa >> 7), k = 256 - s;
  const uint32_t now = sa << 24 | ((rgb & kTwo) * s >> 8 & kTwo) | ((rgb >> 8 & 255) * s & 0xFF00);
  if (!(was >> 24)) return now;
  return now + ((was & kTwo) * k >> 8 & kTwo) + ((was >> 8 & kTwo) * k & ~kTwo);
}

inline void run(uint32_t* px, int n, uint32_t rgb, uint32_t sa) {
  if (sa == 255) {
    for (const uint32_t c = 255u << 24 | rgb; n > 0; n--) *px++ = c;
    return;
  }
  uint32_t was = 0, now = over(0, rgb, sa);  // the last one worked out: most are like the one before
  for (; n > 0; n--, px++) {
    if (*px != was) was = *px, now = over(was, rgb, sa);
    *px = now;
  }
}

void block(lv_layer_t* l, int x1, int y1, int x2, int y2, uint32_t rgb, uint8_t o) {
  const lv_area_t& c = l->_clip_area;
  x1 = max<int>(x1, c.x1), y1 = max<int>(y1, c.y1), x2 = min<int>(x2, c.x2), y2 = min<int>(y2, c.y2);
  if (x1 > x2 || y1 > y2 || !o) return;
  settle(l);
  glass::drawn(x1, y1, x2, y2);
  for (int y = y1; y <= y2; y++) run(pixel(l, x1, y), x2 - x1 + 1, rgb, o);
}

// ---- letters
//
// LVGL makes a task of each text, copies it, and unpacks each letter to a picture in
// PSRAM before it blends it: that was half of a page's time. The fonts are its plain
// ones, whose letters lie in flash as rows of pixels with no gap between them.

struct Glyph {
  const uint8_t* bits;
  int bpp, w, h, x, y;  // x, y: its top left on the layer
  uint32_t coverage(uint32_t i) const {  // 0 to 255
    const uint32_t at = i * bpp, most = (1u << bpp) - 1;
    return (bits[at >> 3] >> (8 - bpp - (at & 7)) & most) * 255 / most;
  }
};

// calls `each` for every letter of the line with something of it in the clip
template <class F>
void letters(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, Al al, int rim, F each) {
  const lv_area_t& c = l->_clip_area;
  const int base = lroundf(y), over = lv_font_get_line_height(f);
  if (!s[0] || base + over < c.y1 || base - 2 * over > c.y2) return;
  int at = lroundf(al == Al::Left ? x : x - (width(f, s) + 2) / (al == Al::Mid ? 2.0f : 1.0f));
  lv_font_glyph_dsc_t d;
  for (uint32_t i = 0; s[i] && at <= c.x2 + over;) {
    const uint32_t ch = next(s, &i);
    uint32_t j = i;
    lv_font_get_glyph_dsc(f, &d, ch, s[i] ? next(s, &j) : 0);
    Glyph g = {nullptr, d.format, d.box_w, d.box_h, at + d.ofs_x, base - d.box_h - d.ofs_y};
    at += d.adv_w;
    if (!d.box_w || !d.box_h || g.x - rim > c.x2 || g.x + g.w + rim <= c.x1 || g.y - rim > c.y2 || g.y + g.h + rim <= c.y1) continue;
    if (d.is_placeholder || !d.resolved_font) {  // a letter the font has not
      if (!rim) block(l, g.x, base - d.box_h * 3 / 4, g.x + g.w - 1, base - 1, 0x808080, 255);
      continue;
    }
    const auto* t = static_cast<const lv_font_fmt_txt_dsc_t*>(d.resolved_font->dsc);
    g.bits = static_cast<const uint8_t*>(t->glyph_bitmap) + t->glyph_dsc[d.gid.index].bitmap_index;
    each(g);
  }
}

void label(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t rgb, Al al, uint8_t o) {
  if (!o) return;
  settle(l);
  letters(l, s, f, x, y, al, 0, [&](const Glyph& g) {
    const lv_area_t& c = l->_clip_area;
    const int xa = max<int>(c.x1, g.x), xb = min<int>(c.x2, g.x + g.w - 1);
    const int ya = max<int>(c.y1, g.y), yb = min<int>(c.y2, g.y + g.h - 1);
    glass::drawn(xa, ya, xb, yb);
    for (int r = ya; r <= yb; r++) {
      uint32_t* px = pixel(l, xa, r);
      uint32_t i = (r - g.y) * g.w + xa - g.x;
      for (int n = xa; n <= xb; n++, px++, i++) {
        const uint32_t k = g.coverage(i);
        if (k) *px = over(*px, rgb, o == 255 ? k : (k * o + 128) >> 8);
      }
    }
  });
}

}  // namespace

Pt at(float r, float deg, Pt mid) { return {mid.x + r * sinf(deg * kRad), mid.y - r * cosf(deg * kRad)}; }

bool touches(const lv_layer_t* l, const lv_area_t& a) {
  const lv_area_t& c = l->_clip_area;
  return a.x1 <= c.x2 && a.x2 >= c.x1 && a.y1 <= c.y2 && a.y2 >= c.y1;
}

void told(const lv_layer_t* l, const lv_area_t& a) {
  const lv_area_t& c = l->_clip_area;
  if (touches(l, a)) glass::drawn(max(a.x1, c.x1), max(a.y1, c.y1), min(a.x2, c.x2), min(a.y2, c.y2));
}

bool narrow(lv_layer_t* l, const lv_area_t& a) {
  if (!touches(l, a)) return false;
  lv_area_t& c = l->_clip_area;
  c = {max(c.x1, a.x1), max(c.y1, a.y1), min(c.x2, a.x2), min(c.y2, a.y2)};
  return true;
}

void fill(lv_layer_t* l, float x, float y, float w, float h, uint32_t rgb, uint8_t o) {
  block(l, lroundf(x), lroundf(y), lroundf(x + w) - 1, lroundf(y + h) - 1, rgb, o);
}

void soft(lv_layer_t* l, float x, float y, float w, float h, float step, uint32_t rgb, const uint8_t (&o)[kSoft]) {
  const lv_area_t& c = l->_clip_area;
  constexpr int kOut = kSoft / 2;  // steps outside the box
  const int ya = max<int>(c.y1, lroundf(y - kOut * step)), yb = min<int>(c.y2, lroundf(y + h + kOut * step) - 1);
  const int xa = max<int>(c.x1, lroundf(x - kOut * step)), xb = min<int>(c.x2, lroundf(x + w + kOut * step) - 1);
  if (ya > yb || xa > xb) return;
  settle(l);
  glass::drawn(xa, ya, xb, yb);
  for (int r = ya; r <= yb; r++) {
    int from[kSoft + 1], to[kSoft + 1];  // of each step in this row, the next inside it
    int n = 0;
    for (; n < kSoft; n++) {
      const float out = (kOut - n) * step, round = max(0.0f, out + kOut * step);
      const float top = r + 0.5f - (y - out), low = y + h + out - (r + 0.5f), d = round - min(top, low);
      if (min(top, low) < 0) break;
      const float in = d > 0 ? round - sqrtf(max(0.0f, round * round - d * d)) : 0;
      from[n] = max<int>(c.x1, lroundf(x - out + in)), to[n] = min<int>(c.x2 + 1, lroundf(x + w + out - in));
      if (from[n] >= to[n]) break;
    }
    if (!n) continue;
    from[n] = to[n] = max(from[n - 1], to[n - 1]);  // the innermost is whole
    uint32_t* px = pixel(l, 0, r);
    for (int i = 0; i < n; i++) {
      run(px + from[i], min(from[i + 1], to[i]) - from[i], rgb, o[i]);
      if (i + 1 < n) run(px + to[i + 1], to[i] - to[i + 1], rgb, o[i]);
    }
  }
}

void poly(lv_layer_t* l, const Pt* p, int n, uint32_t rgb, uint8_t o) {
  constexpr int kMost = 20;  // the banner's discs
  if (n < 3 || n > kMost || !o) return;
  float x0 = p[0].x, x1 = x0, y0 = p[0].y, y1 = y0, turn = 0;
  for (int i = 0; i < n; i++) {
    const Pt &a = p[i], &b = p[(i + 1) % n];
    x0 = min(x0, a.x), x1 = max(x1, a.x), y0 = min(y0, a.y), y1 = max(y1, a.y);
    turn += a.x * b.y - b.x * a.y;
  }
  const lv_area_t& c = l->_clip_area;
  const int xa = max<int>(c.x1, floorf(x0)), xb = min<int>(c.x2, ceilf(x1) - 1);
  const int ya = max<int>(c.y1, floorf(y0)), yb = min<int>(c.y2, ceilf(y1) - 1);
  if (xa > xb || ya > yb) return;
  // how far inside a side a point is, in pixels, and half of one more: how much
  // of the pixel about it the side leaves
  struct {
    float x, y, c;
  } side[kMost];
  int sides = 0;
  for (int i = 0; i < n; i++) {
    const Pt &a = p[i], &b = p[(i + 1) % n];
    const float ex = b.x - a.x, ey = b.y - a.y, len = hypotf(ex, ey) * (turn < 0 ? -1 : 1);
    if (fabsf(len) < 1e-3f) continue;
    side[sides++] = {-ey / len, ex / len, (ey * a.x - ex * a.y) / len + 0.5f};
  }
  settle(l);
  glass::drawn(xa, ya, xb, yb);
  for (int y = ya; y <= yb; y++) {
    float k[kMost], from = xa, to = xb, in0 = xa, in1 = xb;  // the pixels it touches, and those it covers
    for (int i = 0; i < sides; i++) {
      const float sx = side[i].x;
      k[i] = side[i].x * 0.5f + side[i].y * (y + 0.5f) + side[i].c;
      if (sx > 1e-4f) {
        from = max(from, -k[i] / sx);
        in0 = max(in0, (1 - k[i]) / sx);
      } else if (sx < -1e-4f) {
        to = min(to, -k[i] / sx);
        in1 = min(in1, (1 - k[i]) / sx);
      } else {
        if (k[i] <= 0) to = from - 1;
        if (k[i] < 1 - 1e-3f) in1 = in0 - 1;
      }
    }
    if (from > to) continue;
    const int xs = max<int>(xa, floorf(from)), xe = min<int>(xb, ceilf(to));
    int full0 = ceilf(in0 - 1e-3f), full1 = floorf(in1 + 1e-3f);
    if (full0 > full1) full0 = xe + 1, full1 = xe;
    uint32_t* px = pixel(l, xs, y);
    for (int x = xs; x <= xe; x++, px++) {
      if (x == full0) {
        run(px, full1 - full0 + 1, rgb, o);
        px += full1 - full0;
        x = full1;
        continue;
      }
      float part = 1;
      for (int i = 0; i < sides; i++) part *= constrain(side[i].x * x + k[i], 0.0f, 1.0f);
      const uint32_t sa = static_cast<uint32_t>(part * o + 0.5f);
      if (sa) *px = over(*px, rgb, sa);
    }
  }
}

void line(lv_layer_t* l, Pt a, Pt b, float w, uint32_t rgb, uint8_t o) {
  const int wide = max(1L, lroundf(w)), back = wide / 2;
  const float dx = b.x - a.x, dy = b.y - a.y, len = hypotf(dx, dy);
  if (len < 1e-3f) return;
  // one that is level or upright lies on whole pixels, or it would be a blur
  if (fabsf(dy) < 0.01f) {
    const int y = static_cast<int>(a.y) - back;
    return block(l, min(a.x, b.x), y, static_cast<int>(max(a.x, b.x)) - 1, y + wide - 1, rgb, o);
  }
  if (fabsf(dx) < 0.01f) {
    const int x = static_cast<int>(a.x) - back;
    return block(l, x, min(a.y, b.y), x + wide - 1, static_cast<int>(max(a.y, b.y)) - 1, rgb, o);
  }
  const float nx = -dy / len * wide / 2, ny = dx / len * wide / 2;
  const Pt p[4] = {{a.x + nx, a.y + ny}, {b.x + nx, b.y + ny}, {b.x - nx, b.y - ny}, {a.x - nx, a.y - ny}};
  poly(l, p, 4, rgb, o);
}

void loop(lv_layer_t* l, const Pt* p, int n, float w, uint32_t rgb, uint8_t o) {
  for (int i = 0; i < n; i++) line(l, p[i], p[(i + 1) % n], w, rgb, o);
}

int cut(Pt out[8], float x, float y, float w, float h, float tl, float tr, float br, float bl) {
  int n = 0;
  auto corner = [&](Pt a, Pt b, bool cutOff) {
    out[n++] = a;
    if (cutOff) out[n++] = b;
  };
  corner({x, y + tl}, {x + tl, y}, tl > 0);
  corner({x + w - tr, y}, {x + w, y + tr}, tr > 0);
  corner({x + w, y + h - br}, {x + w - br, y + h}, br > 0);
  corner({x + bl, y + h}, {x, y + h - bl}, bl > 0);
  return n;
}

void arc(lv_layer_t* l, int r, int w, float d0, float d1, uint32_t rgb, uint8_t o) {
  if (d1 <= d0) return;
  lv_draw_arc_dsc_t d;
  lv_draw_arc_dsc_init(&d);
  d.center = {static_cast<int32_t>(kC), static_cast<int32_t>(kC)};
  d.radius = r;
  d.width = w;
  d.color = lv_color_hex(rgb);
  d.opa = o;
  if (d1 - d0 >= 360) {
    d.start_angle = 0;
    d.end_angle = 360;
  } else {  // LVGL counts from 3 o'clock
    d.start_angle = fmodf(d0 + 270, 360);
    d.end_angle = fmodf(d1 + 270, 360);
  }
  told(l, {static_cast<int32_t>(kC) - r, static_cast<int32_t>(kC) - r, static_cast<int32_t>(kC) + r, static_cast<int32_t>(kC) + r});
  lv_draw_arc(l, &d);
}

void sector(lv_layer_t* l, int r, int w, float d0, float d1, uint32_t rgb, uint8_t o, float soft, Pt mid) {
  if (d1 <= d0 || !o) return;
  const float in = r - w, half = soft / 2;
  float x0 = 1e6f, y0 = 1e6f, x1 = -1e6f, y1 = -1e6f;
  auto add = [&](Pt p) { x0 = min(x0, p.x), y0 = min(y0, p.y), x1 = max(x1, p.x), y1 = max(y1, p.y); };
  add(at(r, d0, mid)), add(at(in, d0, mid)), add(at(r, d1, mid)), add(at(in, d1, mid));
  for (float q = ceilf(d0 / 90) * 90; q < d1; q += 90) add(at(r, q, mid));
  const lv_area_t& c = l->_clip_area;
  const int xa = max<int>(c.x1, floorf(x0 - half)), xb = min<int>(c.x2, ceilf(x1 + half));
  const int ya = max<int>(c.y1, floorf(y0 - half)), yb = min<int>(c.y2, ceilf(y1 + half));
  if (xa > xb || ya > yb) return;

  settle(l);
  glass::drawn(xa, ya, xb, yb);

  const float s0 = sinf(d0 * kRad), c0 = cosf(d0 * kRad), s1 = sinf(d1 * kRad), c1 = cosf(d1 * kRad);
  const float far2 = (r + half) * (r + half), near2 = max(0.0f, in - half) * max(0.0f, in - half);
  // between these a pixel is clear of both rims, and needs no root
  const float full1 = max(0.0f, in + half) * max(0.0f, in + half), full2 = max(0.0f, r - half) * max(0.0f, r - half);
  const float per = 1 / soft;
  for (int y = ya; y <= yb; y++) {
    const float dy = y + 0.5f - mid.y;
    if (dy * dy >= far2) continue;
    // the part of the row inside the outer rim and both ends
    const float wide = sqrtf(far2 - dy * dy);
    float from = -wide, to = wide;
    auto keep = [&](float k, float least) {  // where dx * k > least
      if (k > 1e-4f) from = max(from, least / k);
      else if (k < -1e-4f) to = min(to, least / k);
      else if (least >= 0) to = from - 1;
    };
    keep(c0, -half - dy * s0);
    keep(-c1, -half + dy * s1);
    if (from > to) continue;
    const int xs = max<int>(xa, floorf(from + mid.x - 0.5f)), xe = min<int>(xb, ceilf(to + mid.x - 0.5f));
    if (xs > xe) continue;
    uint32_t* px = pixel(l, xs, y);
    float dx = xs + 0.5f - mid.x, a = (dx * c0 + dy * s0) * per + 0.5f, b = 0.5f - (dx * c1 + dy * s1) * per;
    for (int x = xs; x <= xe; x++, px++, dx += 1, a += c0 * per, b -= c1 * per) {
      const float q2 = dx * dx + dy * dy;
      if (q2 >= far2 || q2 <= near2 || a <= 0 || b <= 0) continue;
      uint32_t sa = o;
      if (a < 1 || b < 1 || q2 < full1 || q2 > full2) {
        const float q = sqrtf(q2);
        const float k = min(a, 1.0f) * min(b, 1.0f) * min((r - q) * per + 0.5f, 1.0f) * min((q - in) * per + 0.5f, 1.0f);
        sa = static_cast<uint32_t>(k * o + 0.5f);
        if (!sa) continue;
      }
      *px = over(*px, rgb, sa);
    }
  }
}

void disc(lv_layer_t* l, float x, float y, float r, uint32_t rgb, uint8_t o) {
  const lv_area_t a = {static_cast<int32_t>(lroundf(x - r)), static_cast<int32_t>(lroundf(y - r)),
                       static_cast<int32_t>(lroundf(x + r)) - 1, static_cast<int32_t>(lroundf(y + r)) - 1};
  if (!touches(l, a)) return;
  lv_draw_fill_dsc_t d;
  lv_draw_fill_dsc_init(&d);
  d.radius = LV_RADIUS_CIRCLE;
  d.color = lv_color_hex(rgb);
  d.opa = o;
  told(l, a);
  lv_draw_fill(l, &d, &a);
}

int width(const lv_font_t* f, const char* s) {
  int w = 0;
  for (uint32_t i = 0; s[i];) {
    const uint32_t c = next(s, &i);
    uint32_t j = i;
    w += lv_font_get_glyph_width(f, c, s[i] ? next(s, &j) : 0);
  }
  return w;
}

void text(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t rgb, Al al, uint8_t o) {
  label(l, s, f, x, y, rgb, al, o);
}

void halo(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t rgb, uint8_t o) {
  // the letter eight times about itself, `o` each, comes to 1 - (1 - o) ^ (what its neighbours cover)
  static uint8_t come[8 * 16 + 1];
  static int of = -1;
  if (o != of) {
    of = o;
    for (int i = 0; i <= 8 * 16; i++) come[i] = lroundf(255 * (1 - powf(1 - o / 255.0f, i / 16.0f)));
  }
  constexpr int kMost = 40;
  static uint8_t cover[kMost + 4][kMost + 4];  // two free pixels all round
  if (!o) return;
  settle(l);
  letters(l, s, f, x, y, Al::Left, 1, [&](const Glyph& g) {
    if (g.w > kMost || g.h > kMost) return;
    for (int r = 0; r < g.h + 4; r++) memset(cover[r], 0, g.w + 4);
    for (int r = 0, i = 0; r < g.h; r++) {
      for (int c = 0; c < g.w; c++) cover[r + 2][c + 2] = (g.coverage(i++) + 8) >> 4;
    }
    const lv_area_t& c = l->_clip_area;
    const int xa = max<int>(c.x1, g.x - 1), xb = min<int>(c.x2, g.x + g.w);
    const int ya = max<int>(c.y1, g.y - 1), yb = min<int>(c.y2, g.y + g.h);
    glass::drawn(xa, ya, xb, yb);
    for (int r = ya; r <= yb; r++) {
      const int cr = r - g.y + 2;
      const uint8_t *up = cover[cr - 1] + xa - g.x + 2, *on = cover[cr] + xa - g.x + 2, *low = cover[cr + 1] + xa - g.x + 2;
      uint32_t* px = pixel(l, xa, r);
      for (int n = xa; n <= xb; n++, px++, up++, on++, low++) {
        const int sum = up[-1] + up[0] + up[1] + on[-1] + on[1] + low[-1] + low[0] + low[1];
        if (come[sum]) *px = over(*px, rgb, come[sum]);
      }
    }
  });
}

void said(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t rgb, Al al, uint8_t o) {
  label(l, s, f, x + 1, y + 1, 0, al, o * 0.6f);
  label(l, s, f, x, y, rgb, al, o);
}

void row(lv_layer_t* l, float x, float y, float w, float h, uint32_t rgb, bool lit) {
  if (!touches(l, area(x - 1, y - 1, w + 3, h + 3))) return;
  if (!lit) {
    fill(l, x - 1, y, 4, h, 0, 102);
    return fill(l, x, y, 2, h, rgb, 153);
  }
  Pt p[8];
  poly(l, p, cut(p, x - 1, y - 1, w + 3, h + 3, 0, 0, 12, 0), 0x2A0404, 200);
  poly(l, p, cut(p, x, y, w, h, 0, 0, 11, 0), kPlate);
}

void around(lv_layer_t* l, const char* s, const lv_font_t* f, float r, float deg, uint32_t rgb, Al al, uint8_t o,
            Pt mid) {
  if (!o) return;
  float d = deg;
  const float all = width(f, s) / r / kRad;
  if (al == Al::Mid) d -= all / 2;
  if (al == Al::Right) d -= all;
  lv_draw_letter_dsc_t g;
  lv_draw_letter_dsc_init(&g);
  g.font = f;
  g.color = lv_color_hex(rgb);
  g.opa = o;
  for (uint32_t i = 0; s[i];) {
    const uint32_t c = next(s, &i);
    const float w = lv_font_get_glyph_width(f, c, 0) / r / kRad;
    const Pt p = at(r, d + w / 2, mid);
    g.unicode = c;
    g.rotation = lroundf((d + w / 2) * 10);
    const lv_point_t q = {static_cast<int32_t>(lroundf(p.x)), static_cast<int32_t>(lroundf(p.y))};
    const int h = lv_font_get_line_height(f);
    const lv_area_t a = area(p.x - h, p.y - h, 2 * h, 2 * h);
    if (!touches(l, a)) {
      d += w;
      continue;
    }
    told(l, a);
    lv_draw_letter(l, &g, &q);
    d += w;
  }
}

int wrap(const lv_font_t* f, const char* s, int w, int most, char* out, size_t cap, uint16_t* starts) {
  const int dots = lv_font_get_glyph_width(f, 0x2026, 0);
  size_t at = 0;
  int n = 0;
  uint32_t i = 0;
  while (s[i] == ' ') i++;
  while (s[i] && n < most && at + 8 < cap) {
    const bool last = n == most - 1;
    const uint32_t from = i;
    uint32_t end = i, space = 0;  // where the line could end, and the last space in it
    uint32_t roomy = i;           // the end that leaves room for the ellipsis
    int x = 0;
    while (s[i]) {
      uint32_t j = i;
      const uint32_t c = next(s, &j);
      if (c == '\n') break;
      const int g = lv_font_get_glyph_width(f, c, 0);
      if (x + g > w && i > from) break;
      if (c == ' ') space = i;
      x += g;
      i = end = j;
      if (x + dots <= w) roomy = j;
    }
    const bool more = s[i] && s[i] != '\n';
    if (more && !last && s[i] != ' ' && space > from) i = end = space;
    // text left over after the last line, on this one or behind its end
    const bool cut = last && (more || (s[i] && s[i + strspn(s + i, " \n")]));
    if (cut) end = roomy;
    while (end > from && s[end - 1] == ' ') end--;
    const size_t len = min<size_t>(end - from, cap - at - 5);
    starts[n++] = at;
    memcpy(out + at, s + from, len);
    at += len;
    if (cut) {
      memcpy(out + at, "\xE2\x80\xA6", 3);
      at += 3;
    }
    out[at++] = 0;
    if (s[i] == '\n') i++;
    while (s[i] == ' ') i++;
  }
  return n;
}

// ---- marks

uint32_t ink(Sign s) {
  switch (s) {
    case Sign::Need:
    case Sign::Work: return kYellow;
    case Sign::Cut:
    case Sign::Queue: return kGreen;
    default: return kRed;
  }
}

Blink blink(uint32_t t) {
  Blink b;
  if (t < 1950) {
    const float at = t % 400;
    b.box = at < 270 ? Blink::Box::Full : Blink::Box::Empty;
    b.bar = constrain(min(at, 270 - at) / 50, 0.0f, 1.0f);
  }
  if (t >= 1950 && t < 2014) b.ghost = (2014 - t) / 64.0f;
  // the PC's dips are 30 ms, less than a frame here
  for (uint32_t x : {2115u, 2355u, 2465u, 2715u}) {
    if (t + 18 > x && t < x + 18) b.o = 0.5f;
  }
  return b;
}

uint32_t look(const Blink& b) {
  return static_cast<uint32_t>(b.box) | static_cast<uint32_t>(b.bar * 4) << 2 | (b.o < 1 ? 32u : 0u) |
         static_cast<uint32_t>(ceilf(b.ghost * 4)) << 6;
}

uint32_t lit(uint32_t rgb, const Blink& b) {
  uint32_t out = 0;
  for (int k = 0; k < 24; k += 8) {
    out |= static_cast<uint32_t>(lroundf(mix(rgb >> k & 255, kTeal >> k & 255, b.bar / 2))) << k;
  }
  return out;
}

void sign(lv_layer_t* l, float x, float y, float z, Sign s, const Blink& b, bool query) {
  if (s == Sign::None || !touches(l, area(x - z - 1, y - z - 1, 2 * z + 2, 2 * z + 2))) return;
  const bool ghost = s == Sign::Queue && b.box == Blink::Box::Rest;
  if (ghost && b.ghost <= 0) return;
  const bool full = b.box == Blink::Box::Full ||
                    (b.box == Blink::Box::Rest && (s == Sign::Need || s == Sign::Unread || s == Sign::Cut));
  const uint32_t c = full ? lit(ink(s), b) : ink(s);
  const uint32_t dark = s == Sign::Cut || s == Sign::Queue ? kDarkGreen : kDark;
  const uint8_t o = 255 * b.o * (ghost ? b.ghost : 1);
  const float k = z / 11;
  Pt p[8];
  // `i` in from the edge
  auto box = [&](float i, uint32_t rgb) {
    const float q = z - i * k;
    poly(l, p, cut(p, x - q, y - q, 2 * q, 2 * q, 0, 0, 0, (9 - 0.586f * i) * k), rgb, o);
  };
  // the PC's strokes, in a box of side 1 from the corner
  auto mark = [&](uint32_t rgb) {
    static constexpr float kHook[][2] = {{0.34f, 0.37f}, {0.38f, 0.27f}, {0.5f, 0.24f}, {0.63f, 0.27f},
                                         {0.67f, 0.37f}, {0.63f, 0.46f}, {0.5f, 0.54f},  {0.5f, 0.62f}};
    const float w = max(1.5f, 0.26f * z);
    auto at = [&](int i) { return Pt{x - z + 2 * z * kHook[i][0], y - z + 2 * z * kHook[i][1]}; };
    for (int i = 0; i < 7; i++) line(l, at(i), at(i + 1), w, rgb, o);
    fill(l, x - w / 2, y - z + 1.4f * z, w, w, rgb, o);
  };
  if (!full) {
    box(0, c);
    box(2.4f, kGround);
    if (query) mark(c);
    return;
  }
  box(0, dark);
  box(1, c);
  box(2.2f, shade(c, 0.6f));
  box(3.2f, c);
  if (query) return mark(dark);
  fill(l, x - 1.2f * k, y - 6 * k, max(2.0f, 2.8f * k), 7.6f * k, dark, o);
  fill(l, x - 1.2f * k, y + 3.6f * k, max(2.0f, 2.8f * k), max(2.0f, 2.8f * k), dark, o);
}

void mark(lv_layer_t* l, float x, float y, Mark m, uint32_t rgb) {
  if (m == Mark::None || !touches(l, area(x - 10, y - 8, 20, 16))) return;
  const Pt b[4] = {{x - 9, y - 7}, {x + 9, y - 7}, {x + 9, y + 7}, {x - 9, y + 7}};
  loop(l, b, 4, 2, rgb);
  if (m == Mark::Panel) fill(l, x - 9, y - 7, 18, 4, rgb);
  if (m == Mark::Term) {
    line(l, {x - 5, y - 3}, {x - 1.5f, y}, 2, rgb);
    line(l, {x - 1.5f, y}, {x - 5, y + 3}, 2, rgb);
    line(l, {x + 1, y + 3}, {x + 5, y + 3}, 2, rgb);
  }
  if (m == Mark::Run) {
    const Pt t[3] = {{x - 3, y - 4}, {x + 4, y}, {x - 3, y + 4}};
    poly(l, t, 3, rgb);
  }
}

void pick(lv_layer_t* l, float x, float y, bool multi, bool on, uint32_t rgb, uint32_t tick) {
  if (multi) {
    const Pt p[4] = {{x - 6, y - 6}, {x + 6, y - 6}, {x + 6, y + 6}, {x - 6, y + 6}};
    if (on) poly(l, p, 4, rgb);
    else loop(l, p, 4, 1.4f, rgb);
  } else if (on) {
    disc(l, x, y, 6.5f, rgb);
  } else {
    Pt was = {x, y - 6};
    for (int i = 1; i <= 28; i++) {
      const float a = 2 * static_cast<float>(M_PI) * i / 28;
      const Pt to = {x + 6 * sinf(a), y - 6 * cosf(a)};
      line(l, was, to, 1.4f, rgb);
      was = to;
    }
  }
  if (!on) return;
  line(l, {x - 3.5f, y}, {x - 1, y + 2.8f}, 2, tick);
  line(l, {x - 1, y + 2.8f}, {x + 3.8f, y - 3}, 2, tick);
}

void crosshair(lv_layer_t* l, float right, float y, float w, uint8_t o) {
  constexpr uint32_t c = 0x862B25;
  const float h = roundf(w * 1.12f), leg = roundf(w * 0.22f), x = roundf(right - w), top = roundf(y - h / 2);
  for (float bx : {x, x + w - leg}) {
    for (float by : {top, top + h - 2}) fill(l, bx, by, leg, 2, c, o);
  }
  for (float bx : {x, x + w - 2}) {
    for (float by : {top, top + h - leg}) fill(l, bx, by, 2, leg, c, o);
  }
  const float cx = x + w / 2, cy = top + h / 2, dy = w * 0.36f, dx = w * 0.3f;
  const Pt d[4] = {{cx, cy - dy}, {cx + dx, cy}, {cx, cy + dy}, {cx - dx, cy}};
  loop(l, d, 4, 1.5f, c, o);
  fill(l, cx - 1, cy - 1, 2, 2, c, o);
}

void key(lv_layer_t* l, float x, float y, Key k, const char* name, float on, float held) {
  if (!touches(l, area(x - 40, y - 40, 80, 66))) return;
  const uint8_t o = 255 * on;
  disc(l, x, y, 17, kKeyRgb, o);
  auto stroke = [&](std::initializer_list<Pt> p) {
    const Pt* a = p.begin();
    for (size_t i = 1; i < p.size(); i++) line(l, {x + a[i - 1].x, y + a[i - 1].y}, {x + a[i].x, y + a[i].y}, 3, kKeyInk, o);
  };
  switch (k) {
    case Key::Open:
      stroke({{-2, -7}, {-7, -7}, {-7, 7}, {7, 7}, {7, 2}});
      stroke({{1, -7}, {7, -7}, {7, -1}});
      stroke({{7, -7}, {-1, 1}});
      break;
    case Key::Read: stroke({{-7, 0}, {-2, 5}, {7, -6}}); break;
    case Key::Archive:
      stroke({{-8, -7}, {8, -7}, {8, -2}, {-8, -2}, {-8, -7}});
      stroke({{-6, -2}, {-6, 7}, {6, 7}, {6, -2}});
      stroke({{-2, 2}, {3, 2}});
      break;
    case Key::Delete:
      stroke({{-6, -6}, {6, 6}});
      stroke({{6, -6}, {-6, 6}});
      break;
  }
  if (held > 0) {
    lv_draw_arc_dsc_t d;
    lv_draw_arc_dsc_init(&d);
    d.center = {static_cast<int32_t>(lroundf(x)), static_cast<int32_t>(lroundf(y))};
    d.radius = 24;
    d.width = 4;
    d.color = lv_color_hex(kKeyRgb);
    d.start_angle = held >= 1 ? 0 : 270;
    d.end_angle = held >= 1 ? 360 : fmodf(270 + 360 * held, 360);
    told(l, {d.center.x - 24, d.center.y - 24, d.center.x + 24, d.center.y + 24});
    lv_draw_arc(l, &d);
  }
  text(l, name, &font_s, x, y - 25, kRed, Al::Mid, o);
}

}  // namespace pen
