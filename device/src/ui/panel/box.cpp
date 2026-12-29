// Panel view's box, for what asks for an answer: a word in its colour, its lines
// under it and the replies at the right, on a plain ground. One too tall for the
// glass scrolls, with the PC's scroll bar at its right. It stands in for
// hud_box.cpp behind the same box*() calls.
//
// The words carry marks only this file reads, so that Box stays hud_in.h's. The
// name begins with its page: \001 permit, \002 question, \003 continue, \004
// reload, \005 a row's menu, which has no word. A line of the text may begin with
// its kind, which holds for the lines after it: \021 plain, \022 dim, \023 faint,
// \024 plain and cut to one line, which is all the rest of the text, \025 red. In the Box, `under` is the page, tag[i] the kind
// of line i, plateH the first baseline from the top and x the replies' left.

#include <math.h>

#include "../../link/mem.h"
#include "panel.h"

namespace hud {

namespace {

constexpr float kX = 80, kRight = 386, kWrap = kRight - kX;
constexpr float kRise = 28;   // the first line under the word
constexpr float kAfter = 4;   // the replies under the lines
// a reply: its height, the gap to the next, its sides, its baseline, a wrapped line more
constexpr float kBubble = 34, kBelow = 15, kSide = 13, kDrop = 23, kAgain = 21;
constexpr float kTail = 6;
constexpr float kAscent = 18;  // what stands above the first baseline
// where the lowest of the blocks end; the first baseline at its highest; the foot of one that scrolls
constexpr float kEnds = 356.5f, kHighest = 80, kLowest = 390;
// the scroll bar: right of the words, its ends in from the view's for the round glass
constexpr int32_t kBarX = 394, kBarW = 3;
constexpr float kBarIn = 10, kThumbMin = 24;
constexpr size_t kScratch = 4096;

using panel::hue;
using panel::Hue;

struct Kind {
  const lv_font_t* font;
  uint32_t Hue::*rgb;
  float pitch;
};
const Kind kKinds[] = {{&font_m, &Hue::text, 24.75f},
                       {&font_s, &Hue::dim, 22.5f},
                       {&font_s, &Hue::faint, 21},
                       {&font_m, &Hue::text, 24.75f},
                       {&font_s, &Hue::red, 22.5f}};
constexpr int kKindCount = sizeof(kKinds) / sizeof(kKinds[0]);
constexpr int kOneLine = 3;
constexpr char kFirstKind = '\021';

struct Where {
  uint32_t Hue::*rgb;  // the word's
  float y;       // and its baseline, unless the block is too tall to stand there
};
constexpr Where kWhere[] = {
    {&Hue::amber, 126}, {&Hue::amber, 138}, {&Hue::red, 146}, {&Hue::dim, 146}, {&Hue::text, 138}};
constexpr int kPages = sizeof(kWhere) / sizeof(kWhere[0]);

// the rows it is drawn in, if it scrolls
lv_area_t inside(const Box& b) {
  return {0, static_cast<int32_t>(b.top), glass::kN - 1, static_cast<int32_t>(b.foot) - 1};
}

float most(const Box& b) { return max(0.0f, roundf(b.high - (b.foot - b.top))); }

// The text's lines, each segment up to a '\n' wrapped in its own kind's font.
void lines(Box& b, const char* text) {
  b.n = 0;
  static char* s = nullptr;
  if (!s) s = static_cast<char*>(cqlink::psAlloc(kScratch));
  if (!s) {
    b.part = *text;
    return;
  }
  b.part = strlcpy(s, text, kScratch) >= kScratch;
  size_t used = 0;
  int kind = 0;
  for (char* p = s; *p;) {
    // a one line kind takes what is left: a break or a mark in a title makes no line of its own
    char* end = *p == kFirstKind + kOneLine ? nullptr : strchr(p, '\n');
    if (end) *end = 0;
    if (*p >= kFirstKind && *p < kFirstKind + kKindCount) kind = *p++ - kFirstKind;
    for (char* c = p; *c; c++) {
      if (static_cast<uint8_t>(*c) < ' ') *c = ' ';  // a tab has no glyph
    }
    if (b.n >= Box::kWords || used + 16 >= sizeof(b.words)) {
      b.part = true;
      break;
    }
    int n = 0;
    if (*p) {
      const int room = kind == kOneLine ? 1 : Box::kWords - b.n;
      n = pen::wrap(kKinds[kind].font, p, kWrap, room, b.words + used, sizeof(b.words) - used, b.at + b.n);
    }
    if (!n) {  // a command's blank line
      b.words[used] = 0;
      b.at[b.n] = 0;
      n = 1;
    }
    for (int i = 0; i < n; i++, b.n++) {
      b.at[b.n] += used;
      b.tag[b.n] = kind;
    }
    used = b.at[b.n - 1] + strlen(b.words + b.at[b.n - 1]) + 1;
    if (!end) break;
    p = end + 1;
  }
  b.part = b.part || b.n >= Box::kWords || used + 16 >= sizeof(b.words);
}

void reply(lv_layer_t* l, const Box& b, int i, float y) {
  const Box::Row& r = b.rows[i];
  const float x = kRight - r.wide;
  if (!pen::touches(l, pen::area(x - 2, y - 2, r.wide + 4, r.high + kTail + 4))) return;
  const panel::Bubble kind = r.lit ? panel::Bubble::Lit : panel::Bubble::Reply;
  panel::bubble(l, x, y, r.wide, r.high, kind);
  if (b.held > 0 && i == b.sel) {  // the same ground once more, as far as it is held
    const lv_area_t whole = l->_clip_area;
    const lv_area_t part = {static_cast<int32_t>(x) - 1, static_cast<int32_t>(y) - 1,
                            static_cast<int32_t>(x + r.wide * b.held) - 1, static_cast<int32_t>(y + r.high + kTail)};
    if (pen::narrow(l, part)) panel::bubble(l, x, y, r.wide, r.high, kind);
    l->_clip_area = whole;
  }
  for (int k = 0; k < r.n; k++) {
    pen::text(l, r.words + r.at[k], &font_m, x + kSide, y + kDrop + k * kAgain, r.lit ? panel::hue.text : panel::hue.dim);
  }
}

}  // namespace

Box* boxNew() {
  auto* b = static_cast<Box*>(cqlink::psAlloc(sizeof(Box)));
  if (b) memset(b, 0, sizeof(*b));
  return b;
}

void boxLay(Box& b, const BoxIn& in, bool fresh) {
  const char* word = in.name;
  b.under = *word >= 1 && *word <= kPages ? *word++ - 1 : 1;
  char up[sizeof(b.name)];
  strlcpy(up, word, sizeof(up));
  for (char* c = up; *c; c++) {
    if (*c >= 'a' && *c <= 'z') *c -= 'a' - 'A';
  }
  uint16_t at;
  if (!pen::wrap(&font_s, up, kWrap, 1, b.name, sizeof(b.name), &at)) b.name[0] = 0;
  lines(b, in.text);

  // down from the first baseline
  float y = *b.name ? kRise : 0;
  for (int i = 0; i < b.n; i++) y += kKinds[static_cast<int>(b.tag[i])].pitch;
  b.count = min(in.count, static_cast<int>(Box::kRows));
  if (b.count) y += kAfter;
  b.rowsY = kAscent + y;
  b.x = kRight;
  for (int i = 0; i < b.count; i++) {
    Box::Row& r = b.rows[i];
    r.n = pen::wrap(&font_m, in.rows[i].text, kWrap - 2 * kSide, Box::kRowLines, r.words, sizeof(r.words), r.at);
    int w = 0;
    for (int k = 0; k < r.n; k++) w = max(w, pen::width(&font_m, r.words + r.at[k]));
    r.wide = w + 2 * kSide;
    r.high = kBubble + max(0, r.n - 1) * kAgain;
    r.main = in.rows[i].main;
    r.lit = in.rows[i].lit;
    r.y = lroundf(kAscent + y);
    y += r.high + kBelow;
    b.x = min(b.x, kRight - r.wide);
  }
  if (b.count) y -= kBelow;
  b.gap = kBelow;
  b.sel = in.sel < b.count ? in.sel : -1;
  b.timed = false;  // Panel view has no timer bar; a permit's deadline is a line of its text

  // where its page has it, higher as it grows, and scrolling once it is at the top
  const float first = floorf(max(kHighest, min(kWhere[b.under].y, kEnds - y)) + 0.5f);
  b.plateH = kAscent;
  b.top = first - kAscent;
  b.high = kAscent + y + kTail;
  b.foot = y > kLowest - kHighest ? kLowest + kTail : b.top + b.high;
  if (fresh) {
    b.scroll = 0;
    b.lineAt = b.rowsAt = g.ms;  // nothing is typed out: the replies are there at once
  }
  b.scroll = constrain(b.scroll, 0.0f, most(b));
}

bool boxRowsUp(const Box& b) { return static_cast<int32_t>(g.ms - b.rowsAt) >= 0; }
void boxHurry(Box& b) {
  if (!boxRowsUp(b)) b.rowsAt = g.ms;
}

lv_area_t boxArea(const Box& b) {
  return {0, static_cast<int32_t>(b.top) - 1, glass::kN - 1, static_cast<int32_t>(b.foot) + 1};
}

lv_area_t boxRow(const Box& b, int i) {
  const Box::Row& r = b.rows[i];
  return pen::area(kRight - r.wide - 2, b.top - b.scroll + r.y - 2, r.wide + 4, r.high + kTail + 4);
}

lv_area_t boxTimer(const Box& b) { return pen::area(kRight, b.top, 0, 0); }  // there is none

bool boxMoves(Box& b) {
  const uint32_t h = boxRowsUp(b) ? 2 : 1;
  if (h == b.look) return false;
  b.look = h;
  return true;
}

int boxRowAt(const Box& b, float x, float y) {
  if (!boxRowsUp(b) || y < b.top || y >= b.foot + 8 || x < b.x - 8) return -1;
  const float at = y - b.top + b.scroll;
  for (int i = 0; i < b.count; i++) {
    const float from = b.rows[i].y - b.gap / 2.0f, high = b.rows[i].high + b.gap;
    if (at >= from && at < from + high) return i;
  }
  return -1;
}

bool boxHas(const Box& b, float y) { return y >= b.top && y < b.foot; }
bool boxScrolls(const Box& b, float y) { return most(b) > 0 && boxHas(b, y); }

void boxPull(Box& b, float to) {
  to = roundf(constrain(to, 0.0f, most(b)));
  if (to == b.scroll) return;
  const int up = static_cast<int>(lroundf(to - b.scroll));
  b.scroll = to;
  // the ground is plain, so all of it moves; the bar is drawn anew
  const lv_area_t view = inside(b);
  glass::slide(glass::Over, view, -up);
  glass::dirty(glass::Over, {kBarX - 1, view.y1, kBarX + kBarW + 1, view.y2});
}

void boxShade(lv_layer_t* l, float x, float y, float w, float h) {
  static constexpr uint8_t kO[pen::kSoft] = {4, 31, 71, 94, 102};
  pen::soft(l, x, y, w, h, 2.4f, 0, kO);
}

void boxDraw(lv_layer_t* l, const Box& b) {
  pen::fill(l, 0, 0, glass::kN, glass::kN, panel::hue.frame);
  if (!pen::touches(l, boxArea(b))) return;
  const lv_area_t whole = l->_clip_area;
  if (most(b) > 0 && !pen::narrow(l, inside(b))) return;
  const float top = b.top - b.scroll;
  float y = top + b.plateH;
  if (*b.name) {
    panel::bold(l, b.name, &font_s, kX, y, hue.*kWhere[b.under].rgb);
    y += kRise;
  }
  for (int i = 0; i < b.n; i++) {
    const Kind& k = kKinds[static_cast<int>(b.tag[i])];
    pen::text(l, b.words + b.at[i], k.font, kX, y, hue.*k.rgb);
    y += k.pitch;
  }
  if (boxRowsUp(b)) {
    for (int i = 0; i < b.count; i++) reply(l, b, i, top + b.rows[i].y);
  }
  l->_clip_area = whole;
  if (most(b) > 0) {  // a faint track and the thumb on it, round-ended, as the PC's
    const float high = b.foot - b.top, run = high - 2 * kBarIn, th = max(kThumbMin, run * high / b.high);
    panel::rrFill(l, kBarX, b.top + kBarIn, kBarW, run, kBarW / 2.0f, panel::hue.faint, 77);
    panel::rrFill(l, kBarX, b.top + kBarIn + (run - th) * b.scroll / most(b), kBarW, th, kBarW / 2.0f, panel::hue.faint);
  }
}

}  // namespace hud
