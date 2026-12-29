// The banners for a chat that starts, finishes or is archived: Character view's
// own, frame for frame (native/overlay/src/banner.rs, whose units are pixels
// here). Only the title's lines are narrower, by the glass.
#include <math.h>

#include "hud_in.h"

namespace hud {

namespace {

using pen::Al;
using pen::Pt;

struct Look {
  const char* kind;
  const char* label;
  float letters;  // the label's letters in the capture, which time it
  bool cross;
  Pt shard[4];
  float badgeX, labelX, labelY, titleX, titleY;  // the tops of its letters
  const lv_font_t* font;
  int titleW;
  uint32_t ink, block, title;
  uint32_t gold, pale, deep, side, rim;
  int out, end;
  const char* mood;
};
constexpr Look kLooks[] = {
    {"new", "NEW QUEST", 7, false, {{68, 31}, {99, 53}, {99, 124}, {68, 102}}, 121, 153, 46, 121, 83, &font_quest, 300,
     0xE6CC7C, 0xDEB93E, 0xFFFFFF, 0xD1A43F, 0xD8AD4C, 0x9C7016, 0xAE8431, 0xF4DA8E, 167, 182, "ready"},
    {"done", "QUEST COMPLETE", 12, false, {{69, 32}, {110, 61}, {110, 153}, {69, 124}}, 131, 163, 47, 129, 92, &font_done,
     292, 0x7AEEA2, 0x5FE08C, 0x7AEEA2, 0xD1A43F, 0xD8AD4C, 0x9C7016, 0xAE8431, 0xF4DA8E, 224, 237, "pleased"},
    {"failed", "QUEST FAILED", 7, true, {{68, 31}, {99, 53}, {99, 124}, {68, 102}}, 121, 153, 46, 121, 83, &font_quest,
     300, 0xEC6A7C, 0xE04A5C, 0xE86274, 0xDC3E4E, 0xE85566, 0x8C1826, 0xA82A38, 0xF59AA4, 156, 172, "sad"},
};
constexpr uint32_t kRed = 0xA23A49, kRedBar = 0xDC4560, kDark = 0x0A0604, kShieldIn = 0x140200, kShade = 0x00000C;
constexpr float kX = -8, kY = 216;  // where its own origin is
constexpr float kNumsX = 35, kNumsY = 12, kNumsPitch = 5.5f, kHeadX = 60, kHeadY = 13;
constexpr float kBadge = 22, kBadgeY = 41, kLine = 45;
constexpr int kHeld = 44;
constexpr float kCaps = 0.7f;  // a capital of the PC's face, to its size
const lv_area_t kArea = {14, 222, 444, 390};

const Look* g_look = nullptr;
uint32_t g_from = 0;
uint32_t g_waitsAt = 0;  // since when a page or the dark glass holds it up; 0: it runs
bool g_still = false;    // the animations are off: its hold alone, for as long
int g_step = -1;
char g_head[32];
char g_nums[4][8];
char g_title[cqlink::textSize(cqlink::kTitleChars)];
char g_lines[320];
uint16_t g_at[2];
int g_rows = 0;

// ---- the frames

struct Fly {
  float dx, dy, k, a;  // a 0: unseen
};
constexpr Fly kNone = {0, 0, 1, 0}, kSeat = {0, 0, 1, 1};

struct Frame {
  int nums = 0;
  float numsA = 0;
  float typed = 0, bar = 0;
  bool rbox = false;
  float shell = 0;
  Fly plate = kNone, disc = kNone, hub = kNone, face = kNone;
  bool trail = false, seated = false;
  float shard = 0;
  float plus = 0, plusK = 0, shield = 0, halo = 0;
  float badge = 0, badgeK = 0;
  bool inset = false;
  float fill = 0, glow = 0;
  float label = 0, letters = 0;
  float from = 0, to = 0, block = 0;
  float title = 0;
};

void blocked(Frame& f, const float b[3]) { f.from = b[0], f.to = b[1], f.block = b[2]; }

Frame frameNew(int k) {
  Frame f;
  if (k <= 2) return f;
  if (k == 3) {
    f.label = f.title = 0.85f;
    f.letters = 7;
    return f;
  }
  f.numsA = 1;
  if (k <= 8) {
    static constexpr uint8_t kNums[5] = {1, 2, 3, 4, 4};
    static constexpr float kTyped[5] = {0, 0, 0, .1f, .2f}, kBar[5] = {0, 0, .25f, .25f, .25f};
    const int i = k - 4;
    f.nums = kNums[i], f.typed = kTyped[i], f.bar = kBar[i];
    return f;
  }
  f.nums = 4;
  f.typed = 1;
  f.rbox = true;
  f.shard = 1;
  if (k <= 12) {
    static constexpr float kTyped[4] = {.3f, .45f, .6f, .7f};
    f.typed = kTyped[k - 9];
    f.bar = .25f;
    f.shell = .55f;
    return f;
  }
  if (k <= 21) {
    static constexpr Fly kPlate[9] = {{-20, 10, 1, 1}, {-13, 7, 1, 1}, {-10, 5, 1, 1}, {-7, 3, 1, 1}, {-3, 1, 1, 1},
                                      kSeat,           kSeat,          kSeat,          kSeat};
    static constexpr Fly kDisc[9] = {kNone, kNone, kNone, {-22, 10, 1, 1}, {-12, 5, 1, 1}, kSeat, kSeat, kSeat, kSeat};
    static constexpr Fly kHub[9] = {kNone, kNone, kNone, kNone, kNone, {-25, 9, 1, 1}, {-16, 9, 1, 1}, kSeat, kSeat};
    static constexpr Fly kFace[3] = {{-34, 14, 1.1f, 1}, {-22, 8, 1.05f, 1}, {-8, 1, 1, .55f}};
    static constexpr float kPlus[4][3] = {{.35f, 1.9f, 0}, {1, 1.9f, 1}, {1, 1.4f, .8f}, {1, 1.15f, .6f}};
    const int i = k - 13;
    f.shell = .7f;
    f.plate = kPlate[i], f.disc = kDisc[i], f.hub = kHub[i];
    f.trail = k == 16 || k == 17;
    if (k >= 19) f.face = kFace[k - 19];
    if (k >= 18) f.plus = kPlus[k - 18][0], f.plusK = kPlus[k - 18][1], f.halo = kPlus[k - 18][2];
    return f;
  }
  f.plate = f.disc = f.hub = f.face = kSeat;
  f.seated = true;
  f.plus = f.plusK = f.shield = 1;
  if (k <= 27) {
    static constexpr float kShield[6] = {0, 0, .5f, .8f, 1, 1}, kHalo[6] = {.6f, .6f, .6f, .5f, .4f, .25f};
    f.shield = kShield[k - 22];
    f.halo = kHalo[k - 22];
    return f;
  }
  f.letters = 7;
  if (k <= 35) {
    static constexpr float kLetters[8] = {1, 2, 3, 5, 7, 7, 7, 7};
    static constexpr float kBlock[8][3] = {{},           {},           {0, 3, .85f},        {0, 3, .85f},
                                           {2, 5, .85f}, {6, 9, .85f}, {9.5f, 11.5f, .85f}, {}};
    f.label = 1;
    f.letters = kLetters[k - 28];
    blocked(f, kBlock[k - 28]);
    return f;
  }
  if (k == 36) {
    f.label = .45f;
    return f;
  }
  f.label = .95f;
  f.title = k <= 38 ? 0 : k >= 40 && k <= 43 ? .55f : 1;
  const int j = k - 167;
  if (j < 0) return f;
  if (j <= 2) {
    f.title = j == 1 ? 1 : .6f;
  } else if (j <= 6) {
    static constexpr float kLabel[4] = {.55f, .8f, .8f, .8f}, kLetters[4] = {7, 7, 5, 1};
    static constexpr float kBlock[4][3] = {{10.5f, 12, .4f}, {8, 10.5f, .8f}, {5, 7.5f, .9f}, {1, 3, .85f}};
    f.title = 0;
    f.label = kLabel[j - 3];
    f.letters = kLetters[j - 3];
    blocked(f, kBlock[j - 3]);
  } else if (j <= 14) {
    static constexpr float kFade[8] = {.4f, .3f, .15f}, kTyped[8] = {1, 1, .8f, .6f, .45f, .3f, .2f, .1f};
    static constexpr float kBar[8] = {0, .05f, .25f, .25f, .25f, .25f, .25f, .25f}, kNums[8] = {1, 1, 1, 1, 0, 0, .3f, 0};
    const int i = j - 7;
    f.plus = i < 2 ? kFade[i] : 0;
    f.shield = kFade[i];
    f.typed = kTyped[i], f.bar = kBar[i], f.numsA = kNums[i];
    f.rbox = i < 4 || i > 6;
    f.shard = i == 7 ? .6f : 1;
    f.label = f.title = 0;
  } else {
    f = Frame();
  }
  return f;
}

Frame frameFailed(int k) {
  if (k >= 156) return frameNew(167 + k - 156);
  Frame f = frameNew(min(k, kHeld));
  f.halo = 0;
  if (k >= 18 && k <= 27) {
    f.plus = k >= 22;
    f.plusK = k <= 23 ? 1.9f : k == 24 ? 1.3f : .6f;
    f.shield = 0;
  } else if (k >= 28 && k <= 35) {
    // the capture's "JOB FAILED" in NEW QUEST's seven letters
    static constexpr float kLetters[8] = {1, 2, 3, 6, 9, 10, 10, 10};
    static constexpr float kBlock[8][3] = {{},           {},            {0, 3, .85f},       {0, 3, .85f},
                                           {4, 8, .85f}, {7, 10, .85f}, {10.5f, 13, .85f}, {}};
    f.letters = kLetters[k - 28] * .7f;
    blocked(f, kBlock[k - 28]);
    f.from *= .7f, f.to *= .7f;
  }
  return f;
}

Frame frameDone(int k) {
  auto bare = [](Frame f) {
    f.plus = f.plusK = f.shield = f.halo = 0;
    return f;
  };
  if (k == 3) {
    Frame f = frameNew(3);
    f.letters = 12;
    return f;
  }
  if (k <= 20) return bare(frameNew(k));
  if (k <= 26) {
    static constexpr float kBadges[6][2] = {{.6f, 1.6f}, {1, 1.6f}, {1, 1.2f}, {1, .95f}, {1, 1}, {1, 1}};
    Frame f = bare(frameNew(k));
    f.badge = kBadges[k - 21][0], f.badgeK = kBadges[k - 21][1];
    return f;
  }
  Frame f = bare(frameNew(kHeld));
  f.badge = f.badgeK = f.fill = 1;
  f.inset = true;
  f.letters = 12;
  f.glow = k <= 34 ? .5f : k <= 38 ? (39 - k) * .1f : 0;
  if (k <= 38) {
    f.title = f.label = 0;
    if (k >= 28 && k <= 35) {
      static constexpr float kLetters[8] = {1, 2, 3, 5, 7, 10, 12, 12};
      static constexpr float kBlock[8][3] = {{},           {},                {0, 3, .85f},   {3, 5, .85f},
                                             {5, 8, .85f}, {10, 12.5f, .85f}, {12, 14, .85f}, {}};
      f.label = 1;
      f.letters = kLetters[k - 28];
      blocked(f, kBlock[k - 28]);
    } else if (k >= 37) {
      f.label = .5f;
    }
    return f;
  }
  if (k >= 40 && k <= 43) f.title = .55f;
  if (k == 222) f.fill = 0;
  const int j = k - 224;
  if (j < 0 || j == 1) return f;
  if (!j) {
    f.title = .6f;
    return f;
  }
  if (j >= 11) {
    Frame last;
    last.rbox = j <= 12;
    return last;
  }
  f.label = f.title = f.badge = 0;
  switch (j) {
    case 2: f.label = f.badge = f.fill = .3f; break;
    case 3: f.label = .35f, f.badge = .3f, f.fill = 0, f.bar = .1f; break;
    case 4: f.label = .55f, f.letters = 7, f.typed = .85f, f.bar = .25f; break;
    case 5: f.from = 0, f.to = 2, f.block = 1, f.typed = .55f, f.bar = .25f; break;
    default: {
      static constexpr float kTyped[5] = {.35f, .2f, .1f, .05f, .03f}, kBar[5] = {.25f, .25f, .2f, .1f, .05f};
      static constexpr float kNums[5] = {1, 1, 0, .3f, 0}, kShard[5] = {1, 1, .5f, .3f, 0};
      f.typed = kTyped[j - 6], f.bar = kBar[j - 6], f.numsA = kNums[j - 6], f.shard = kShard[j - 6];
    }
  }
  return f;
}

Frame frame(int k) {
  if (k >= g_look->end) return Frame();
  return g_look->cross ? frameFailed(k) : g_look->letters > 7 ? frameDone(k) : frameNew(k);
}

// ---- the parts

uint8_t op(float a) { return lroundf(255 * constrain(a, 0.0f, 1.0f)); }

// The shard seen turned: flat points, 28 by 64, on its quad.
constexpr float kFlatW = 28, kFlatH = 64, kFaceW = kFlatW * .89f;
struct Quad {
  Pt c[4];
  Pt at(float x, float y) const {
    const float u = x / kFlatW, v = y / kFlatH;
    const Pt a = {pen::mix(c[0].x, c[1].x, u), pen::mix(c[0].y, c[1].y, u)};
    const Pt b = {pen::mix(c[3].x, c[2].x, u), pen::mix(c[3].y, c[2].y, u)};
    return {pen::mix(a.x, b.x, v), pen::mix(a.y, b.y, v)};
  }
  Quad flown(const Fly& f) const {
    const Pt m = at(kFlatW / 2, kFlatH / 2);
    Quad q;
    for (int i = 0; i < 4; i++) q.c[i] = {m.x + (c[i].x - m.x) * f.k + f.dx, m.y + (c[i].y - m.y) * f.k + f.dy};
    return q;
  }
};

constexpr int kRound = 20;
constexpr float kDiscX = 11.7f, kDiscY = 40;

void shape(lv_layer_t* l, const Quad& q, const Pt* flat, int n, uint32_t rgb, float a, uint32_t edge, float ea) {
  Pt p[kRound];
  for (int i = 0; i < n; i++) p[i] = q.at(flat[i].x, flat[i].y);
  if (a > 0) pen::poly(l, p, n, rgb, op(a));
  if (ea > 0) pen::loop(l, p, n, 1, edge, op(ea));
}

void round(lv_layer_t* l, const Quad& q, float r, uint32_t rgb, float a, uint32_t edge, float ea) {
  Pt p[kRound];
  for (int i = 0; i < kRound; i++) {
    const float t = i * 2 * static_cast<float>(M_PI) / kRound;
    p[i] = {kDiscX + r * cosf(t), kDiscY + r * sinf(t)};
  }
  shape(l, q, p, kRound, rgb, a, edge, ea);
}

void drawDisc(lv_layer_t* l, const Quad& q, float a) {
  round(l, q, 11, g_look->pale, a, g_look->deep, a);
  round(l, q, 4.2f, 0, 0, g_look->deep, .4f * a);
  round(l, q, 2.8f, g_look->deep, a, 0, 0);
}

uint32_t over(uint32_t a, uint32_t b, float k) {
  uint32_t out = 0;
  for (int i = 0; i < 24; i += 8) out |= static_cast<uint32_t>(lroundf(pen::mix(a >> i & 255, b >> i & 255, k))) << i;
  return out;
}

void drawShard(lv_layer_t* l, const Frame& f) {
  static constexpr Pt kBody[6] = {{5, 0}, {28, 0}, {28, 60}, {23, 64}, {0, 64}, {0, 5}};
  static constexpr Pt kFace[6] = {{5, 0}, {kFaceW, 0}, {kFaceW, 60 + 4 * (28 - kFaceW) / 5}, {23, 64}, {0, 64}, {0, 5}};
  static constexpr Pt kRecess[4] = {{2.5f, 16}, {kFaceW - 2.5f, 16}, {kFaceW - 2.5f, 61.5f}, {2.5f, 61.5f}};
  Quad q;
  for (int i = 0; i < 4; i++) q.c[i] = {kX + g_look->shard[i].x, kY + g_look->shard[i].y};
  const float s = f.shard;
  if (s <= 0) return;
  if (!f.seated && f.shell > 0) {
    shape(l, q, kBody, 6, kDark, .2f * f.shell * s, g_look->gold, .6f * f.shell * s);
    pen::line(l, q.at(kFaceW, 0), q.at(kFaceW, kFlatH), 1, g_look->rim, op(.3f * f.shell * s));
  }
  if (f.seated) {
    shape(l, q, kBody, 6, g_look->side, s, g_look->rim, .6f * s);
    shape(l, q, kFace, 6, g_look->gold, s, g_look->rim, .9f * s);
    shape(l, q, kRecess, 4, over(g_look->gold, g_look->deep, .25f), s, 0, 0);
  }
  if (f.disc.a > 0) {
    if (f.trail) drawDisc(l, q.flown({f.disc.dx * 1.6f, f.disc.dy * 1.4f, 1, 1}), .3f * s);
    drawDisc(l, q.flown(f.disc), s);
  }
  if (f.hub.a > 0) round(l, q.flown(f.hub), 1.5f, g_look->pale, s, 0, 0);
  if (f.plate.a > 0) {
    // its bottom steps down to a tab at its right: two boxes, one outline
    constexpr float r = kFaceW - 2.5f;
    static constexpr Pt kTop[4] = {{2.5f, 2.5f}, {r, 2.5f}, {r, 18.5f}, {2.5f, 18.5f}};
    static constexpr Pt kTab[4] = {{15.4f, 17.5f}, {r, 17.5f}, {r, 25.6f}, {15.4f, 25.6f}};
    static constexpr Pt kAll[6] = {{2.5f, 2.5f}, {r, 2.5f}, {r, 25.6f}, {15.4f, 25.6f}, {15.4f, 18.5f}, {2.5f, 18.5f}};
    const Quad at = q.flown(f.plate);
    shape(l, at, kTop, 4, g_look->pale, s, 0, 0);
    shape(l, at, kTab, 4, g_look->pale, s, 0, 0);
    shape(l, at, kAll, 6, 0, 0, g_look->rim, .8f * s);
  }
  if (!f.seated && f.face.a > 0) {
    shape(l, q.flown(f.face), kFace, 6, g_look->gold, f.face.a * s, g_look->rim, f.face.a * s);
  }
}

// a square, its bottom left corner cut
int shield(Pt p[5], float x, float y, float size) {
  const float k = size / kBadge;
  static constexpr Pt kAt[5] = {{0, 0}, {22, 0}, {22, 22}, {6.5f, 22}, {0, 15.5f}};
  for (int i = 0; i < 5; i++) p[i] = {x + kAt[i].x * k, y + kAt[i].y * k};
  return 5;
}

void plus(lv_layer_t* l, Pt c, float len, float w, uint32_t rgb, uint8_t o) {
  pen::fill(l, c.x - len / 2, c.y - w / 2, len, w, rgb, o);
  // its two arms do not lie over one another
  pen::fill(l, c.x - w / 2, c.y - len / 2, w, (len - w) / 2, rgb, o);
  pen::fill(l, c.x - w / 2, c.y + w / 2, w, (len - w) / 2, rgb, o);
}

void drawBadge(lv_layer_t* l, const Frame& f) {
  const Pt c = {kX + g_look->badgeX + kBadge / 2, kY + kBadgeY + kBadge / 2};
  const uint32_t ink = g_look->ink;
  Pt p[5];
  if (f.halo > 0) {
    pen::fill(l, c.x - 23, c.y - 5, 46, 10, 0xD1A43F, op(.14f * f.halo));
    plus(l, c, 30, 7, 0xD1A43F, op(.22f * f.halo));
  }
  if (f.shield > 0) {
    shield(p, c.x - 11, c.y - 11, kBadge);
    pen::poly(l, p, 5, kShieldIn, op(.9f * f.shield * f.shield));
    pen::loop(l, p, 5, 1.3f, ink, op(f.shield));
  }
  if (f.plus > 0 && g_look->cross) {
    const float w = 2.6f * max(f.plusK, 1.0f), h = 6 * f.plusK - w * .35f;
    pen::line(l, {c.x - h, c.y - h}, {c.x + h, c.y + h}, w, ink, op(f.plus));
    pen::line(l, {c.x + h, c.y - h}, {c.x - h, c.y + h}, w, ink, op(f.plus));
  } else if (f.plus > 0) {
    plus(l, c, 13 * f.plusK, 3.6f * (1 + .45f * (f.plusK - 1)), ink, op(f.plus));
  }
  if (f.glow > 0) {
    constexpr float s = 1.7f * kBadge;
    pen::poly(l, p, shield(p, c.x - s / 2, c.y - s / 2, s), ink, op(.3f * f.glow));
  }
  if (f.badge <= 0) return;
  const float s = kBadge * f.badgeK, x = c.x - s / 2, y = c.y - s / 2;
  shield(p, x, y, s);
  if (!f.inset) return pen::poly(l, p, 5, ink, op(f.badge));
  pen::loop(l, p, 5, 1.5f, ink, op(f.badge));
  if (f.fill > 0) pen::poly(l, p, shield(p, x + 3.5f, y + 3.5f, s - 7), ink, op(min(f.fill, f.badge)));
}

// the first `share` of a text's letters, all of them ASCII
const char* first(const char* s, float share, char* out, size_t cap) {
  strlcpy(out, s, min(cap, static_cast<size_t>(lroundf(strlen(s) * constrain(share, 0.0f, 1.0f))) + 1));
  return out;
}

// the header's letters stand 1.8 apart
float headWide(const char* s) { return pen::width(&font_head, s) + 1.8f * strlen(s); }

void drawHead(lv_layer_t* l, const Frame& f) {
  if (f.numsA > 0) {
    for (int i = 0; i < f.nums; i++) {
      pen::text(l, g_nums[i], &font_nums, kX + kNumsX, kY + kNumsY + i * kNumsPitch + 3.5f, kRed, Al::Left, op(f.numsA));
    }
  }
  if (f.rbox) {
    const float x = kX + 32, y = kY + 41;
    const Pt b[4] = {{x, y}, {x + 20, y}, {x + 20, y + 21}, {x, y + 21}};
    pen::loop(l, b, 4, 1.5f, kRed, op(.9f));
    static const char* const kGlyphs[3] = {"\xC3\x98OO", "\xC3\x98OO", "TNNNN"};
    for (int i = 0; i < 3; i++) {
      pen::text(l, kGlyphs[i], &font_nums, x + 4, y + 4 + 4.6f * i + 3.5f, kRed, Al::Left, op(.8f));
    }
  }
  char s[sizeof(g_head)];
  first(g_head, f.typed, s, sizeof(s));
  float x = kX + kHeadX;
  for (const char* p = s; *p; p++) {
    const char one[2] = {*p, 0};
    pen::text(l, one, &font_head, x, kY + kHeadY + 6.3f, kRed);
    x += headWide(one);
  }
  if (f.bar > 0) {
    const float w = headWide(g_head) * max(min(f.bar, 1 - f.typed + .05f), .04f);
    pen::fill(l, kX + kHeadX + headWide(s), kY + kHeadY - .5f, w, 7, kRedBar);
  }
}

// a text over its haze and the dark ring that keeps it readable; `s` is kept
void hazed(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t ink, float a, float glow) {
  // the PC's four rings in two: the outer ones are fainter than a step of `o`
  static constexpr float kHaze[2][2] = {{3, .053f}, {7, .043f}};
  for (int k = 0; k < 2; k++) {
    for (int i = 0; i < 8; i++) {
      const float t = (i + k * .5f) * static_cast<float>(M_PI) / 4;
      pen::text(l, s, f, x + kHaze[k][0] * cosf(t), y + kHaze[k][0] * sinf(t), ink, Al::Left, op(kHaze[k][1] * glow * a));
    }
  }
  static constexpr int8_t kRing[4][2] = {{-1, 0}, {1, 0}, {0, -1}, {0, 1}};
  for (const auto& d : kRing) pen::text(l, s, f, x + d[0], y + d[1], kShade, Al::Left, op(.8f * a));
  pen::text(l, s, f, x, y, ink, Al::Left, op(a));
}

void drawWords(lv_layer_t* l, const Frame& f) {
  const float x = kX + g_look->labelX, y = kY + g_look->labelY;
  if (f.label > 0 && f.letters > 0) {
    static char s[24];  // kept until the layer is drawn: the letters do not change within a frame
    hazed(l, first(g_look->label, f.letters / g_look->letters, s, sizeof(s)), &font_l, x, y + 20 * kCaps, g_look->ink,
          f.label, .35f);
  }
  if (f.block > 0) {
    const float all = pen::width(&font_l, g_look->label), a = f.from / g_look->letters, b = f.to / g_look->letters;
    pen::fill(l, x + a * all, y - 2, (b - a) * all, 18, g_look->block, op(f.block));
  }
  if (f.title <= 0) return;
  const float caps = (g_look->font == &font_done ? 33 : 29) * kCaps;
  for (int i = 0; i < g_rows; i++) {
    hazed(l, g_lines + g_at[i], g_look->font, kX + g_look->titleX, kY + g_look->titleY + caps + i * kLine, g_look->title,
          f.title, .25f);
  }
}

// address(): the same chat, the same numbers
void address(const char* key) {
  uint64_t h = 0xcbf29ce484222325ull;
  for (const char* p = key; *p; p++) h = (h ^ static_cast<uint8_t>(*p)) * 0x100000001b3ull;
  snprintf(g_head, sizeof(g_head), "CONNECTION %u.%u.%u", static_cast<unsigned>(1 + h % 254),
           static_cast<unsigned>((h >> 8) % 256), static_cast<unsigned>((h >> 16) % 256));
  for (int i = 0; i < 4; i++) {
    snprintf(g_nums[i], sizeof(g_nums[i]), "%06u", static_cast<unsigned>((h >> (24 + 8 * i)) % 1000000));
  }
}

}  // namespace

void bannerStart(const char* kind, const char* key, const char* title) {
  for (const Look& k : kLooks) {
    if (strcmp(k.kind, kind)) continue;
    g_look = &k;
    g_from = g.ms;
    g_waitsAt = 0;
    g_still = !g.anim;
    g_step = g_still ? kHeld : 0;
    address(key);
    strlcpy(g_title, title, sizeof(g_title));
    for (char* p = g_title; *p; p++) *p = toupper(*p);
    g_rows = pen::wrap(k.font, g_title, k.titleW, 2, g_lines, sizeof(g_lines), g_at);
    glass::dirty(glass::Base);  // the chats leave
    return;
  }
}

bool bannerOn() { return g_look && !g_waitsAt; }
bool bannerHeld() { return g_look && g_waitsAt; }
const char* bannerMood() { return g_look->mood; }

void bannerStop() {
  if (!g_look) return;
  g_look = nullptr;
  g_waitsAt = 0;
  glass::dirty(glass::Base);
}

// banner_hold() and banner_resume() in native/overlay/src/app/stage.rs: it stops
// where it is, and goes on from there.
void bannerHold(bool hold) {
  if (!g_look || hold == (g_waitsAt != 0)) return;
  if (hold) {
    g_waitsAt = max<uint32_t>(g.ms, 1);
  } else {
    g_from += g.ms - g_waitsAt;
    g_waitsAt = 0;
  }
  glass::dirty(glass::Base);
}

void bannerTick() {
  if (!bannerOn()) return;
  const int step = static_cast<int>((g.ms - g_from) * 30 / 1000), was = g_step;
  if (step >= g_look->end) return bannerStop();
  if (g_still || step == was) return;
  g_step = step;
  // between coming and leaving nothing in it moves; the done one's shield
  // loses its inset two frames before it leaves
  if (was < kHeld || step >= g_look->out - 2) glass::dirty(glass::Base, kArea);
}

void drawBanner(lv_layer_t* l) {
  if (!pen::touches(l, kArea)) return;
  const Frame f = frame(g_step);
  drawHead(l, f);
  drawShard(l, f);
  drawBadge(l, f);
  drawWords(l, f);
}

}  // namespace hud
