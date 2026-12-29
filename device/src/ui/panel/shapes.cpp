// Panel view's shapes (panel.h): round boxes, strokes, the clock and the bubble,
// written straight onto a flat layer of glass.h as pen.cpp writes its own.
#include "panel.h"

#pragma GCC optimize("O3")  // as pen.cpp: these run for every pixel

#include <ctype.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

namespace hud {
namespace panel {

namespace {

constexpr float kRad = static_cast<float>(M_PI) / 180;
constexpr float kTurn = 2 * static_cast<float>(M_PI);

// ---- pixels, as pen.cpp's own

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

// one pixel, `cover` of it, 0 to 1
inline void dot(uint32_t* px, uint32_t rgb, float cover, uint8_t o) {
  const uint32_t sa = static_cast<uint32_t>(cover * o + 0.5f);
  if (sa) *px = over(*px, rgb, sa);
}

// The pixels from x0,y0 to x1,y1 that are being redrawn, told of; false: none.
bool boxOf(lv_layer_t* l, float x0, float y0, float x1, float y1, int& xa, int& ya, int& xb, int& yb) {
  const lv_area_t& c = l->_clip_area;
  xa = max<int>(c.x1, floorf(x0)), xb = min<int>(c.x2, ceilf(x1) - 1);
  ya = max<int>(c.y1, floorf(y0)), yb = min<int>(c.y2, ceilf(y1) - 1);
  if (xa > xb || ya > yb) return false;
  settle(l);
  glass::drawn(xa, ya, xb, yb);
  return true;
}

// ---- round boxes: distances from the edge, worked out only near it

// Half the width, `dy` from its middle, of a box 2hw by 2hh with corners r; below 0: none there.
float halfAt(float hw, float hh, float r, float dy) {
  dy = fabsf(dy);
  if (hw < 0 || dy > hh) return -1;
  const float q = dy - (hh - r);
  return q <= 0 ? hw : hw - r + sqrtf(max(0.0f, r * r - q * q));
}

// how far outside its edge a point is, from its middle; below 0 inside
inline float outside(float px, float py, float hw, float hh, float r) {
  const float qx = fabsf(px) - (hw - r), qy = fabsf(py) - (hh - r);
  if (qx > 0 && qy > 0) return sqrtf(qx * qx + qy * qy) - r;
  return max(qx, qy) - r;
}

// A row from i0 to i1: the pixels within `mid` of `cx` are all `a` strong (0: left
// alone), `edge` does the rest one by one.
template <class F>
void span(uint32_t* line, int i0, int i1, float cx, float mid, uint32_t a, uint32_t rgb, F edge) {
  int m0 = i1 + 1, m1 = i1;
  if (mid >= 0) {
    const int from = max<int>(i0, ceilf(cx - mid - 0.5f)), to = min<int>(i1, floorf(cx + mid - 0.5f));
    if (from <= to) m0 = from, m1 = to;
  }
  for (int i = i0; i < m0; i++) edge(i);
  if (a && m1 >= m0) run(line + m0, m1 - m0 + 1, rgb, a);
  for (int i = m1 + 1; i <= i1; i++) edge(i);
}

// How far along the outline a point by it is, clockwise from where the top edge
// begins, as canvas's roundRect runs; a and b are half its straight sides.
float along(float dx, float dy, float a, float b, float r) {
  const float q = r * static_cast<float>(M_PI_2), qx = fabsf(dx) - a, qy = fabsf(dy) - b;
  if (qx > 0 && qy > 0) {
    if (dx > 0) return dy < 0 ? 2 * a + r * atan2f(qx, qy) : 2 * a + q + 2 * b + r * atan2f(qy, qx);
    return dy > 0 ? 4 * a + 2 * q + 2 * b + r * atan2f(qx, qy) : 4 * a + 3 * q + 4 * b + r * atan2f(qy, qx);
  }
  if (qx > qy) return dx > 0 ? 2 * a + q + (dy + b) : 4 * a + 3 * q + 2 * b + (b - dy);
  return dy < 0 ? dx + a : 2 * a + 2 * q + 2 * b + (a - dx);
}

// ---- a ring's piece with round ends

void arcBand(lv_layer_t* l, float cx, float cy, float r, float w, float a0, float a1, uint32_t rgb, uint8_t o) {
  if (a1 - a0 <= 1e-3f || !o) return;  // none of it: canvas draws no dot for that either
  const float reach = w / 2 + 0.5f, most = min(1.0f, w);
  const float e0x = cx + r * sinf(a0 * kRad), e0y = cy - r * cosf(a0 * kRad);
  const float e1x = cx + r * sinf(a1 * kRad), e1y = cy - r * cosf(a1 * kRad);
  float x0 = min(e0x, e1x), x1 = max(e0x, e1x), y0 = min(e0y, e1y), y1 = max(e0y, e1y);
  for (float q = ceilf(a0 / 90) * 90; q < a1; q += 90) {
    const float x = cx + r * sinf(q * kRad), y = cy - r * cosf(q * kRad);
    x0 = min(x0, x), x1 = max(x1, x), y0 = min(y0, y), y1 = max(y1, y);
  }
  int xa, ya, xb, yb;
  if (!boxOf(l, x0 - reach, y0 - reach, x1 + reach, y1 + reach, xa, ya, xb, yb)) return;
  const float mid = (a0 + a1) / 2 * kRad, half = (a1 - a0) / 2 * kRad;
  const float mx = sinf(mid), my = -cosf(mid);
  const float least = half >= static_cast<float>(M_PI) ? -2 : cosf(half);  // of the way toward the middle
  const float far = r + reach, near = r - reach;
  for (int y = ya; y <= yb; y++) {
    const float dy = y + 0.5f - cy;
    if (fabsf(dy) >= far) continue;
    const float wide = sqrtf(far * far - dy * dy);
    const float hole = near > 0 && fabsf(dy) < near ? sqrtf(near * near - dy * dy) : -1;
    const int i0 = max<int>(xa, floorf(cx - wide)), i1 = min<int>(xb, ceilf(cx + wide) - 1);
    uint32_t* line = pixel(l, 0, y);
    span(line, i0, i1, cx, hole, 0, rgb, [&](int i) {
      const float dx = i + 0.5f - cx, q = sqrtf(dx * dx + dy * dy);
      float d;
      if (dx * mx + dy * my >= q * least) {
        d = fabsf(q - r);
      } else {
        const float px = i + 0.5f, py = y + 0.5f;
        d = sqrtf(min((px - e0x) * (px - e0x) + (py - e0y) * (py - e0y), (px - e1x) * (px - e1x) + (py - e1y) * (py - e1y)));
      }
      const float k = min(reach - d, most);
      if (k > 0) dot(line + i, rgb, k, o);
    });
  }
}

// ---- the clock: art.rs's seven segments, as cell() and clock() of the mock

constexpr float kTall = 26, kWd = 13, kTh = 3.2f, kCg = 2.6f, kSep = kWd * 0.66f;
constexpr float kTan = 0.1227846f;  // of 7 degrees, the slant
constexpr float kSl = kTan * kTall;
constexpr float kXs[5] = {0, kWd + kCg, 2 * (kWd + kCg), 2 * (kWd + kCg) + kSep + kCg, 3 * (kWd + kCg) + kSep + kCg};
constexpr float kSegW = kXs[4] + kWd + kSl + 1, kSegH = kTall + 1;

// bit 0 is segment a, to bit 6, g
uint8_t litOf(char c) {
  static const uint8_t kDigits[10] = {0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F};
  if (c >= '0' && c <= '9') return kDigits[c - '0'];
  return c == '-' ? 0x40 : 0;
}

// The segments `lit` of a cell `w` by `tall` with strokes `t`, `dx` and `top` into the
// clock, which stands at x, y, `k` times its size.
void cell(lv_layer_t* l, uint8_t lit, float dx, float top, float w, float tall, float t, float x, float y, float k,
          uint32_t rgb, uint8_t o) {
  const float h = t / 2, g = max(0.4f, t * 0.18f), m = top + tall / 2;
  const float left = h, right = w - h, head = top + h, foot = top + tall - h;
  for (int s = 0; s < 7; s++) {
    if (!(lit >> s & 1)) continue;
    pen::Pt p[6];
    if (s == 0 || s == 3 || s == 6) {  // a, d, g lie
      const float a = left + g, b = right - g, q = s == 0 ? head : s == 3 ? foot : m;
      p[0] = {a, q}, p[1] = {a + h, q - h}, p[2] = {b - h, q - h};
      p[3] = {b, q}, p[4] = {b - h, q + h}, p[5] = {a + h, q + h};
    } else {  // b, c, e, f stand
      const bool upper = s == 1 || s == 5;
      const float a = upper ? head + g : m + g, b = upper ? m - g : foot - g, q = s <= 2 ? right : left;
      p[0] = {q, a}, p[1] = {q + h, a + h}, p[2] = {q + h, b - h};
      p[3] = {q, b}, p[4] = {q - h, b - h}, p[5] = {q - h, a + h};
    }
    for (pen::Pt& v : p) v = {x + k * (dx + v.x - kTan * v.y + kSl + 0.5f), y + k * (v.y + 0.5f)};
    pen::poly(l, p, 6, rgb, o);
  }
}

}  // namespace

void rrFill(lv_layer_t* l, float x, float y, float w, float h, float r, uint32_t rgb, uint8_t o) {
  if (w <= 0 || h <= 0 || !o) return;
  int xa, ya, xb, yb;
  if (!boxOf(l, x, y, x + w, y + h, xa, ya, xb, yb)) return;
  const float hw = w / 2, hh = h / 2, cx = x + hw, cy = y + hh;
  r = constrain(r, 0.0f, min(hw, hh));
  for (int row = ya; row <= yb; row++) {
    const float dy = row + 0.5f - cy;
    const float out = halfAt(hw + 0.5f, hh + 0.5f, r + 0.5f, dy);
    if (out < 0) continue;
    const int i0 = max<int>(xa, ceilf(cx - out - 0.5f)), i1 = min<int>(xb, floorf(cx + out - 0.5f));
    float mid = halfAt(hw - 0.5f, hh - 0.5f, max(0.0f, r - 0.5f), dy);
    uint32_t a = o;
    if (mid < 0) {  // a row on the top or the foot edge: level between the corners
      mid = hw - max(r, 0.5f);
      a = static_cast<uint32_t>(constrain(hh + 0.5f - fabsf(dy), 0.0f, 1.0f) * o + 0.5f);
    }
    uint32_t* line = pixel(l, 0, row);
    span(line, i0, i1, cx, mid, a, rgb, [&](int i) {
      const float k = 0.5f - outside(i + 0.5f - cx, dy, hw, hh, r);
      if (k > 0) dot(line + i, rgb, min(k, 1.0f), o);
    });
  }
}

void rrLine(lv_layer_t* l, float x, float y, float w, float h, float r, float line, uint32_t rgb, uint8_t o,
            float dash, float gap) {
  if (w <= 0 || h <= 0 || line <= 0 || !o) return;
  const float e = line / 2 + 0.5f, most = min(1.0f, line);
  int xa, ya, xb, yb;
  if (!boxOf(l, x - e, y - e, x + w + e, y + h + e, xa, ya, xb, yb)) return;
  const float hw = w / 2, hh = h / 2, cx = x + hw, cy = y + hh;
  r = constrain(r, 0.0f, min(hw, hh));
  for (int row = ya; row <= yb; row++) {
    const float dy = row + 0.5f - cy;
    const float out = halfAt(hw + e, hh + e, r + e, dy);
    if (out < 0) continue;
    const int i0 = max<int>(xa, ceilf(cx - out - 0.5f)), i1 = min<int>(xb, floorf(cx + out - 0.5f));
    float mid = halfAt(hw - e, hh - e, max(0.0f, r - e), dy);  // the hole
    uint32_t a = 0;
    if (mid < 0 && dash <= 0) {  // a row on the top or the foot line
      mid = hw - max(r, e);
      a = static_cast<uint32_t>(constrain(e - fabsf(fabsf(dy) - hh), 0.0f, most) * o + 0.5f);
    }
    uint32_t* at = pixel(l, 0, row);
    span(at, i0, i1, cx, mid, a, rgb, [&](int i) {
      const float dx = i + 0.5f - cx;
      float k = min(e - fabsf(outside(dx, dy, hw, hh, r)), most);
      if (k <= 0) return;
      if (dash > 0) {
        const float p = fmodf(along(dx, dy, hw - r, hh - r, r), dash + gap);
        const float in = p < dash ? min(p, dash - p) : -min(p - dash, dash + gap - p);
        k *= constrain(in + 0.5f, 0.0f, 1.0f);
      }
      dot(at + i, rgb, k, o);
    });
  }
}

void stroke(lv_layer_t* l, const Seg* s, int n, float w, uint32_t rgb, uint8_t o) {
  static uint8_t cover[glass::kN];  // of a row; loop task only
  n = min(n, kSegs);
  if (n <= 0 || w <= 0 || !o) return;
  const float reach = w / 2 + 0.5f, inner = max(0.0f, w / 2 - 0.5f);
  const float far2 = reach * reach, near2 = inner * inner, most = min(1.0f, w);
  float x0 = s[0].x0, x1 = x0, y0 = s[0].y0, y1 = y0;
  for (int k = 0; k < n; k++) {
    x0 = min(x0, min(s[k].x0, s[k].x1)), x1 = max(x1, max(s[k].x0, s[k].x1));
    y0 = min(y0, min(s[k].y0, s[k].y1)), y1 = max(y1, max(s[k].y0, s[k].y1));
  }
  int xa, ya, xb, yb;
  if (!boxOf(l, x0 - reach, y0 - reach, x1 + reach, y1 + reach, xa, ya, xb, yb)) return;
  for (int y = ya; y <= yb; y++) {
    const float py = y + 0.5f;
    int lo = xb + 1, hi = xa - 1;
    memset(cover + xa, 0, xb - xa + 1);
    for (int k = 0; k < n; k++) {
      const Seg& g = s[k];
      if (min(g.y0, g.y1) > py + reach || max(g.y0, g.y1) < py - reach) continue;
      const float dx = g.x1 - g.x0, dy = g.y1 - g.y0, len2 = dx * dx + dy * dy;
      float t0 = 0, t1 = 1;  // the part of it this row is near
      if (fabsf(dy) > 1e-4f) {
        const float a = (py - reach - g.y0) / dy, b = (py + reach - g.y0) / dy;
        t0 = max(t0, min(a, b)), t1 = min(t1, max(a, b));
      }
      const float ax = g.x0 + dx * t0, bx = g.x0 + dx * t1;
      const int i0 = max<int>(xa, floorf(min(ax, bx) - reach)), i1 = min<int>(xb, ceilf(max(ax, bx) + reach) - 1);
      if (i0 > i1) continue;
      lo = min(lo, i0), hi = max(hi, i1);
      const float per = len2 > 1e-6f ? 1 / len2 : 0, ry = py - g.y0;
      for (int i = i0; i <= i1; i++) {
        if (cover[i] == 255) continue;
        const float rx = i + 0.5f - g.x0;
        const float t = constrain((rx * dx + ry * dy) * per, 0.0f, 1.0f);
        const float ex = rx - t * dx, ey = ry - t * dy, d2 = ex * ex + ey * ey;
        if (d2 >= far2) continue;
        const float part = d2 <= near2 ? most : min(reach - sqrtf(d2), most);
        const uint8_t c = static_cast<uint8_t>(part * 255 + 0.5f);
        if (c > cover[i]) cover[i] = c;
      }
    }
    uint32_t* px = pixel(l, 0, y);
    for (int i = lo; i <= hi; i++) {
      const uint32_t sa = (cover[i] * o + 127) / 255;
      if (sa) px[i] = over(px[i], rgb, sa);
    }
  }
}

void path(lv_layer_t* l, const char* d, float x, float y, float k, float w, uint32_t rgb, uint8_t o) {
  static Seg segs[kSegs];  // loop task only
  int n = 0;
  float cx = 0, cy = 0, sx = 0, sy = 0;  // where it is, and where its piece began
  auto to = [&](float nx, float ny) {
    if (n < kSegs) segs[n++] = {x + cx * k, y + cy * k, x + nx * k, y + ny * k};
    cx = nx, cy = ny;
  };
  const char* p = d;
  auto gaps = [&]() {
    while (*p == ' ' || *p == ',') p++;
  };
  auto num = [&]() {
    gaps();
    char* end;
    const float v = strtof(p, &end);
    p = end != p || !*p ? end : p + 1;
    return v;
  };
  char cmd = 0;
  for (gaps(); *p; gaps()) {
    if (isalpha(static_cast<unsigned char>(*p))) cmd = *p++;
    else if (cmd == 'M') cmd = 'L';
    if (cmd == 'M') {
      cx = num();
      cy = num();
      sx = cx, sy = cy;
    } else if (cmd == 'L') {
      const float nx = num();
      const float ny = num();
      to(nx, ny);
    } else if (cmd == 'H') {
      const float nx = num();
      to(nx, cy);
    } else if (cmd == 'V') {
      const float ny = num();
      to(cx, ny);
    } else if (cmd == 'Z') {
      to(sx, sy);
      cmd = 0;
    } else if (cmd == 'Q') {
      const float qx = num();
      const float qy = num();
      const float nx = num();
      const float ny = num();
      const float fx = cx, fy = cy;
      constexpr int kSteps = 6;
      for (int i = 1; i <= kSteps; i++) {
        const float t = static_cast<float>(i) / kSteps, u = 1 - t;
        to(u * u * fx + 2 * u * t * qx + t * t * nx, u * u * fy + 2 * u * t * qy + t * t * ny);
      }
    } else if (cmd == 'A') {  // SVG's ends to a centre and two angles
      float rx = fabsf(num());
      float ry = fabsf(num());
      const float turn = num() * kRad;
      const bool large = num() != 0;
      const bool sweep = num() != 0;
      const float nx = num();
      const float ny = num();
      if (rx <= 0 || ry <= 0 || (nx == cx && ny == cy)) {
        to(nx, ny);
        continue;
      }
      const float co = cosf(turn), si = sinf(turn), hx = (cx - nx) / 2, hy = (cy - ny) / 2;
      const float ux = co * hx + si * hy, uy = co * hy - si * hx;
      const float over1 = ux * ux / (rx * rx) + uy * uy / (ry * ry);
      if (over1 > 1) rx *= sqrtf(over1), ry *= sqrtf(over1);  // too small to reach
      const float a = rx * rx * uy * uy + ry * ry * ux * ux;
      const float f = sqrtf(max(0.0f, (rx * rx * ry * ry - a) / a)) * (large == sweep ? -1 : 1);
      const float vx = f * rx * uy / ry, vy = -f * ry * ux / rx;
      const float mx = co * vx - si * vy + (cx + nx) / 2, my = si * vx + co * vy + (cy + ny) / 2;
      const float a0 = atan2f((uy - vy) / ry, (ux - vx) / rx);
      float da = atan2f((-uy - vy) / ry, (-ux - vx) / rx) - a0;
      if (!sweep && da > 0) da -= kTurn;
      if (sweep && da < 0) da += kTurn;
      // a tenth of a pixel off the curve at most
      const float step = 2 * acosf(max(0.0f, 1 - 0.1f / (max(rx, ry) * k)));
      const int m = constrain(static_cast<int>(ceilf(fabsf(da) / step)), 1, 32);
      for (int i = 1; i < m; i++) {
        const float t = a0 + da * i / m, c = rx * cosf(t), s = ry * sinf(t);
        to(mx + c * co - s * si, my + c * si + s * co);
      }
      to(nx, ny);
    } else {
      break;  // a word it has not
    }
  }
  stroke(l, segs, n, w * k, rgb, o);
}

void band(lv_layer_t* l, float r, float w, float d0, float d1, uint32_t rgb, uint8_t o) {
  const float cap = w / 2 / r / kRad;
  arcBand(l, kC, kC, r, w, d0 + cap, d1 - cap, rgb, o);
}

void wheel(lv_layer_t* l, float x, float y, float r, float w, float turn, uint32_t rgb) {
  const float head = (turn - floorf(turn)) * 360;
  arcBand(l, x, y, r, w, head - 270, head, rgb, 255);
}

void battery(lv_layer_t* l, float x, float y, float k, float percent, bool bolted, uint32_t rgb, uint32_t under) {
  const float x0 = x - 15 * k;
  rrLine(l, x0, y - 7.5f * k, 30 * k, 15 * k, 3 * k, 1.8f * k, rgb);
  pen::fill(l, x0 + 31 * k, y - 3 * k, 3 * k, 6 * k, rgb);
  pen::fill(l, x0 + 3 * k, y - 4.5f * k, 24 * k * constrain(percent, 0.0f, 100.0f) / 100, 9 * k, rgb);
  if (!bolted) return;
  for (const float off : {-2.5f, 2.5f}) bolt(l, x + off * k, y, 0.9f * k, under);
  bolt(l, x, y, 0.9f * k, rgb);
}

void segments(lv_layer_t* l, const char* t, float x, float y, float k, uint32_t rgb) {
  if (!pen::touches(l, pen::area(x, y, kSegW * k, kSegH * k))) return;
  for (const int i : {0, 1, 3, 4}) cell(l, 0x7F, kXs[i], 0, kWd, kTall, kTh, x, y, k, hue.ghost.rgb, hue.ghost.o);
  int len = strlen(t);
  if (len > 5) t += len - 5, len = 5;
  for (int i = 5 - len; i < 5; i++) {
    const char c = t[i - (5 - len)];
    if (i != 2) {
      cell(l, litOf(c), kXs[i], 0, kWd, kTall, kTh, x, y, k, rgb, 255);
    } else {  // the separator, a small h or d
      const uint8_t lit = c == 'h' ? 0x74 : c == 'd' ? 0x5E : 0;
      cell(l, lit, kXs[2], kTall * 0.38f, kSep, kTall * 0.62f, kTh * 0.7f, x, y, k, rgb, 255);
    }
  }
}

float digitsWide(int cells) { return (cells - 1) * (kWd + kCg) + kWd + kSl + 1; }

void digits(lv_layer_t* l, const char* t, int cells, float x, float y, float k, uint32_t rgb) {
  if (!pen::touches(l, pen::area(x, y, digitsWide(cells) * k, kSegH * k))) return;
  const int first = static_cast<int>(strlen(t)) - cells;
  for (int i = 0; i < cells; i++) {
    const float dx = i * (kWd + kCg);
    cell(l, 0x7F, dx, 0, kWd, kTall, kTh, x, y, k, hue.ghost.rgb, hue.ghost.o);
    if (first + i >= 0) cell(l, litOf(t[first + i]), dx, 0, kWd, kTall, kTh, x, y, k, rgb, 255);
  }
}

void glyph(lv_layer_t* l, Glyph g, float x, float y, float k, uint32_t rgb) {
  static const char* const kPaths[] = {
      "M6,1 A5,5 0 1 1 5.99,1 Z M4.2,4.2 L7.8,7.8 M7.8,4.2 L4.2,7.8",  // Error
      "M6,1.2 L11.2,10.6 H0.8 Z M6,4.6 V7.1 M6,8.8 V8.9",              // Warn
      "M6,1 A5,5 0 1 1 5.99,1 Z M6,5.4 V8.6 M6,3.5 V3.6",              // Info
  };
  if (!pen::touches(l, pen::area(x - 7 * k, y - 7 * k, 14 * k, 14 * k))) return;
  path(l, kPaths[static_cast<int>(g)], x - 6 * k, y - 6 * k, k, 1.3f, rgb);
}

// The mock's cut(): corners cut, and a tail under one foot corner.
void bubble(lv_layer_t* l, float x, float y, float w, float h, Bubble b) {
  constexpr float kZ = 1.3f, kV = 6 * kZ, kNotch = 2 * kZ, kTailW = 5 * kZ, kTailH = 4 * kZ;
  if (!pen::touches(l, pen::area(x, y, w, h + kTailH + 1))) return;
  // the foot on a whole pixel: the body and the tail meet there with no seam
  const float r = x + w, foot = roundf(y + h);
  const bool own = b == Bubble::Mine || b == Bubble::Lit;
  const uint32_t ground = own ? hue.accent : hue.ghost.rgb;
  const uint8_t o = b == Bubble::Mine ? 36 : b == Bubble::Lit ? 77 : hue.ghost.o;  // .14 and .3
  const Tint edge = own ? Tint{hue.accent, 179} : hue.edge;                        // .7
  const bool right = b != Bubble::Theirs;
  pen::Pt p[8] = {{x, y + kNotch}, {x + kNotch, y}, {r - kNotch, y}, {r, y + kNotch}};
  pen::Pt body[7] = {p[0], p[1], p[2], p[3]};
  pen::Pt tail[3];
  if (right) {
    p[4] = {r, foot + kTailH}, p[5] = {r - kTailW, foot}, p[6] = {x + kV, foot}, p[7] = {x, foot - kV};
    body[4] = {r, foot}, body[5] = p[6], body[6] = p[7];
    tail[0] = p[5], tail[1] = {r, foot}, tail[2] = p[4];
  } else {
    p[4] = {r, foot - kV}, p[5] = {r - kV, foot}, p[6] = {x + kTailW, foot}, p[7] = {x, foot + kTailH};
    body[4] = p[4], body[5] = p[5], body[6] = {x, foot};
    tail[0] = {x, foot}, tail[1] = p[6], tail[2] = p[7];
  }
  pen::poly(l, body, 7, ground, o);
  pen::poly(l, tail, 3, ground, o);
  Seg s[8];
  for (int i = 0; i < 8; i++) s[i] = {p[i].x, p[i].y, p[(i + 1) % 8].x, p[(i + 1) % 8].y};
  stroke(l, s, 8, kZ, edge.rgb, edge.o);
}

// look.rs's colour by the state's name; one it has not is the text's
uint32_t tone(const cqlink::Row& r) {
  static constexpr struct {
    const char* word;
    uint32_t Hue::*rgb;
  } kTones[] = {{"waiting", &Hue::amber}, {"needs-input", &Hue::amber}, {"busy", &Hue::busy},  {"running", &Hue::running},
                {"idle", &Hue::grey},     {"queued", &Hue::queued},     {"cutoff", &Hue::red}, {"recent", &Hue::faint}};
  for (const auto& t : kTones) {
    if (!strcasecmp(r.status, t.word)) return hue.*t.rgb;
  }
  return hue.text;
}

// window_tone() in native/overlay/src/model.rs, made worse by paced() in its card.rs
uint32_t barTone(const cqlink::Usage& u, const cqlink::UsageWindow& w) {
  if (u.old) return hue.faint;
  const pace::Level level = pace::tone(u, w, g.m.utcMs);
  return level == pace::Level::Critical ? hue.red : level == pace::Level::Warning ? hue.near : hue.accent;
}

namespace {

// the PC's table (chatq-core's provider.rs)
struct Provider {
  const char *provider, *letters, *name;
};
const Provider* providerOf(const cqlink::Usage& u) {
  static const Provider kAll[] = {{"claude", "Cl", "Claude"},
                                  {"copilot", "Cp", "Copilot"},
                                  {"codex", "Cx", "Codex"},
                                  {"antigravity", "Ag", "Antigravity"},
                                  {"copilotcli", "Co", "Copilot CLI"}};
  for (const Provider& p : kAll) {
    if (!strcasecmp(u.provider, p.provider)) return &p;
  }
  return nullptr;
}

}  // namespace

const char* letter(const cqlink::Usage& u) {
  if (const Provider* p = providerOf(u)) return p->letters;
  static char two[3];
  strlcpy(two, u.provider, sizeof(two));
  return two;
}

void fullName(const cqlink::Usage& u, char* out, size_t cap) {
  if (const Provider* p = providerOf(u)) {
    strlcpy(out, p->name, cap);
    return;
  }
  strlcpy(out, u.provider, cap);
  if (*out >= 'a' && *out <= 'z') *out -= 32;
}

}  // namespace panel
}  // namespace hud
