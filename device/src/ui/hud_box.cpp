// Character view's speech box: say(), say_laid() and what they call in
// native/overlay/src/hud.rs, at kU of its size. Every length here is that file's
// own times kU. What differs is what the round glass takes: the words wrap
// sooner, a long reply wraps too, and a box too tall for it scrolls.
#include <math.h>

#include "../link/mem.h"
#include "hud_in.h"

namespace hud {

namespace {

using pen::Al;

constexpr float kU = 23 / 29.0f;  // font_l to the PC's LINE_FONT
constexpr float kPitchY = 36 * kU, kNameGap = 13 * kU;                      // LINE_PITCH, LINE_GAP
constexpr float kPadL = 13 * kU, kPadT = 30 * kU, kPadR = 19 * kU, kPadB = 17 * kU;  // PAD
constexpr float kFeather = 9 * kU;
constexpr float kRowsGap = 4 * kU;
constexpr int kRowH = 25, kRowLine = 23;  // ROW_H; a wrapped reply's next line
// Between two replies, for a finger and not a mouse: 3 on the PC (ROW_PITCH). A few
// stand well apart, more only where there is room.
constexpr int kRowGap = 3, kRowGapFew = 12, kRowGapMost = 18, kFew = 4;
constexpr float kRowText = 21 * kU, kRowPad = 43 * kU, kRowCut = 12 * kU;
constexpr float kTagH = 32 * kU, kTagGap = 57 * kU, kTagCut = 12 * kU, kTagL = 18 * kU, kTagR = 9 * kU;
constexpr float kReach = 47 * kU;  // the key badge's left
constexpr float kTimerW = 398 * kU, kTimerH = 8, kTimerGap = 16 * kU;
constexpr int kTagMost = 96;

// look.rs's hud* tokens
constexpr uint32_t kGold = 0xFFD740, kOnGold = 0x200000, kEdge = 0x2A0404, kBloom = 0xFF3A1C, kTag = 0xFF5A4F;
constexpr uint32_t kTimerEdge = 0xD24E54, kTimerRing = 0xA51E23;

// LINE_SEQ: the name's x, its strength, its bloom
constexpr float kLineSeq[][3] = {{-11, .35f, 0}, {-10, .7f, .2f}, {-9, 1, .5f}, {-7, 1, 1},   {-6, 1, 1},
                                 {-4, 1, .9f},   {-2, 1, .6f},    {0, 1, .45f}, {0, 1, .35f}};
constexpr int kLineRest = 8, kTypeRest = 23, kHubWipe = 4, kHubRest = 7, kSwitch = 4;
constexpr float kHubFade[kHubWipe] = {1, .55f, .72f, .9f};
constexpr float kHubSlide[kHubRest] = {0, -12, -10, -8, -5, -3, -1};

// steps of a 30th of a second since `at`, held to `rest`
int step(uint32_t at, int rest) {
  const int32_t t = static_cast<int32_t>(g.ms - at);
  return t <= 0 ? 0 : min<int32_t>(t * 30 / 1000, rest);
}

// characters, not bytes
int chars(const char* s) {
  int n = 0;
  for (; *s; s++) n += (*s & 0xC0) != 0x80;
  return n;
}

float wiped(int k) { return (2 * k + 2) / 9.0f; }

// feathered(): the shade, soft at its edge; hudPlate, 0x66
void shade(lv_layer_t* l, float x, float y, float w, float h) {
  static constexpr uint8_t kO[pen::kSoft] = {4, 31, 71, 94, 102};
  pen::soft(l, x, y, w, h, kFeather / 3, 0, kO);
}

// a see-through box with its bottom right corner cut, in rows: pen::poly()'s
// triangles would show their seams
void cutFill(lv_layer_t* l, float x, float y, float w, float h, float cut, uint32_t rgb, uint8_t o) {
  const int n = lroundf(cut), x0 = lroundf(x), y0 = lroundf(y), x1 = lroundf(x + w), y1 = lroundf(y + h);
  pen::fill(l, x0, y0, x1 - x0, y1 - y0 - n, rgb, o);
  for (int i = 0; i < n; i++) pen::fill(l, x0, y1 - n + i, x1 - x0 - i - 1, 1, rgb, o);
}

// row_plate()
void plate(lv_layer_t* l, float x, float y, float w, float h, uint32_t rgb, bool main, uint8_t o) {
  const float glow = main ? 0.6f : 0.25f;  // hudSayBloom's own strength
  for (const auto& b : {pen::Pt{6 * kU, .15f}, pen::Pt{3 * kU, .3f}}) {
    cutFill(l, x - b.x, y - b.x, w + 2 * b.x, h + 2 * b.x, kRowCut + b.x * .59f, main ? kBloom : rgb, o * glow * b.y);
  }
  cutFill(l, x - 1, y - 1, w + 2, h + 2, kRowCut + .6f, kEdge, o * .54f);
  cutFill(l, x + 1, y + 1, w, h, kRowCut, kEdge, o * .9f);
  if (o < 255) return cutFill(l, x, y, w, h, kRowCut, rgb, o);
  pen::Pt p[8];
  pen::poly(l, p, pen::cut(p, x, y, w, h, 0, 0, kRowCut, 0), rgb);
}

void rowWords(lv_layer_t* l, const Box& b, const Box::Row& r, float x, float y, uint32_t rgb, uint8_t o, bool halo) {
  for (int i = 0; i < r.n; i++) {
    const char* s = r.words + r.at[i];
    const float at = y + 19 + i * kRowLine;
    if (halo) pen::halo(l, s, &font_row, x, at, 0, o * .28f);  // reply_text(): a faint dark round the letters
    pen::text(l, s, &font_row, x, at, rgb, Al::Left, o);
  }
}

void row(lv_layer_t* l, const Box& b, int i, float x, float y, uint8_t o, int hub) {
  const Box::Row& r = b.rows[i];
  if (!pen::touches(l, pen::area(x - 6, y - 6, r.wide + 12, r.high + 12))) return;
  const uint32_t rgb = r.main ? kGold : pen::kCyan, on = r.main ? kOnGold : 0;
  const float tx = x + kRowText;
  const int turn = b.switchAt ? step(b.switchAt, kSwitch) : kSwitch;
  if (r.lit && hub < kHubWipe) {
    pen::fill(l, x, y, r.wide * wiped(hub), r.high, rgb, o);
    return rowWords(l, b, r, tx, y, on, o, false);
  }
  if (r.lit && turn < kSwitch && i == b.sel) {
    pen::fill(l, x, y, r.wide * wiped(turn), r.high, rgb, o);
    return rowWords(l, b, r, tx, y, on, o, false);
  }
  if (r.lit) {
    plate(l, x, y, r.wide, r.high, rgb, r.main, o);
    // held: it goes dark, and fills again until it is taken
    if (b.held > 0 && i == b.sel) pen::fill(l, x + r.wide * b.held, y, r.wide * (1 - b.held), r.high, 0, 120);
    return rowWords(l, b, r, tx, y, on, o, false);
  }
  const bool leaves = turn < kSwitch && i == b.was;
  if (!leaves) {
    pen::fill(l, x - 1, y, 1, r.high, 0, o * .4f);
    pen::fill(l, x, y, 2, r.high, rgb, o * .6f);
    pen::fill(l, x + 2, y, 1, r.high, 0, o * .4f);
  }
  rowWords(l, b, r, tx, y, rgb, o, true);
  if (leaves) pen::fill(l, x, y, r.wide * (1 - wiped(turn)), r.high, rgb, o);
}

// the chosen row's digit, and a pointer towards the others
void badge(lv_layer_t* l, const Box& b, float x, float y, uint8_t o) {
  static const char* const kDigit[] = {"1", "2", "3", "4", "5", "6", "7", "8", "9", "10"};
  const float cy = y + kRowH / 2.0f, left = x - kReach, w = 24, h = 23;
  const lv_area_t a = {static_cast<int32_t>(lroundf(left)), static_cast<int32_t>(lroundf(cy - h / 2)),
                       static_cast<int32_t>(lroundf(left)) + 23, static_cast<int32_t>(lroundf(cy - h / 2)) + 22};
  if (pen::touches(l, a)) {
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.radius = 3;
    d.bg_color = lv_color_hex(0);
    d.bg_opa = o * .35f;
    d.border_color = lv_color_hex(pen::kCyan);
    d.border_opa = o;
    d.border_width = 2;
    pen::told(l, a);
    lv_draw_rect(l, &d, &a);
  }
  pen::text(l, kDigit[b.sel], &font_s, left + w / 2, cy + 5, pen::kCyan, Al::Mid, o);
  const float xa = x - 15 * kU, xb = x - 7 * kU, s = b.sel ? -1 : 1;
  const float ya = cy + (b.sel ? -2 : 3) * kU;
  const pen::Pt p[3] = {{xa, ya}, {xb, ya}, {(xa + xb) / 2, ya + s * 4 * kU}};
  pen::poly(l, p, 3, pen::kCyan, o);
}

// whose the replies are, left of the first
void tag(lv_layer_t* l, const Box& b, float x, float y) {
  const float w = b.tagW;
  x -= kTagGap + w;
  if (!pen::touches(l, pen::area(x, y, w, kTagH))) return;
  pen::Pt p[8];
  // its dark runs from hudTagTop to hudTagBottom
  static constexpr uint32_t kFill[3] = {0x190B12, 0x220C13, 0x2A0C14};
  const int high = lroundf(kTagH), cut = lroundf(kTagCut);
  for (int i = 0; i < high; i++) {
    const int in = max(0, i - (high - cut));
    pen::fill(l, x + in, y + i, w - in, 1, kFill[i * 3 / high], 235);
  }
  pen::loop(l, p, pen::cut(p, x + 1, y + 1, w - 2, kTagH - 2, 0, 0, 0, kTagCut - .5f), 1.6f, kTag);
  pen::said(l, b.tag, &font_s, x + kTagL, y + kTagH / 2 + 5, kTag);
}

// timer_bar()
void timer(lv_layer_t* l, float x, float y, float left) {
  auto frame = [&](float in, uint32_t rgb) {
    pen::fill(l, x + in, y + in, kTimerW - 2 * in, 1, rgb);
    pen::fill(l, x + in, y + kTimerH - 1 - in, kTimerW - 2 * in, 1, rgb);
    pen::fill(l, x + in, y + in, 1, kTimerH - 2 * in, rgb);
    pen::fill(l, x + kTimerW - 1 - in, y + in, 1, kTimerH - 2 * in, rgb);
  };
  frame(0, kTimerEdge);
  frame(1, kTimerRing);
  pen::fill(l, x + 2, y + 2, (kTimerW - 4) * constrain(left, 0.0f, 1.0f), kTimerH - 4, pen::kClock);
}

int widest(const Box& b) {
  int w = 0;
  for (int i = 0; i < b.n; i++) w = max(w, pen::width(&font_l, b.words + b.at[i]));
  return w;
}

// the rows it is drawn in, if it scrolls
lv_area_t inside(const Box& b) {
  lv_area_t a = pen::area(0, b.top, 465, b.foot - b.top);
  a.x1 = 0, a.x2 = 465;
  return a;
}

float most(const Box& b) { return max(0.0f, b.high - (b.foot - b.top)); }

// The words come where a spoken line stands, and the box rises to its own
// place as the replies come: words high up over nothing look misplaced.
float lowNow(const Box& b) {
  constexpr int kRise = 6;
  if (!b.count || b.scroll > 0 || b.low <= 0) return 0;
  if (static_cast<int32_t>(g.ms - b.rowsAt) < 0) return b.low;
  const float left = 1 - step(b.rowsAt, kRise) / static_cast<float>(kRise);
  return roundf(b.low * left * left);
}

}  // namespace

int typedAt(uint32_t since, int total) {  // typed_at()
  const int k = step(since, kTypeRest) + 1;
  return min(total, max(k * 5 / 2, total * k / (kTypeRest + 1)));
}

const char* typedPart(const char* s, int& left) {
  static char part[400];  // a line of the glass at most
  const char* to = s;
  while (*to && ((*to & 0xC0) == 0x80 || left > 0)) left -= (*to++ & 0xC0) != 0x80;
  if (!*to) return s;
  strlcpy(part, s, min<size_t>(to - s + 1, sizeof(part)));
  return part;
}

Box* boxNew() {
  auto* b = static_cast<Box*>(cqlink::psAlloc(sizeof(Box)));
  if (b) memset(b, 0, sizeof(*b));
  return b;
}

void boxLay(Box& b, const BoxIn& in, bool fresh) {
  const int was = b.sel;
  snprintf(b.name, sizeof(b.name), *in.name ? "%s:" : "%s", in.name);
  const float nameW = *b.name ? pen::width(&font_l, b.name) + kNameGap : 0;
  b.tag[0] = 0;
  b.tagW = 0;
  if (in.count && *in.tag) {
    char up[sizeof(b.tag)];
    size_t i = 0;
    for (; in.tag[i] && i + 1 < sizeof(up); i++) {
      const char c = in.tag[i];
      up[i] = c >= 'a' && c <= 'z' ? c - 32 : c;
    }
    while (i && (up[i] & 0xC0) == 0x80 && in.tag[i]) i--;  // never half a character
    up[i] = 0;
    uint16_t at;
    if (!pen::wrap(&font_s, up, kTagMost, 1, b.tag, sizeof(b.tag), &at)) b.tag[0] = 0;
    b.tagW = *b.tag ? kTagL + pen::width(&font_s, b.tag) + kTagR : 0;
  }
  const float reach = !in.count ? kPadL : b.tagW ? kTagGap + b.tagW : kReach;
  b.x = in.left + reach;

  // the words are as wide as a spoken line's and stand in its place, with replies
  // or without: over the replies' own start, as on the PC, little room is left
  b.wordsX = kLineL + kPadL;
  b.in = nameW;
  auto wrap = [&]() {
    return pen::wrap(&font_l, in.text, kLineR - kPadR - b.wordsX - b.in, Box::kWords, b.words, sizeof(b.words), b.at);
  };
  b.n = wrap();
  if (b.n > 5 && nameW) {
    b.in = 0;
    b.n = wrap();
  }
  b.red = 0;
  if (in.red && *in.red) {
    char red[96];
    uint16_t at[4];
    b.red = pen::wrap(&font_l, in.red, kLineR - kPadR - b.wordsX - b.in, 4, red, sizeof(red), at);
  }
  b.chars = 0;
  for (int i = 0; i < b.n; i++) b.chars += chars(b.words + b.at[i]);
  b.under = nameW && !b.in ? 1 : 0;  // the name has a line of its own
  b.part = b.n >= Box::kWords;
  const int lines = b.n + b.under;
  b.plateW = lines ? kPadL + max(b.in + widest(b), b.under ? nameW : 0.0f) + kPadR : 0;
  b.plateH = lines ? kPadT + (lines - 1) * kPitchY + kPadB : 0;
  b.high = b.plateH;

  b.count = min(in.count, Box::kRows);
  b.timed = in.timed && b.count;
  float right = b.x;
  if (b.count) {
    if (lines) b.high += kRowsGap;
    b.timerY = b.high;
    if (b.timed) b.high += kTimerH + kTimerGap;
    b.rowsY = roundf(b.high);
    float y = b.rowsY, rows = 0;
    for (int i = 0; i < b.count; i++) {
      Box::Row& r = b.rows[i];
      r.n = pen::wrap(&font_row, in.rows[i].text, in.right - b.x - kRowPad, Box::kRowLines, r.words, sizeof(r.words), r.at);
      int w = 0;
      for (int k = 0; k < r.n; k++) w = max(w, pen::width(&font_row, r.words + r.at[k]));
      r.wide = w + kRowPad;
      r.high = kRowH + max(0, r.n - 1) * kRowLine;
      r.main = in.rows[i].main;
      r.lit = in.rows[i].lit;
      rows += r.high;
      right = max(right, b.x + r.wide);
    }
    const int room = (in.foot - (lines ? kTopWide : kTopMost) - b.rowsY - rows) / b.count;
    b.gap = constrain(room, b.count <= kFew ? kRowGapFew : kRowGap, kRowGapMost);
    for (int i = 0; i < b.count; i++) {
      b.rows[i].y = y;
      y += b.rows[i].high + b.gap;
    }
    b.high = y - b.gap;
    if (b.timed) right = max(right, b.x + kTimerW);
  }
  // each centred under the character
  b.x += roundf(max(0.0f, (in.left + in.right - (b.x - reach) - right) / 2));
  b.wordsX += roundf(max(0.0f, (kLineR - kLineL - b.plateW) / 2));
  b.sel = in.sel < b.count ? in.sel : -1;

  // it stands on its foot; one of few lines as high as it can under the face
  b.foot = in.foot;
  const bool line = !in.count && !in.timed;  // a card that takes no answer still scrolls
  const float highest = lines ? kTopWide : kTopMost;
  b.top = line ? max(highest, min(314.0f, b.foot - b.high)) : max(highest, b.foot - b.high);
  if (line) b.foot = max(b.foot, b.top + b.high);
  b.low = b.count && lines ? max(0.0f, min(314.0f, kLineFoot - b.plateH) - b.top) : 0;
  if (fresh) {
    b.scroll = 0;
    b.lineAt = g.ms;
    const int n = chars(in.text);
    b.rowsAt = g.ms + (n ? max(800, 70 * n) : 0);  // rows_wait_ms()
    b.switchAt = 0;
  } else if (was != b.sel && was >= 0 && b.sel >= 0) {
    b.was = was;
    b.switchAt = g.ms | 1;
  }
  b.scroll = constrain(b.scroll, 0.0f, most(b));
}

bool boxRowsUp(const Box& b) { return static_cast<int32_t>(g.ms - b.rowsAt) >= 0; }
bool boxTypes(const Box& b) { return typedAt(b.lineAt, b.chars) < b.chars; }
void boxHurry(Box& b) {
  if (boxTypes(b)) b.lineAt = g.ms - 1000;  // past kTypeRest
  if (!boxRowsUp(b)) b.rowsAt = g.ms;
}

lv_area_t boxArea(const Box& b) {
  const float left = min(b.wordsX - kPadL, b.x - (b.tagW ? kTagGap + b.tagW : kReach)) - 12;
  return pen::area(max(0.0f, left), b.top - 10, 465 - max(0.0f, left), min(466.0f, b.foot + b.low + 10) - b.top + 10);
}

lv_area_t boxRow(const Box& b, int i) {
  const Box::Row& r = b.rows[i];
  return pen::area(b.x - 8, b.top - b.scroll + r.y - 8, r.wide + 16, r.high + 16);
}

lv_area_t boxTimer(const Box& b) { return pen::area(b.x - 1, b.top - b.scroll + b.timerY - 1, kTimerW + 2, kTimerH + 2); }

bool boxMoves(Box& b) {
  uint32_t h = step(b.lineAt, kLineRest);
  h |= (boxRowsUp(b) ? step(b.rowsAt, kHubRest) + 1 : 0) << 4;
  h |= (b.switchAt ? step(b.switchAt, kSwitch) : kSwitch) << 8;
  h |= static_cast<uint32_t>(typedAt(b.lineAt, b.chars)) << 12;
  if (h == b.look) return false;
  b.look = h;
  return true;
}

int boxRowAt(const Box& b, float x, float y) {
  if (!boxRowsUp(b) || y < b.top || y >= b.foot + 8 || x < b.x - kReach - 6) return -1;
  const float at = y - b.top + b.scroll;
  for (int i = 0; i < b.count; i++) {
    const float from = b.rows[i].y - b.gap / 2.0f, high = b.rows[i].high + b.gap;
    if (at >= from && at < from + high) return i;
  }
  return -1;
}

bool boxHas(const Box& b, float y) { return y >= b.top && y < max(b.foot, b.top + lowNow(b) + b.plateH); }
bool boxScrolls(const Box& b, float y) { return most(b) > 0 && boxHas(b, y); }

void boxPull(Box& b, float to) {
  to = roundf(constrain(to, 0.0f, most(b)));
  if (to == b.scroll) return;
  const int up = static_cast<int>(lroundf(to - b.scroll));
  bool whole = lowNow(b) > 0 || b.scroll != roundf(b.scroll);  // laid out anew, it may lie between two rows
  b.scroll = to;
  whole = whole || lowNow(b) > 0;  // back at its first line, it may hang lower
  if (whole) return glass::dirty(glass::Over, boxArea(b));
  // all of it moves but its bar
  const lv_area_t view = inside(b);
  glass::slide(glass::Over, view, -up);
  glass::dirty(glass::Over, {402, view.y1, 407, view.y2});
}

void boxShade(lv_layer_t* l, float x, float y, float w, float h) { shade(l, x, y, w, h); }

void boxDraw(lv_layer_t* l, const Box& b) {
  if (!pen::touches(l, boxArea(b))) return;
  const lv_area_t whole = l->_clip_area;
  const float over = most(b), low = lowNow(b);
  lv_area_t view = inside(b);
  view.y2 += low;
  if (over > 0 && !pen::narrow(l, view)) return;
  const float y0 = b.top - b.scroll + low;
  if (b.plateH) {
    const float px = b.wordsX - kPadL;
    shade(l, px, y0, b.plateW, b.plateH);
    const float* s = kLineSeq[step(b.lineAt, kLineRest)];
    float y = y0 + kPadT;
    if (*b.name) {
      const float x = b.wordsX + s[0] * kU;
      static constexpr int8_t kDirs[8][2] = {{-1, -1}, {0, -1}, {1, -1}, {-1, 0}, {1, 0}, {-1, 1}, {0, 1}, {1, 1}};
      for (int ring = 1; ring <= 2; ring++) {  // bloom_text()
        const uint8_t o = 255 * .75f * s[2] * (ring == 1 ? .3f : .12f);
        for (const auto& d : kDirs) {
          pen::text(l, b.name, &font_l, x + d[0] * ring, y + d[1] * ring, pen::kName, Al::Left, o);
        }
      }
      pen::said(l, b.name, &font_l, x, y, pen::kName, Al::Left, 255 * s[1]);
    }
    y += b.under * kPitchY;
    int left = typedAt(b.lineAt, b.chars);
    for (int i = 0; i < b.n && left > 0; i++) {
      pen::said(l, typedPart(b.words + b.at[i], left), &font_l, b.wordsX + b.in, y + i * kPitchY,
                i < b.red ? pen::kRed : pen::kCyan);
    }
  }
  if (b.count && boxRowsUp(b)) {
    const int hub = step(b.rowsAt, kHubRest);
    const uint8_t o = hub < kHubWipe ? 255 * kHubFade[hub] : 255;
    const float x = b.x + (hub < kHubRest ? kHubSlide[hub] * kU : 0);
    for (int i = 0; i < b.count; i++) row(l, b, i, x, y0 + b.rows[i].y, o, hub);
    if (b.sel >= 0) badge(l, b, x, y0 + b.rows[b.sel].y, o);
    if (*b.tag) tag(l, b, b.x, y0 + b.rowsY);
    if (b.timed) timer(l, b.x, y0 + b.timerY, b.left);
  }
  l->_clip_area = whole;
  if (over > 0 && low <= 0) {
    const float high = b.foot - b.top, th = max(20.0f, high * high / b.high);
    pen::fill(l, 404, b.top, 1, high, 0x862B25, 150);
    pen::fill(l, 403, b.top + (high - th) * b.scroll / over, 3, th, pen::kRed);
  }
}

}  // namespace hud
