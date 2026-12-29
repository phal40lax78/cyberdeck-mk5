// One chat's card, Panel view's: its head stays, and under it the talk as
// bubbles, the newest at the foot, scrolled by the finger.
#include <math.h>

#include "../../link/mem.h"
#include "panel.h"

namespace hud {

namespace {

using panel::Hue;
using pen::Al;

// card() of the mock: the column of the talk, and where the last turn's gap
// ends. The state line's baseline is kStateY under that.
constexpr float kX = 66, kW = 334, kFoot = 369, kStateY = 13;
constexpr float kRuleX = kX + 14, kRuleW = kW - 28;
constexpr float kRuleY = 84, kTasksRuleY = 113;
constexpr float kTasksX = kX + 72;
constexpr float kBubbleW = 272, kLine = 20, kGap = 13;
constexpr int kTalkW = 252;  // a bubble's words
constexpr float kChipH = 23, kChipIn = 9, kChipGap = 8;
// the round glass's width where each line stands, less its margin
constexpr int kProjectW = 236, kTitleW = 298, kStateW = 192;
// the words' own strip: what slides
constexpr int32_t kTalkX1 = 40, kTalkX2 = 425, kGlassEnd = 465;
// of each its lines, bubble and time; and the questions asked, waiting and answered
constexpr int kLinesMost = cqlink::kTurns * 18 + 2 + kChoiceSets * cqlink::kQuestions * (kChoiceLines + 2);
constexpr size_t kTextMost = 150000;
constexpr int kTurnLines = 16;       // of one turn
constexpr uint32_t kLateMs = 5000;   // no answer from the PC by then
constexpr uint32_t kOldMs = 20000;   // nor earlier messages: OLDER_WAIT of the PC's app.rs
constexpr float kOldPull = 36;       // a pull at the top this long asks for them
// the button back to the newest: where Character view's card has it, looking as the PC's Panel view's
constexpr float kJump = 32, kJumpX = 328, kJumpY = 288;
constexpr char kDot[] = " \xC2\xB7 ";
// the bubble of a question's choices, as wide as the PC's, and its lines
constexpr float kAskW = 290, kAskX = kX + kW - kAskW, kAbout = 15, kWhyLine = 18;
constexpr float kPinned = 23;  // the hint's strip at the view's top

enum class What : uint8_t { Text, Bubble, Chip, Rule, Ask };
struct Item {
  What what;
  bool mine;  // Bubble; Text: in the heavier letter
  bool small;   // Text: in the descriptions' letter
  uint8_t set;  // Ask: 0 the waiting one, else an answered one
  Al al;
  int16_t x;
  int32_t y;  // sixty long turns are past 32767
  int16_t w, h;
  uint32_t panel::Hue::*rgb;  // Text and Rule
  const char* text;
};

cqlink::Card* g_card = nullptr;
Item* g_items = nullptr;
char* g_text = nullptr;
int g_n = 0;
size_t g_used = 0;
float g_high = 0;     // of all the turns
float g_back = 0;     // how far it is pulled down, 0 at the newest
float g_backHeld = 0;
bool g_have = false;  // g_card is this chat's
uint32_t g_seq = 0, g_asked = 0;
char g_key[cqlink::kKeySize] = "";
int g_row = -1;
uint32_t g_look = 0;

// a waiting question (hud_choice.cpp), as laid out; in the talk's y, -1 for none
float g_qTop = -1;    // its first words
float g_labelY = -1;  // the line of what goes on now, the hint's too
float g_askY = -1;    // its bubble
float g_askH = 0;
uint32_t g_choice = 0;  // what choiceTick() said of the layout
int g_gauge = 0;        // the pixels of the gauge drawn
// font_xs has ASCII only: the rest of a description comes from font_s and its own fallback
lv_font_t g_about;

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

// the head's lines and the state's, each cut to its room
char g_project[cqlink::textSize(cqlink::kProjectChars) + 4];
char g_title[cqlink::textSize(cqlink::kTitleChars) + 4];
char g_tasks[cqlink::textSize(cqlink::kTodoChars) + 32];  // "": no todos, no line
char g_now[cqlink::textSize(cqlink::kToolChars) + cqlink::textSize(cqlink::kWhatChars) + 4];
#if CHATQ_DEV
bool g_demo = false;
void demoTalk(int pages);
#endif

bool is(const char* a, const char* b) { return !strcmp(a, b); }

void oneLine(const lv_font_t* f, const char* s, int w, char* out, size_t cap) {
  uint16_t at;
  if (!pen::wrap(f, s, w, 1, out, cap, &at)) out[0] = 0;
}

const char* keep(const char* s, size_t n) {
  if (g_used + n + 1 > kTextMost) return "";
  char* at = g_text + g_used;
  memcpy(at, s, n);
  at[n] = 0;
  g_used += n + 1;
  return at;
}

Item* add(What what, float x, float y, uint32_t Hue::*rgb, const char* text = "", Al al = Al::Left) {
  if (g_n >= kLinesMost) return nullptr;
  g_items[g_n] = {what, false, false, 0, al, static_cast<int16_t>(x), static_cast<int32_t>(y), 0, 0, rgb, text};
  return &g_items[g_n++];
}

// some of a chip's words; where the next begin
float word(const char* s, size_t n, uint32_t Hue::*rgb, float x, float y) {
  const char* t = keep(s, n);
  Item* it = add(What::Text, x, y, rgb, t);
  if (it) it->mine = rgb == &Hue::text;  // a tool's name
  return x + pen::width(&font_s, t);
}

// A call, or a run of them ("5 calls . Read . Edit x3"): the tools' names
// bright, the rest dim.
void chip(const char* text, float y) {
  char line[cqlink::textSize(64)];
  oneLine(&font_s, text, static_cast<int>(kBubbleW - 2 * kChipIn - kChipGap), line, sizeof(line));
  Item* box = add(What::Chip, kX, y, nullptr);
  const float base = y + 17;
  float x = kX + kChipIn;
  const size_t digits = strspn(line, "0123456789");
  if (digits && !strncmp(line + digits, " calls", 6)) {
    const char* dot = strstr(line, kDot);
    x = word(line, dot ? dot - line : strlen(line), &Hue::dim, x, base);
    while (dot) {
      const char* t = dot + strlen(kDot);
      x = word(dot, strlen(kDot), &Hue::dim, x, base);
      dot = strstr(t, kDot);
      const char* end = dot ? dot : t + strlen(t);
      const char* space = static_cast<const char*>(memchr(t, ' ', end - t));
      x = word(t, (space ? space : end) - t, &Hue::text, x, base);
      if (space) x = word(space, end - space, &Hue::dim, x, base);
    }
  } else {
    const char* space = strchr(line, ' ');
    x = word(line, space ? space - line : strlen(line), &Hue::text, x, base);
    if (space) x = word(space + 1, strlen(space + 1), &Hue::dim, x + kChipGap, base);
  }
  if (box) box->w = x + kChipIn - kX, box->h = kChipH;
}

// The head's todo count and the state line's words.
void layHead() {
  const cqlink::Card& c = *g_card;
  int done = 0;
  const char* doing = "";
  for (int i = 0; i < c.todoCount; i++) {
    if (is(c.todos[i].state, "done")) done++;
    else if (!*doing && is(c.todos[i].state, "doing")) doing = c.todos[i].text;
  }
  g_tasks[0] = 0;
  if (c.todoCount) {
    char all[sizeof(g_tasks)];
    snprintf(all, sizeof(all), "%d of %d%s%s", done, c.todoCount, *doing ? kDot : "", doing);
    oneLine(&font_s, all, static_cast<int>(kRuleX + kRuleW - kTasksX), g_tasks, sizeof(g_tasks));
  }
  char all[sizeof(g_now)];
  snprintf(all, sizeof(all), "%s%s%s", c.tool, *c.tool && *c.what ? " " : "", c.what);
  oneLine(&font_s, all, kStateW, g_now, sizeof(g_now));
}

// a message of the chat's or of mine at `y`, of at most `most` lines; where the next begins
float message(bool me, const char* when, const char* text, int most, float y) {
  static char lines[3000];
  uint16_t at[kChoiceLines];
  const int n = pen::wrap(&font_s, text, kTalkW, most, lines, sizeof(lines), at);
  if (!n) return y;
  const float h = n * kLine + 10, x = me ? kX + kW - kBubbleW : kX;
  if (Item* b = add(What::Bubble, x, y, nullptr)) b->w = kBubbleW, b->h = h, b->mine = me;
  for (int k = 0; k < n; k++) {
    add(What::Text, x + 10, y + kLine + k * kLine, &Hue::text, keep(lines + at[k], strlen(lines + at[k])));
  }
  if (*when) add(What::Text, me ? x - 6 : x + kBubbleW + 6, y + h - 3, &Hue::faint, when, me ? Al::Right : Al::Left);
  return y + h + kGap;
}

// A set's questions as Claude's words, never cut; where the next begins.
float questions(int set, float y) {
  char at[24] = "";
  if (const int64_t ms = choiceAsked(set)) kit::whenText(at, sizeof(at), ms, g.m.utcMs, g.m.tz);
  const char* when = *at && choiceCount(set) ? keep(at, strlen(at)) : "";
  for (int i = 0; i < choiceCount(set); i++) y = message(false, when, choiceQuestion(set, i), kChoiceLines, y);
  return y;
}

const ChoiceBubble* choices(int set, float y) {
  static const ChoiceStyle kStyle = {&font_s, &g_about, kAskX, kAskW, kLine, kAbout, 16};
  const ChoiceBubble* b = choiceLay(set, kStyle, y);
  if (!b) return nullptr;
  if (Item* it = add(What::Ask, kAskX, y, nullptr)) it->w = kAskW, it->h = b->h, it->set = set;
  return b;
}

// The talk's lines, from its top. Drawing then only moves and clips them.
void layOut() {
  g_n = 0;
  g_used = 0;
  float y = 0;
  static char lines[2200];
  uint16_t at[kTurnLines];
  const cqlink::Card& c = *g_card;
  g_feetN = 0;
  layHead();
  g_qTop = g_labelY = g_askY = -1;
  choiceLayBegin();
  if (g_old != Old::More) {
    add(What::Text, kX, y + 18, &Hue::faint,
        g_old == Old::Loading  ? "Loading earlier messages\xE2\x80\xA6"
        : g_old == Old::Failed ? "Could not read them. Pull to try again."
        : g_old == Old::Start  ? "Start of chat"
                               : "The rest is on the PC");
    y += 28;
  }
  if (!c.turnCount) {
    add(What::Text, kX, y + 18, &Hue::faint, "No messages yet");
    y += 28;
  }
  for (int i = 0; i < c.turnCount; i++) {
    const cqlink::Turn& t = c.turns[i];
    if (!*t.text) continue;
    const float from = y;
    if (const int set = choiceAnswered(i); set > 0) {  // the turn that answered: the ticked bubble
      y = questions(set, y);
      if (const ChoiceBubble* b = choices(set, y)) {
        if (*t.at) add(What::Text, kAskX - 6, y + b->h - 3, &Hue::faint, t.at, Al::Right);
        y += b->h + kGap;
      }
      else y = message(true, t.at, t.text, kTurnLines, y);
    } else if (is(t.who, "tool")) {
      y -= 3;
      chip(t.text, y);
      y += 30;
    } else if (is(t.who, "note")) {
      // the PC's note_line: its words and time in the middle, a rule each side
      static char all[sizeof(cqlink::Turn::text) + sizeof(cqlink::Turn::at) + sizeof(kDot)];  // too big for the stack
      snprintf(all, sizeof(all), "%s%s%s", t.text, *t.at ? kDot : "", t.at);
      const int n = pen::wrap(&font_s, all, static_cast<int>(kBubbleW), 2, lines, sizeof(lines), at);
      for (int k = 0; k < n; k++) {
        add(What::Text, kC, y + 15 + k * kLine, &Hue::faint, keep(lines + at[k], strlen(lines + at[k])), Al::Mid);
      }
      const float side = n == 1 ? (kRuleW - pen::width(&font_s, lines)) / 2 - 6 : 0;
      if (side >= 1) {
        for (float x : {kRuleX, kRuleX + kRuleW - side}) {
          if (Item* r = add(What::Rule, x, y + 10, &Hue::accent)) r->w = side;
        }
      }
      y += n * kLine + kGap;
    } else {
      y = message(is(t.who, "me"), t.at, t.text, kTurnLines, y);
    }
    if (y == from) continue;
    g_feet[g_feetN++] = {kit::idOf(t.text) ^ kit::idOf(t.at) * 3, y};
  }
  if (choiceShown()) {
    g_qTop = y;
    y = questions(0, y);
    g_labelY = y;
    y += 24;
    if (const ChoiceBubble* b = choices(0, y)) {
      g_askY = y;
      g_askH = b->h;
      y += b->h + 8;
    }
    // why it cannot be sent, or went wrong, under it at the right
    static char why[600];
    uint16_t whyAt[kTurnLines];
    const int n = pen::wrap(&g_about, choiceWhy(), static_cast<int>(kAskW), 4, why, sizeof(why), whyAt);
    for (int k = 0; k < n; k++, y += kWhyLine) {
      if (Item* it = add(What::Text, kAskX + kAskW, y + 14, &Hue::dim, keep(why + whyAt[k], strlen(why + whyAt[k])),
                         Al::Right)) {
        it->small = true;
      }
    }
  }
  g_high = y;
}

// The choices' bubble, sent shaped; the waiting one's gauge fills it left to right.
void drawChoices(lv_layer_t* l, const Item& it, float y) {
  panel::bubble(l, it.x, y, it.w, it.h, panel::Bubble::Mine);
  if (const float held = it.set ? 0 : choiceGauge(); held > 0) {
    const float gx = it.x + max(6.0f, it.w * held), gy = y + it.h;
    const pen::Pt g[5] = {{static_cast<float>(it.x), y}, {gx, y}, {gx, gy}, {it.x + 6.0f, gy}, {static_cast<float>(it.x), gy - 6}};
    pen::poly(l, g, 5, panel::hue.accent, 88);
  }
  const ChoiceBubble& b = *choiceBubble(it.set);
  for (int i = 0; i < b.count; i++) {
    const ChoiceBit& c = b.bits[i];
    const float at = y + c.y;
    if (at > l->_clip_area.y2 + 30 || at < l->_clip_area.y1 - 30) continue;
    const uint32_t rgb = c.ink == ChoiceInk::Bright ? panel::hue.text : c.ink == ChoiceInk::Dim ? panel::hue.dim
                                                            : panel::blend(panel::hue.dim, panel::hue.faint, 0.5f);
    if (c.mark) pen::pick(l, c.x, at, c.multi, c.on, c.on ? panel::hue.accent : rgb, panel::hue.frame);
    else pen::text(l, c.text, c.about ? &g_about : &font_s, c.x, at, rgb);
  }
}

void drawBody(lv_layer_t* l, float top) {
  for (int i = 0; i < g_n; i++) {
    const Item& it = g_items[i];
    const float y = top + it.y;
    if (y > l->_clip_area.y2 + 30 || y + it.h < l->_clip_area.y1 - 30) continue;
    switch (it.what) {
      case What::Text:
        if (it.mine) panel::bold(l, it.text, &font_s, it.x, y, panel::hue.*(it.rgb), it.al);
        else pen::text(l, it.text, it.small ? &g_about : &font_s, it.x, y, panel::hue.*(it.rgb), it.al);
        break;
      case What::Bubble:
        panel::bubble(l, it.x, y, it.w, it.h, it.mine ? panel::Bubble::Mine : panel::Bubble::Theirs);
        break;
      case What::Chip:
        panel::rrFill(l, it.x, y, it.w, it.h, 2, panel::hue.ghost.rgb, panel::hue.ghost.o);
        panel::rrLine(l, it.x, y, it.w, it.h, 2, 1.3f, panel::hue.edge.rgb, panel::hue.edge.o);
        break;
      case What::Rule: panel::rrFill(l, it.x, y, it.w, 1.4f, 0, panel::hue.edge.rgb, panel::hue.edge.o); break;
      case What::Ask: drawChoices(l, it, y); break;
    }
  }
}

// the words' top: under the TASKS line's rule, or under the first one with no todos
int32_t viewTop() { return static_cast<int32_t>(g_have && *g_tasks ? kTasksRuleY : kRuleY) + 2; }
float viewHigh() { return kFoot - viewTop() - 4; }
float backMost() { return g_have ? max(0.0f, g_high - viewHigh()) : 0; }
// where the talk's first line stands on the glass
float talkTop() { return kFoot - g_high + g_back; }

// the hint's line has gone over the view's top: it stays there, covering what is under it
bool pinned() { return choiceHint() && g_labelY >= 0 && talkTop() + g_labelY + kStateY < viewTop() + 17.0f; }

// the choices stand somewhere else on the glass
void placed(bool pulled) { choicePlaced(g_askY >= 0 ? talkTop() + g_askY : NAN, pulled); }

// the button back to the newest: not while any of a waiting question is in view, over its rows
bool jumps() {
  if (!g_have || g_back <= 0.5f) return false;
  return g_qTop < 0 || talkTop() + g_qTop >= kFoot;
}

void dirtyChoices() {
  if (g_askY < 0) return;
  const float top = max<float>(viewTop(), talkTop() + g_askY), end = min<float>(kGlassEnd, talkTop() + g_askY + g_askH + 6);
  if (end > top) glass::dirty(glass::Over, pen::area(kAskX, top, kAskW + 8, end - top));
}

void pull(float to) {
  to = roundf(constrain(to, 0.0f, backMost()));
  if (to == g_back) return;
  const int down = static_cast<int>(lroundf(to - g_back));
  const bool whole = g_back != roundf(g_back);  // laid out anew, it may lie between two rows
  g_back = to;
  placed(true);
  const lv_area_t talk = {kTalkX1, viewTop(), kTalkX2, kGlassEnd};
  // a gauge that was cut short would slide with the talk
  if (whole || g_gauge) return glass::dirty(glass::Over, talk);
  // the talk moves, the arrow over it does not
  glass::slide(glass::Over, talk, down);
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

}  // namespace

bool cardBegin() {
  g_about = font_xs;
  g_about.fallback = &font_s;
  g_card = static_cast<cqlink::Card*>(cqlink::psAlloc(sizeof(cqlink::Card)));
  g_items = static_cast<Item*>(cqlink::psAlloc(kLinesMost * sizeof(Item)));
  g_text = static_cast<char*>(cqlink::psAlloc(kTextMost));
  return g_card && g_items && g_text;
}

void cardOpen(int row) {
  pick(row);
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

  uint32_t h = kit::idOf(r.title) ^ kit::idOf(r.project) * 3 ^ panel::tone(r) * 77u;
  h ^= static_cast<uint32_t>(!g_have && g_asked && g.ms - g_asked >= kLateMs) << 30;
  if (h != g_look) {
    g_look = h;
    oneLine(&font_m, r.project, kProjectW, g_project, sizeof(g_project));
    oneLine(&font_s, r.title, kTitleW, g_title, sizeof(g_title));
    glass::dirty(glass::Over);
  }
  return true;
}

void cardHold() {
  g_backHeld = g_back;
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
  if (!g_have || y < viewTop() || y > kGlassEnd) return false;
  return choiceDown(x, y - talkTop(), downAt, viewTop() + (pinned() ? kPinned : 0) - talkTop());
}

bool cardNewest(float x, float y) {
  if (!jumps()) return false;
  if (fabsf(x - kJumpX - kJump / 2) > 30 || fabsf(y - kJumpY - kJump / 2) > 30) return false;
  pull(0);
  return true;
}

void drawCard(lv_layer_t* l) {
  pen::fill(l, 0, 0, 466, 466, panel::hue.frame);
  const cqlink::Row* r = cardRow();
  if (!r) return;

  panel::bold(l, g_project, &font_m, kC, 50, panel::hue.accent, Al::Mid);
  pen::text(l, g_title, &font_s, kC, 73, panel::hue.text, Al::Mid);
  panel::rrFill(l, kRuleX, kRuleY, kRuleW, 1.4f, 0, panel::hue.edge.rgb, panel::hue.edge.o);
  if (!g_have) {
    const bool late = g_asked && g.ms - g_asked >= kLateMs;
    pen::text(l, late ? "Could not read this chat" : "Reading...", &font_m, kC, 222, panel::hue.faint, Al::Mid);
    return;
  }
  if (*g_tasks) {
    panel::bold(l, "TASKS", &font_xs, kRuleX, 104, panel::hue.faint);
    pen::text(l, g_tasks, &font_s, kTasksX, 104, panel::hue.text);
    panel::rrFill(l, kRuleX, kTasksRuleY, kRuleW, 1.4f, 0, panel::hue.edge.rgb, panel::hue.edge.o);
  }

  const lv_area_t whole = l->_clip_area;
  if (pen::narrow(l, {0, viewTop(), kGlassEnd, kGlassEnd})) {
    const float top = talkTop();
    drawBody(l, top);
    const char* label = g_card->label;
    const char* hint = choiceHint();
    if (*label) {
      // under the talk, or over a waiting question's choices
      const float y = top + (g_labelY >= 0 ? g_labelY : g_high) + kStateY;
      // the PC's word for a wait is WAITS, the mock's WAITING
      panel::bold(l, is(label, "WAITS") ? "WAITING" : label, &font_s, kC - 34, y, panel::tone(*r), Al::Right);
      // the question says the call already, and the hint has the row's right end
      if (!choiceSaysCall(g_card->tool) && !hint) pen::text(l, g_now, &font_s, kC - 24, y, panel::hue.faint);
    }
    // on the state's line, and at the view's top once that is scrolled past
    if (hint && g_labelY >= 0) {
      const float line = top + g_labelY + kStateY, first = viewTop() + 17.0f;
      if (pinned()) pen::fill(l, 0, viewTop(), kGlassEnd, kPinned, panel::hue.frame);
      pen::text(l, hint, &font_s, kX + kW - 2, max(line, first), is(hint, "sending...") ? panel::hue.dim : panel::hue.accent,
                Al::Right);
    }
    if (jumps()) {
      panel::rrFill(l, kJumpX, kJumpY, kJump, kJump, 7.5f, panel::hue.frame, 235);
      panel::rrLine(l, kJumpX, kJumpY, kJump, kJump, 7.5f, 1.4f, panel::hue.accent);
      const float mx = kJumpX + kJump / 2, my = kJumpY + kJump / 2;
      pen::line(l, {mx - 7.3f, my - 3.6f}, {mx, my + 3.6f}, 3, panel::hue.text);
      pen::line(l, {mx, my + 3.6f}, {mx + 7.3f, my - 3.6f}, 3, panel::hue.text);
    }
  }
  l->_clip_area = whole;
}

#if CHATQ_DEV
namespace {
// the mock's card
void demoTalk(int pages) {
  cqlink::Card& c = *g_card;
  memset(&c, 0, sizeof(c));
  c.pages = pages;
  strlcpy(c.old, pages < 2 ? "more" : "start", sizeof(c.old));
  for (int i = 0; i < 4; i++) {
    cqlink::Todo& t = c.todos[c.todoCount++];
    strlcpy(t.state, i < 3 ? "done" : "doing", sizeof(t.state));
    strlcpy(t.text, "Update the tests", sizeof(t.text));
  }
  for (int i = pages * 10; i > 0; i--) {
    cqlink::Turn& t = c.turns[c.turnCount++];
    strlcpy(t.who, i % 2 ? "ai" : "me", sizeof(t.who));
    strlcpy(t.at, "13:40", sizeof(t.at));
    snprintf(t.text, sizeof(t.text), "Earlier message %d, long enough to take a second line.", i);
  }
  static const char* const kTalk[][3] = {
      {"me", "14:02", "The total is a cent off on some orders. Find out why and fix it."},
      {"ai", "14:03", "I can reproduce it: three lines at 0.335 add up to 1.02, not 1.01. Looking at the order total now."},
      {"tool", "", "Read src/cart/total.ts"},
      {"me", "14:06", "Add a test for it too."},
      {"ai", "14:09",
       "Each line is rounded before the sum. Shall I round once, at the total, or keep the invoice's line rounding?"}};
  for (const auto& t : kTalk) {
    strlcpy(c.turns[c.turnCount].who, t[0], sizeof(c.turns[0].who));
    strlcpy(c.turns[c.turnCount].at, t[1], sizeof(c.turns[0].at));
    strlcpy(c.turns[c.turnCount++].text, t[2], sizeof(c.turns[0].text));
  }
  strlcpy(c.label, "WAITS", sizeof(c.label));
  strlcpy(c.tone, "wait", sizeof(c.tone));
  strlcpy(c.what, "asks which rounding to keep", sizeof(c.what));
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
