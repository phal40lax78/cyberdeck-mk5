// An alert as it is drawn, in both firmwares: its words, its icon, and the part of its
// box that is lit.
#pragma once

#include <math.h>

#include "hud_in.h"

namespace hud {

constexpr uint32_t kBoxTrack = 0x3A2C10;

struct Shown {
  char head[32];
  char text[cqlink::textSize(cqlink::kReloadChars)];
  char icon;  // '!', 'r' round again, 'p' a lock, '?', 'm' a chip, 's' a pulse
  uint32_t rgb;   // the box's and its figure's
  uint32_t mark;  // the icon's
  float lit;      // how much of the box is lit, the last part up to its top: 0 to 1
  char fig[8];    // over the box
};

void describe(const kit::Alert& a, Shown& s);

// An alert's icon, `on` putting a point of it, in pixels from its box's middle, on
// the layer; `w` its lines' width.
template <typename On>
void icon(lv_layer_t* l, char which, On on, float w, uint32_t rgb) {
  auto go = [&](float x0, float y0, float x1, float y1) { pen::line(l, on(x0, y0), on(x1, y1), w, rgb); };
  auto block = [&](float x, float y, float wide, float high) {
    const pen::Pt p[4] = {on(x, y), on(x + wide, y), on(x + wide, y + high), on(x, y + high)};
    pen::poly(l, p, 4, rgb);
  };
  if (which == 'p') {  // a lock
    block(-8, -2, 16, 12);
    go(-5, -2, -5, -8);
    go(-5, -8, 0, -11);
    go(0, -11, 5, -8);
    go(5, -8, 5, -2);
  } else if (which == '?') {
    static const pen::Pt kMark[] = {{-6, -6}, {-3, -10}, {3, -10}, {6, -6}, {5, -3}, {0, 1}, {0, 4}};
    for (int q = 1; q < 7; q++) go(kMark[q - 1].x, kMark[q - 1].y, kMark[q].x, kMark[q].y);
    block(-1.5f, 8, 3, 3);
  } else if (which == 'm' || which == 's') {
    // Character view's box_icon: 12 units, two points a line
    static const pen::Pt kChip[] = {{3, 3}, {9, 3},  {9, 3}, {9, 9},  {9, 9}, {3, 9},  {3, 9}, {3, 3},
                                    {5, 1}, {5, 3},  {7, 1}, {7, 3},  {5, 9}, {5, 11}, {7, 9}, {7, 11},
                                    {1, 5}, {3, 5},  {1, 7}, {3, 7},  {9, 5}, {11, 5}, {9, 7}, {11, 7}};
    static const pen::Pt kPulse[] = {{1, 6}, {4, 6},     {4, 6}, {5.5f, 2.5f},   {5.5f, 2.5f}, {7, 9.5f},
                                     {7, 9.5f}, {8.5f, 6}, {8.5f, 6}, {11, 6}};
    const pen::Pt* at = which == 'm' ? kChip : kPulse;
    const int count = which == 'm' ? 24 : 10;
    auto of = [](float u) { return (u - 6) * 2.1f; };
    for (int q = 0; q < count; q += 2) go(of(at[q].x), of(at[q].y), of(at[q + 1].x), of(at[q + 1].y));
  } else if (which == '!') {
    // the PC's attention() in native/overlay/src/card.rs: a triangle, thicker at its
    // corners; by the gauge it is 11 pixels wide, so one line and a bar
    static const pen::Pt kTri[3] = {{0, -13}, {15, 12.3f}, {-15, 12.3f}};
    const bool fine = w > 1.5f;
    for (int q = 0; q < 3; q++) {
      const pen::Pt &a = kTri[q], &b = kTri[(q + 1) % 3];
      pen::line(l, on(a.x, a.y), on(b.x, b.y), w * (fine ? 0.75f : 1.2f), rgb);
      if (!fine) continue;
      const float dx = (b.x - a.x) * 0.26f, dy = (b.y - a.y) * 0.26f;
      pen::line(l, on(a.x, a.y), on(a.x + dx, a.y + dy), w * 1.4f, rgb);
      pen::line(l, on(b.x, b.y), on(b.x - dx, b.y - dy), w * 1.4f, rgb);
    }
    if (fine) {
      block(-1.4f, -4, 2.8f, 8);
      block(-1.4f, 6, 2.8f, 2.8f);
    } else {
      block(-2, -3, 4, 10);
    }
  } else {  // Character view's: a circle's part and its arrow
    auto of = [](float u) { return (u - 6) * 2.1f; };
    const float to = atan2f(-2.7f, 2.6f) + 2 * static_cast<float>(M_PI);
    float wasX = of(10), wasY = 0;
    for (int q = 1; q <= 14; q++) {
      const float a = to * q / 14, x = 4 * 2.1f * cosf(a), y = 4 * 2.1f * sinf(a);
      go(wasX, wasY, x, y);
      wasX = x;
      wasY = y;
    }
    go(of(9.2f), of(1), of(9.2f), of(3.4f));
    go(of(9.2f), of(3.4f), of(6.8f), of(3.4f));
  }
}

// The edge of a box with two corners cut, about the middle, from turn `u0` to `u1`, 0
// the top and clockwise, its corners between among the points; how many.
int edgeOf(const pen::Pt box[6], float u0, float u1, pen::Pt out[8]);

}  // namespace hud
