// One chat's card: Character view's hover card, scrolled by the finger, with
// its keys on the lower rim and its neighbours at the right.
#include <math.h>

#include "../link/mem.h"
#include "../sys/trace.h"
#include "hud_in.h"

namespace hud {

namespace {

using pen::Al;
using pen::Key;
using pen::Sign;

constexpr float kX = 48, kW = 326, kBottom = 336;
// the project and the title: CARD_Q of the PC's
// native/overlay/src/card.rs, whose text is 13, at 19 / 13
constexpr float kHeadX = 112, kHeadW = 232, kBoxIn = 25.5f, kTextIn = 41, kBox = 9.5f;
constexpr float kTitleLine = 25;
constexpr float kLine = 21;          // one line of talk
constexpr int kTalkW = 226;          // a bubble's words
// of each its lines, bubble and time; and the questions asked, waiting and answered
constexpr int kLinesMost = cqlink::kTurns * 18 + 2 + kChoiceSets * cqlink::kQuestions * (kChoiceLines + 2);
constexpr size_t kTextMost = 150000;
constexpr int kTurnLines = 16;       // of one turn
constexpr uint32_t kKeyBlink = 50, kKeyBlinks = 3;  // KEY_BLINK, KEY_BLINKS of the PC's pointer.rs
constexpr uint32_t kLateMs = 5000;   // no answer from the PC by then
constexpr uint32_t kOldMs = 20000;   // nor earlier messages: OLDER_WAIT of the PC's app.rs
constexpr float kOldPull = 36;       // a pull at the top this long asks for them
// the button back to the newest: JUMP_D, JUMP_GAP_X and JUMP_GAP_Y of the
// PC's card.rs at 19 / 13
constexpr float kJump = 32, kJumpX = kX + kW - 14 - kJump, kJumpY = kBottom - 4 - 12 - kJump;
constexpr uint32_t kMine = 0x3FD99A, kTheirs = 0x6E9C98;
constexpr uint32_t kBoxRgb = 0x0E0E17;  // the box's ground
// the bubble of a question's choices: across the talk, and its lines
constexpr float kAskX = 62, kAskW = 296, kAbout = 16, kWhyLine = 18;
constexpr float kPinned = 23;  // the hint's strip at the view's top

enum class What : uint8_t { Text, Bubble, Wait, Ask };
struct Item {
  What what;
  uint8_t tone;  // Bubble: 0 the chat's, 1 mine, 2 tools. Ask: its set, 0 the waiting one
  bool small;
  Al al;
  int16_t x;
  int32_t y;  // sixty long turns are past 32767
  int16_t w, h;
  uint32_t rgb;
  const char* text;
};

cqlink::Card* g_card = nullptr;
Item* g_items = nullptr;
char* g_text = nullptr;
int g_n = 0;
size_t g_used = 0;
float g_high = 0;     // of all of it
float g_back = 0;     // how far it is pulled down, 0 at the newest
float g_backHeld = 0;
bool g_have = false;  // g_card is this chat's
uint32_t g_seq = 0, g_asked = 0;
char g_key[cqlink::kKeySize] = "";
int g_row = -1, g_moved = 0;
uint32_t g_look = 0;
bool g_moving = false;

// a waiting question (hud_choice.cpp), as laid out; in the talk's y, -1 for none
float g_qTop = -1;    // its first words
float g_labelY = -1;  // the line of what goes on now, the hint's too
float g_askY = -1;    // its bubble
float g_askH = 0;
uint32_t g_choice = 0;  // what choiceTick() said of the layout
int g_gauge = 0;        // the pixels of the gauge drawn

// what the talk's top line says of earlier messages: Older of the PC's card.rs
enum class Old : uint8_t { More, Loading, Failed, Start, Full };
Old g_old = Old::More;
int g_pages = 0;       // of earlier talk asked for
uint32_t g_oldAt = 0;
bool g_atTop = false;  // the drag began with the talk at its top

// each turn's hash and foot, to know the talk again when more of it comes
struct Foot {
  uint32_t id;
  float y;
};
Foot g_feet[cqlink::kTurns], g_feetWas[cqlink::kTurns];
int g_feetN = 0;

Key g_pressed = Key::Open;
uint32_t g_pressAt = 0;  // 0: no key blinks

char g_title[300];
uint16_t g_titleAt[2];
int g_titleN = 0;
uint32_t g_titleOf = 0, g_titleFrom = 0;  // the title that is typed, and since when
int g_titleChars = 0, g_titleOut = 0;     // its characters, and those drawn
#if CHATQ_DEV
bool g_demo = false;
void demoTalk(int pages);
#endif

struct Button {
  Key key;
  float deg;
};
constexpr Button kButtons[] = {{Key::Open, 214}, {Key::Read, 191.5f}, {Key::Archive, 168.5f}, {Key::Delete, 146}};

bool is(const char* a, const char* b) { return !strcmp(a, b); }

const char* keep(const char* s, size_t n) {
  if (g_used + n + 1 > kTextMost) return "";
  char* at = g_text + g_used;
  memcpy(at, s, n);
  at[n] = 0;
  g_used += n + 1;
  return at;
}

Item* add(What what, float x, float y, uint32_t rgb, const char* text = "", bool small = false, Al al = Al::Left) {
  if (g_n >= kLinesMost) return nullptr;
  g_items[g_n] = {what, 0, small, al, static_cast<int16_t>(x), static_cast<int32_t>(y), 0, 0, rgb, text};
  return &g_items[g_n++];
}

// What stands for a read under way: a solid cyan hourglass about (x, y), `z` pixels to
// a step of the marks' 10 x 10 grid. Two halves, as pen::poly takes no hollow side;
// on whole pixels, or a seam shows at the waist where they meet.
void hourglass(lv_layer_t* l, float x, float y, float z) {
  x = roundf(x), y = roundf(y);
  const float w = roundf(3.2f * z), h = roundf(4.4f * z), bar = roundf(1.6f * z), waist = roundf(0.9f * z);
  for (const float up : {-1.0f, 1.0f}) {
    const pen::Pt p[6] = {{x - w, y + up * h},         {x + w, y + up * h},  {x + w, y + up * (h - bar)},
                          {x + waist, y},              {x - waist, y},       {x - w, y + up * (h - bar)}};
    pen::poly(l, p, 6, pen::kCyan);
  }
}

// a message of the chat's or of mine at `y`; where the next begins
float bubble(const char* who, const char* when, const char* text, float y) {
  static char lines[3000];
  uint16_t at[kChoiceLines];
  const bool me = is(who, "me"), small = is(who, "tool") || is(who, "note"), question = is(who, "question");
  const lv_font_t* f = small ? &font_s : &font_m;
  // a question is never cut
  const int n = pen::wrap(f, text, kTalkW, small ? 2 : question ? kChoiceLines : kTurnLines, lines, sizeof(lines), at);
  if (!n) return y;
  int wide = 0;
  for (int k = 0; k < n; k++) wide = max(wide, pen::width(f, lines + at[k]));
  const float w = wide + 20, h = n * kLine + (small ? 3 : 10), x = me ? 358 - w : 62;
  Item* b = add(What::Bubble, x, y, me ? kMine : kTheirs);
  if (b) b->w = w, b->h = h, b->tone = me ? 1 : small ? 2 : 0;
  const uint32_t rgb = me ? 0x7DF2BE : small ? 0x8FB3B0 : 0xC4E6E2;
  for (int k = 0; k < n; k++) {
    add(What::Text, x + 10, y + (small ? 17 : 20) + k * kLine, rgb, keep(lines + at[k], strlen(lines + at[k])), small);
  }
  if (!small && *when) add(What::Text, me ? x - 6 : x + w + 6, y + h - 2, pen::kFaint, when, true, me ? Al::Right : Al::Left);
  return y + h + (small ? 6 : 10);
}

// A set's questions as Claude's words; where the next begins.
float questions(int set, float y) {
  char at[24] = "";
  if (const int64_t ms = choiceAsked(set)) kit::whenText(at, sizeof(at), ms, g.m.utcMs, g.m.tz);
  const char* when = *at && choiceCount(set) ? keep(at, strlen(at)) : "";
  for (int i = 0; i < choiceCount(set); i++) y = bubble("question", when, choiceQuestion(set, i), y);
  return y;
}

// `when` stands beside an answered one, which gives up the width it needs
const ChoiceBubble* choices(int set, const char* when, float y) {
  const float in = *when ? pen::width(&font_s, when) + 6.0f : 0;
  const ChoiceStyle style = {&font_m, &font_s, kAskX + in, kAskW - in, kLine, kAbout, 17};
  const ChoiceBubble* b = choiceLay(set, style, y);
  if (!b) return nullptr;
  if (Item* it = add(What::Ask, style.x, y, kMine)) it->w = style.w, it->h = b->h, it->tone = set;
  if (*when) add(What::Text, style.x - 6, y + b->h - 2, pen::kFaint, when, true, Al::Right);
  return b;
}

// The talk's lines, from its top. Drawing then only moves and clips them.
void layOut() {
  g_n = 0;
  g_used = 0;
  float y = 0;
  const cqlink::Card& c = *g_card;
  g_feetN = 0;
  g_qTop = g_labelY = g_askY = -1;
  choiceLayBegin();
  if (g_old == Old::Loading) {
    add(What::Wait, kX + kW / 2, y + 14, pen::kCyan);
    y += 28;
  } else if (g_old != Old::More) {
    add(What::Text, 62, y + 18, pen::kFaint,
        g_old == Old::Failed   ? "Could not read them. Pull to try again."
        : g_old == Old::Start  ? "Start of chat"
                               : "The rest is on the PC",
        true);
    y += 28;
  }
  if (!c.turnCount) {
    add(What::Text, 62, y + 18, pen::kFaint, "No messages yet");
    y += 28;
  }
  for (int i = 0; i < c.turnCount; i++) {
    const cqlink::Turn& t = c.turns[i];
    const float from = y;
    if (const int set = choiceAnswered(i); set > 0) {  // the turn that answered: the ticked bubble
      y = questions(set, y);
      if (const ChoiceBubble* b = choices(set, t.at, y)) y += b->h + 10;
      else y = bubble(t.who, t.at, t.text, y);
    } else {
      y = bubble(t.who, t.at, t.text, y);
    }
    if (y == from) continue;
    g_feet[g_feetN++] = {kit::idOf(t.text) ^ kit::idOf(t.at) * 3, y};
  }
  if (choiceShown()) {
    g_qTop = y;
    y = questions(0, y);
    g_labelY = y;
    y += 34;
    if (const ChoiceBubble* b = choices(0, "", y)) {
      g_askY = y;
      g_askH = b->h;
      y += b->h + 8;
    }
    // why it cannot be sent, or went wrong, under it at the right
    static char lines[600];
    uint16_t at[kTurnLines];
    const int n = pen::wrap(&font_s, choiceWhy(), static_cast<int>(kAskW), 4, lines, sizeof(lines), at);
    for (int k = 0; k < n; k++, y += kWhyLine) {
      add(What::Text, kAskX + kAskW, y + 14, 0x8FB3B0, keep(lines + at[k], strlen(lines + at[k])), true, Al::Right);
    }
  } else if (*c.label) {
    g_labelY = y;
    y += 34;  // the line of what goes on now: drawBody()
  }
  g_high = y;
}

// HUD_CARD in native/overlay/src/look.rs
uint32_t toneRgb(const char* tone) {
  if (is(tone, "wait")) return 0xF0B537;
  if (is(tone, "cut")) return pen::kFrame;
  if (is(tone, "queued")) return 0x4CB4BD;
  if (is(tone, "idle")) return pen::kFaint;
  return pen::kCyan;
}

void nowLine(lv_layer_t* l, float y) {
  const cqlink::Card& c = *g_card;
  const uint32_t rgb = toneRgb(c.tone);
  char when[16] = "", what[80];
  if (c.from && g.m.utcMs > c.from) {
    const long s = static_cast<long>((g.m.utcMs - c.from) / 1000);
    if (s < 3600) snprintf(when, sizeof(when), "%ld:%02ld", s / 60, s % 60);
    else spanText(g.m.utcMs - c.from, false, when, sizeof(when));
  }
  // every digit as wide as a 0, or the words beside it would be cut anew each second
  char wide[sizeof(when)];
  for (size_t i = 0; i < sizeof(when); i++) wide[i] = isdigit(when[i]) ? '0' : when[i];
  const int right = pen::width(&font_s, c.label) + 6 + pen::width(&font_s, wide);
  const int room = 296 - right - 34 - 14;
  uint16_t at;
  float w = 0;
  // the hint has the row's right end
  if (!choiceSaysCall(c.tool) && !choiceHint() && (*c.tool || *c.what)) {
    char all[cqlink::textSize(cqlink::kToolChars + cqlink::kWhatChars) + 2];
    snprintf(all, sizeof(all), "%s%s%s", c.tool, *c.tool && *c.what ? " " : "", c.what);
    static char line[260];
    if (pen::wrap(&font_m, all, room, 1, line, sizeof(line), &at)) {
      w = pen::width(&font_m, line) + 34;
      pen::Pt p[8];
      const int n = pen::cut(p, 62, y, w, 27, 0, 2, 6, 0);
      pen::poly(l, p, n, 0x081416, 217);
      pen::loop(l, p, n, 1, rgb, 180);
      const pen::Pt t[3] = {{72, y + 8}, {80, y + 13.5f}, {72, y + 19}};
      pen::poly(l, t, 3, rgb);
      pen::text(l, line, &font_m, 86, y + 19, rgb);
      w += 8;
    }
  }
  pen::text(l, c.label, &font_s, 62 + w, y + 19, rgb);
  pen::text(l, when, &font_s, 62 + w + pen::width(&font_s, c.label) + 6, y + 19, 0x4CB4BD);
}

// The choices' bubble, sent shaped; the waiting one's gauge fills it left to right.
void drawChoices(lv_layer_t* l, const Item& it, float y) {
  pen::Pt p[8];
  const int n = pen::cut(p, it.x, y, it.w, it.h, 0, 2, 0, 6);
  pen::poly(l, p, n, kMine, 46);
  if (const float held = it.tone ? 0 : choiceGauge(); held > 0) {
    const float gx = it.x + max(6.0f, it.w * held), gy = y + it.h;
    const pen::Pt g[5] = {{static_cast<float>(it.x), y}, {gx, y}, {gx, gy}, {it.x + 6.0f, gy}, {static_cast<float>(it.x), gy - 6}};
    pen::poly(l, g, 5, kMine, 88);
  }
  pen::loop(l, p, n, 1, kMine);
  const float e = y + it.h;
  const pen::Pt tail[3] = {{358, e - 7}, {364, e + 4}, {350, e}};
  pen::poly(l, tail, 3, kMine);
  const ChoiceBubble& b = *choiceBubble(it.tone);
  for (int i = 0; i < b.count; i++) {
    const ChoiceBit& c = b.bits[i];
    const float at = y + c.y;
    if (at > l->_clip_area.y2 + 30 || at < l->_clip_area.y1 - 30) continue;
    const uint32_t rgb = c.ink == ChoiceInk::Bright ? 0x7DF2BE : c.ink == ChoiceInk::Dim ? 0x8FB3B0 : 0x6F918D;
    if (c.mark) pen::pick(l, c.x, at, c.multi, c.on, c.on ? kMine : rgb, kBoxRgb);
    else pen::text(l, c.text, c.about ? &font_s : &font_m, c.x, at, rgb);
  }
}

void drawBody(lv_layer_t* l, float top) {
  for (int i = 0; i < g_n; i++) {
    const Item& it = g_items[i];
    const float y = top + it.y;
    if (y > l->_clip_area.y2 + 30 || y + it.h < l->_clip_area.y1 - 30) continue;
    switch (it.what) {
      case What::Text: pen::text(l, it.text, it.small ? &font_s : &font_m, it.x, y, it.rgb, it.al); break;
      case What::Wait: hourglass(l, it.x, y, 3); break;
      case What::Ask: drawChoices(l, it, y); break;
      case What::Bubble: {
        const bool me = it.tone == 1;
        pen::Pt p[8];
        const int n = pen::cut(p, it.x, y, it.w, it.h, 0, 2, me ? 0 : 6, me ? 6 : 0);
        pen::poly(l, p, n, me ? kMine : 0x081416, me ? 46 : 217);
        pen::loop(l, p, n, 1, it.rgb);
        if (it.tone == 2) break;
        const float e = y + it.h;
        const pen::Pt mine[3] = {{358, e - 7}, {364, e + 4}, {350, e}};
        const pen::Pt theirs[3] = {{62, e - 7}, {56, e + 4}, {70, e}};
        pen::poly(l, me ? mine : theirs, 3, it.rgb);
        break;
      }
    }
  }
  if (*g_card->label && g_labelY >= 0) nowLine(l, top + g_labelY);
}

float boxTop() { return g_titleN > 1 ? 126 : 101; }
float viewTop() { return boxTop() + 6; }
float viewHigh() { return kBottom - 4 - viewTop(); }
float backMost() { return g_have ? max(0.0f, g_high - viewHigh()) : 0; }
// where the talk's first line stands on the glass; shorter than its place, it begins at the top
float talkTop() { return g_high < viewHigh() ? viewTop() + 4 : viewTop() + viewHigh() - g_high + g_back; }

// the hint's line has gone over the view's top: it stays there, covering what is under it
bool pinned() { return choiceHint() && g_labelY >= 0 && talkTop() + g_labelY + 19 < viewTop() + 17; }

// the choices stand somewhere else on the glass
void placed(bool pulled) { choicePlaced(g_askY >= 0 ? talkTop() + g_askY : NAN, pulled); }

// the button back to the newest: not while any of a waiting question is in view, over its rows
bool jumps() {
  if (!g_have || g_back <= 0.5f) return false;
  return g_qTop < 0 || talkTop() + g_qTop >= viewTop() + viewHigh();
}

void dirtyChoices() {
  if (g_askY < 0) return;
  const float top = max(viewTop(), talkTop() + g_askY), end = min(viewTop() + viewHigh(), talkTop() + g_askY + g_askH + 6);
  if (end > top) glass::dirty(glass::Over, pen::area(kAskX, top, kAskW + 8, end - top));
}

void pull(float to) {
  to = roundf(constrain(to, 0.0f, backMost()));
  if (to == g_back) return;
  const int down = static_cast<int>(lroundf(to - g_back));
  const bool whole = g_back != roundf(g_back);  // laid out anew, it may lie between two rows
  g_back = to;
  placed(true);
  const lv_area_t view = pen::area(kX, viewTop(), kW, viewHigh());
  // a gauge that was cut short would slide with the talk
  if (whole || g_gauge) return glass::dirty(glass::Over, view);
  // the talk moves, its bar and the arrow over it do not
  const lv_area_t talk = {static_cast<int32_t>(kX) + 2, static_cast<int32_t>(viewTop()), static_cast<int32_t>(kX + kW) - 10,
                          static_cast<int32_t>(viewTop() + viewHigh()) - 1};
  glass::slide(glass::Over, talk, down);
  glass::dirty(glass::Over, {talk.x2 + 1, view.y1, view.x2, view.y2});
  lv_area_t arrow = pen::area(kJumpX - 2, kJumpY - 2, kJump + 4, kJump + 4);
  arrow.y1 = max(talk.y1, arrow.y1 - abs(down)), arrow.y2 = min(talk.y2, arrow.y2 + abs(down));
  glass::dirty(glass::Over, arrow);
  // and so would the hint pinned at the top
  if (g_askY >= 0) glass::dirty(glass::Over, {talk.x1, talk.y1, talk.x2, talk.y1 + static_cast<int32_t>(kPinned) + abs(down)});
}

// A new card came, or the top line changed: laid out anew with what is read
// kept where it is. What came under it is found by the newest turn both have.
void layAgain() {
  const int was = g_feetN;
  const float high = g_high;
  memcpy(g_feetWas, g_feet, sizeof(g_feet));
  layOut();
  if (g_back > 0) {
    float under = 0;
    for (int i = was - 1, found = 0; i >= 0 && !found; i--) {
      for (int j = g_feetN - 1; j >= 0 && !found; j--) {
        if (g_feet[j].id != g_feetWas[i].id) continue;
        under = (g_high - g_feet[j].y) - (high - g_feetWas[i].y);
        found = 1;
      }
    }
    g_back = constrain(g_back + under, 0.0f, backMost());
    g_backHeld += under;  // a finger may be reading it
  }
  placed(false);
  glass::dirty(glass::Over);
}

// the card in g_card answers what was asked, or is only newer
void came() {
  const int pages = g_card->pages;
  if (g_old == Old::Loading) {
    if (is(g_card->old, "failed")) g_old = Old::Failed;
    else if (pages >= g_pages) g_old = Old::More;
  } else if (g_old == Old::Failed && pages > g_pages) {
    g_old = Old::More;  // it came after all
  }
  if (g_old != Old::Loading) g_pages = pages;
  g_have = true;
  layAgain();
}

// As App::card_older of the PC's pointer.rs: one page more, one ask out at a
// time, and at the start only a line that says so.
void older() {
  if (!g_have || !*g_card->old || g_old == Old::Loading) return;
  if (is(g_card->old, "start")) {
    g_old = Old::Start;
  } else if (is(g_card->old, "full")) {
    g_old = Old::Full;
  } else {
    g_old = Old::Loading;
    g_oldAt = g.ms;
    g_pages++;
    char n[8];
    snprintf(n, sizeof(n), "%d", g_pages);
#if CHATQ_DEV
    if (!g_demo)
#endif
      cqlink::tcp::act("card", g_key, n);
  }
  layAgain();
  g_back = backMost();  // the line shows
}

void pick(int row) {
  g_row = row;
  strlcpy(g_key, snap().rows[row].key, sizeof(g_key));
  g_have = false;
  g_back = 0;
  g_asked = 0;
  g_look = 0;
  g_titleOf = 0;
  g_pressAt = 0;
  g_old = Old::More;
  g_pages = 0;
  g_atTop = false;
  g_feetN = 0;
  g_qTop = g_labelY = g_askY = -1;
  g_choice = 0;
  g_gauge = 0;
  choiceOpen();
}

void ask() {
  cqlink::tcp::act("card", g_key, "");
  g_asked = max<uint32_t>(g.ms, 1);
}

// what the second key is for this chat
const char* readName(const cqlink::Row& r) {
  if (r.acts & cqlink::kActContinue) return "CONTINUE";
  return r.acts & cqlink::kActUnread && !(r.acts & cqlink::kActRead) ? "UNREAD" : "READ";
}

bool can(const cqlink::Row& r, Key k) {
  switch (k) {
    case Key::Open: return r.acts & cqlink::kActOpen;
    case Key::Read: return r.acts & (cqlink::kActRead | cqlink::kActUnread | cqlink::kActContinue);
    case Key::Archive: return r.acts & cqlink::kActArchive;
    case Key::Delete: return r.acts & cqlink::kActDelete;
    default: return false;
  }
}

}  // namespace

// a key pressed goes out and back, as the PC's does
void keyPress(Key k) {
  g_pressed = k;
  g_pressAt = max<uint32_t>(g.ms, 1);
}

bool keyBlinks() { return g_pressAt && g.anim && g.ms - g_pressAt < 2 * kKeyBlink * kKeyBlinks; }

bool keyOut(Key k) { return k == g_pressed && keyBlinks() && (g.ms - g_pressAt) / kKeyBlink % 2 == 0; }

// As App::key_catch_up of the PC's pointer.rs: a slow pass takes a step of the blink at
// most, or it would be over before it is seen.
void keyTick() {
  static uint32_t last = 0;
  const uint32_t since = g.ms - last;
  if (g_pressAt && since > kKeyBlink && last - g_pressAt < 2 * kKeyBlink * kKeyBlinks) g_pressAt += since - kKeyBlink;
  last = g.ms;
}

void keyMoved(Key k, float x, float y) {
  static bool out = false;
  if (k != g_pressed || keyOut(k) == out) return;
  out = !out;
#if CHATQ_DEV
  trace::note("key %d %s at %lu ms", static_cast<int>(k), out ? "out" : "back", static_cast<unsigned long>(g.ms));
#endif
  glass::dirty(glass::Over, pen::area(x - 44, y - 44, 88, 70));
}

bool cardBegin() {
  g_card = static_cast<cqlink::Card*>(cqlink::psAlloc(sizeof(cqlink::Card)));
  g_items = static_cast<Item*>(cqlink::psAlloc(kLinesMost * sizeof(Item)));
  g_text = static_cast<char*>(cqlink::psAlloc(kTextMost));
  return g_card && g_items && g_text;
}

void cardOpen(int row) {
  pick(row);
  g_moving = false;
  ask();
}

void cardClose() {
  if (g_asked) cqlink::tcp::act("card-end", "", "");
  g_row = -1;
  g_key[0] = 0;
  g_have = false;
  choiceOpen();
}

// by its key: a snapshot may have moved the rows since g_row was found
const cqlink::Row* cardRow() {
  for (int i = 0; i < chats(); i++) {
    if (is(snap().rows[i].key, g_key)) return &snap().rows[i];
  }
  return nullptr;
}

bool cardTick() {
  // rows move from snapshot to snapshot: the key is what stays
  g_row = -1;
  for (int i = 0; i < chats() && g_row < 0; i++) {
    if (is(snap().rows[i].key, g_key)) g_row = i;
  }
  if (g_row < 0) return false;
  const cqlink::Row& r = snap().rows[g_row];

  const uint32_t before = g_seq;
#if CHATQ_DEV
  if (g_demo) {
    if (!g_have) came();
    if (g_old == Old::Loading && g.ms - g_oldAt > 800) {
      demoTalk(g_pages);
      came();
    }
  } else
#endif
  if (g_asked && cqlink::tcp::card(*g_card, g_seq) && (g_seq != before || !g_have)) {
    if (is(g_card->key, g_key)) came();
  }
  if (g_old == Old::Loading && g.ms - g_oldAt >= kOldMs) {
    g_old = Old::Failed;
    g_pages = g_card->pages;
    layAgain();
  }

  if (const uint32_t c = choiceTick(g_have ? g_card : nullptr, g_key); g_have && c != g_choice) {
    g_choice = c;
    layAgain();
  }
  // once a question, the card shows its top
  if (g_have && choiceOpens()) {
    g_back = g_backHeld = roundf(constrain(g_high - g_qTop - viewHigh(), 0.0f, backMost()));
    placed(true);
    glass::dirty(glass::Over);
  }
  if (const int px = static_cast<int>(lroundf(choiceGauge() * kAskW)); px != g_gauge) {
    g_gauge = px;
    dirtyChoices();
  }

  uint32_t h = kit::idOf(r.title) ^ kit::idOf(r.sign) * 3 ^ r.acts * 77u ^ chats() * 1031u ^ r.quiet * 8191u;
  h ^= static_cast<uint32_t>(!g_have && g_asked && g.ms - g_asked >= kLateMs) << 30;
  // the neighbours on the rim, whose signs may change under the same own row
  for (int j = -2; j <= 2; j++) {
    if (!j || !isChat(g_row + j)) continue;
    const cqlink::Row& o = snap().rows[g_row + j];
    h = h * 31 + (static_cast<uint32_t>(signOf(o)) << 1 | static_cast<uint32_t>(o.quiet));
  }
  if (h != g_look) {
    g_look = h;
    g_titleN = pen::wrap(&font_m, r.title, 224, 2, g_title, sizeof(g_title), g_titleAt);
    g_titleChars = 0;
    for (int i = 0; i < g_titleN; i++) {
      for (const char* p = g_title + g_titleAt[i]; *p; p++) g_titleChars += (*p & 0xC0) != 0x80;
    }
    if (const uint32_t of = kit::idOf(r.title) | 1; of != g_titleOf) {
      g_titleOf = of;
      g_titleFrom = g.ms;
    }
    glass::dirty(glass::Over);
  }
  if (const int out = typedAt(g_titleFrom, g_titleChars); out != g_titleOut) {
    g_titleOut = out;
    glass::dirty(glass::Over, pen::area(kHeadX + kTextIn - 2, 66, 230, 2 * kTitleLine + 6));
  }
  // the seconds of the line of now
  static uint32_t second = 0;
  if (g_have && g_card->from && g.m.utcMs / 1000 != second) {
    second = g.m.utcMs / 1000;
    const float y = talkTop() + g_labelY;  // where drawCard() puts it
    if (g_labelY >= 0 && y < kBottom) glass::dirty(glass::Over, pen::area(62, y, 296, min(28.0f, kBottom - y)));
  }
  for (const Button& b : kButtons) {
    const pen::Pt p = pen::at(191, b.deg);
    keyMoved(b.key, p.x, p.y);
  }
  return true;
}

void cardHold() {
  g_backHeld = g_back;
  g_moved = 0;
  g_atTop = g_have && g_back >= backMost() - 1;
}

void cardScroll(float dy) {
  if (g_atTop && dy > kOldPull) {
    g_atTop = false;
    older();
  }
  pull(g_backHeld + dy);
}

bool cardChoiceDown(float x, float y, uint32_t downAt) {
  if (!g_have || y < viewTop() || y > viewTop() + viewHigh()) return false;
  return choiceDown(x, y - talkTop(), downAt, viewTop() + (pinned() ? kPinned : 0) - talkTop());
}

bool cardNewest(float x, float y) {
  if (!jumps()) return false;
  if (fabsf(x - kJumpX - kJump / 2) > 30 || fabsf(y - kJumpY - kJump / 2) > 30) return false;
  pull(0);
  return true;
}

void cardMove(int rows) {
  if (!chats() || rows == g_moved) return;
  const int to = constrain(g_row + rows - g_moved, 0, chats() - 1);
  g_moved = rows;
  if (to == g_row) return;
  pick(to);
  g_moving = true;
}

// asked for only now: a finger running down the rim passes many
void cardLet() {
  if (g_moving) ask();
  g_moving = false;
}

bool keyAt(float x, float y, Key& k) {
  const cqlink::Row* r = cardRow();
  if (!r) return false;
  for (const Button& b : kButtons) {
    const pen::Pt p = pen::at(191, b.deg);
    if (hypotf(x - p.x, y - p.y) >= 34 || !can(*r, b.key)) continue;
    k = b.key;
    return true;
  }
  return false;
}

void cardAct(Key k) {
  const cqlink::Row* r = cardRow();
  if (!r || !can(*r, k)) return;
  keyPress(k);
  const char* verb = k == Key::Open ? "open" : k == Key::Archive ? "archive" : "delete";
  if (k == Key::Read) {
    verb = r->acts & cqlink::kActContinue ? "continue" : r->acts & cqlink::kActRead ? "read" : "unread";
  }
  cqlink::tcp::act(verb, g_key, "");
}

void drawCard(lv_layer_t* l) {
  const cqlink::Row* r = cardRow();
  if (!r) return;
  const Sign s = signOf(*r);

  // the project and, hung under it, its sign and the title, as the tracker has them
  static char name[cqlink::textSize(cqlink::kProjectChars)], line[sizeof(name) + 8];
  uint16_t at;
  strlcpy(name, r->project, sizeof(name));
  for (char* p = name; *p; p++) *p = toupper(*p);
  const pen::Mark m = is(r->mark, "panel") ? pen::Mark::Panel
                      : is(r->mark, "term") ? pen::Mark::Term
                      : is(r->mark, "run")  ? pen::Mark::Run
                                            : pen::Mark::None;
  if (pen::wrap(&font_m, name, kHeadW - 56, 1, line, sizeof(line), &at)) {
    pen::text(l, line, &font_m, kHeadX, 60, pen::kYellow);
    pen::mark(l, kHeadX + pen::width(&font_m, line) + 18, 53, m, pen::kYellow);
  }
  pen::crosshair(l, kHeadX + kHeadW, 54, 16);
  pen::sign(l, kHeadX + kBoxIn, 82, kBox, s, {}, r->quiet);
  int left = g_titleOut;
  for (int i = 0; i < g_titleN && left > 0; i++) {
    pen::text(l, typedPart(g_title + g_titleAt[i], left), &font_m, kHeadX + kTextIn, 88 + i * kTitleLine, pen::ink(s));
  }

  // the others, at the rim
  for (int j = -2; j <= 2; j++) {
    if (!isChat(g_row + j)) continue;
    const cqlink::Row& o = snap().rows[g_row + j];
    const float y = kC - 14 + j * kPitch, x = rimX(y) - 12;
    if (signOf(o) == Sign::Queue) pen::fill(l, x - 3, y - 3, 6, 6, pen::kGreen, j ? 140 : 255);
    else pen::sign(l, x, y, j ? 6.5f : 9.5f, signOf(o), {}, o.quiet);
    if (!j) pen::fill(l, x - 16, y - 8, 2, 16, pen::kCyan);
  }

  // the box
  const float y0 = boxTop();
  pen::Pt p[8];
  const int n = pen::cut(p, kX, y0, kW, kBottom - y0, 9, 0, 0, 0);
  pen::poly(l, p, n, 0x0E0E17, 224);
  pen::loop(l, p, n, 1.4f, pen::kFrame);
  pen::fill(l, kX + 9, y0, kW - 9, 2, pen::kFrame);
  if (!g_have) {
    if (g_asked && g.ms - g_asked >= kLateMs) {
      pen::text(l, "Could not read this chat", &font_m, kC - 22, 222, pen::kFaint, Al::Mid);
    } else {
      hourglass(l, kX + kW / 2, (y0 + kBottom) / 2, 5);
    }
  } else {
    const float vy = viewTop(), vh = viewHigh();
    const lv_area_t view = {static_cast<int32_t>(kX) + 2, static_cast<int32_t>(vy),
                            static_cast<int32_t>(kX + kW) - 3, static_cast<int32_t>(vy + vh) - 1};
    const lv_area_t whole = l->_clip_area;
    if (pen::narrow(l, view)) {
      drawBody(l, talkTop());
      // on the state's line, and at the view's top once that is scrolled past
      if (const char* hint = choiceHint(); hint && g_labelY >= 0) {
        const float line = talkTop() + g_labelY + 19, first = vy + 17;
        if (pinned()) pen::fill(l, kX + 2, vy, kW - 13, kPinned, kBoxRgb);
        pen::text(l, hint, &font_s, 356, max(line, first), is(hint, "sending...") ? 0x8FB3B0 : pen::kCyan, Al::Right);
      }
      const float most = backMost();
      if (most > 0) {
        const float th = max(20.0f, vh * vh / g_high), ty = vy + (vh - th) * (1 - g_back / most);
        pen::fill(l, kX + kW - 7, vy, 1, vh, 0x862B25, 150);
        pen::fill(l, kX + kW - 8, ty, 3, th, pen::kRed);
      }
      if (jumps()) {
        const int c = pen::cut(p, kJumpX, kJumpY, kJump, kJump, 6, 0, 6, 0);
        pen::poly(l, p, c, 0x0E0E17, 235);
        pen::loop(l, p, c, 1.4f, pen::kRed);
        const float mx = kJumpX + kJump / 2, my = kJumpY + kJump / 2;
        pen::line(l, {mx - 7.3f, my - 3.6f}, {mx, my + 3.6f}, 3, pen::kCyan);
        pen::line(l, {mx, my + 3.6f}, {mx + 7.3f, my - 3.6f}, 3, pen::kCyan);
      }
    }
    l->_clip_area = whole;
  }

  for (const Button& b : kButtons) {
    const pen::Pt q = pen::at(191, b.deg);
    const char* name = b.key == Key::Open      ? "OPEN"
                       : b.key == Key::Read    ? readName(*r)
                       : b.key == Key::Archive ? "ARCHIVE"
                                               : "DELETE";
    pen::key(l, q.x, q.y, b.key, name, keyOut(b.key) ? 0.1f : can(*r, b.key) ? 1 : 0.35f,
             g.held > 0 && g.heldKey == b.key ? g.held : 0);
  }
}

#if CHATQ_DEV
namespace {
void demoTalk(int pages) {
  cqlink::Card& c = *g_card;
  memset(&c, 0, sizeof(c));
  c.pages = pages;
  strlcpy(c.old, pages < 2 ? "more" : "start", sizeof(c.old));
  for (int i = pages * 10; i > 0; i--) {
    cqlink::Turn& t = c.turns[c.turnCount++];
    strlcpy(t.who, i % 2 ? "ai" : "me", sizeof(t.who));
    strlcpy(t.at, "13:40", sizeof(t.at));
    snprintf(t.text, sizeof(t.text), "Earlier message %d, long enough to take a second line.", i);
  }
  static const char* const kTalk[][3] = {
      {"ai", "14:02", "I can fold the tool calls into one line."},
      {"me", "14:03", "Do it. Keep the newest at the bottom."},
      {"tool", "", "5 calls \xC2\xB7 Read \xC2\xB7 Edit \xC3\x97" "3"},
      {"ai", "14:09", "Bubbles are in. They wrap at 226 px and keep their tail."},
      {"me", "14:10", "And the time beside them?"}};
  for (const auto& t : kTalk) {
    strlcpy(c.turns[c.turnCount].who, t[0], sizeof(c.turns[0].who));
    strlcpy(c.turns[c.turnCount].at, t[1], sizeof(c.turns[0].at));
    strlcpy(c.turns[c.turnCount++].text, t[2], sizeof(c.turns[0].text));
  }
  strlcpy(c.label, "NOW", sizeof(c.label));
  strlcpy(c.tone, "busy", sizeof(c.tone));
  strlcpy(c.tool, "Bash", sizeof(c.tool));
  strlcpy(c.what, "run the card tests", sizeof(c.what));
  c.from = g.m.utcMs - 65000;
}
}  // namespace

void cardDemo() {
  g_demo = true;
  demoTalk(0);
}

void cardAskDemo(int step, cqlink::Cards& cards) {
  choiceDemo(step, *g_card, cards, g_key);
  g_old = Old::More;
  came();
  cardTick();
  // 46: the hint's line well over the view
  if (step == 46) pull(g_high - viewHigh() - g_labelY - 120);
}
#endif

}  // namespace hud
