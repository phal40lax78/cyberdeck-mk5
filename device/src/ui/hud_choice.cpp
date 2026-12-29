// A waiting question's choices in the chat's card, all of it but the drawing:
// which question stands there, what is ticked, the hold that sends, what is
// said of it, and the answered one. hud_card.cpp and panel/card.cpp lay their
// talk with choiceLay() and draw its bits. An answer goes by hud_answer.cpp's
// sealing and record, so a question answered on one page is sent on the other.
// Card text is drawn and never logged. As native/overlay/src/app/choice.rs and
// card/ask.rs on the PC.
#include <math.h>

#include "../link/mem.h"
#include "hud_in.h"

namespace hud {

namespace {

constexpr uint32_t kSendMs = 800;    // held this long, the answer goes
constexpr uint32_t kGaugeMs = 150;   // a press this short is a tap: no gauge yet
constexpr uint32_t kTakeMs = 15000;  // taken, and the talk never says so
constexpr int kBits = 1500;          // four questions of four long choices, and the answered ones
constexpr size_t kTextMost = 64000;
constexpr int kRows = cqlink::kQuestions * cqlink::kOptions;
constexpr float kPad = 5;                            // over the first line and under the last
constexpr float kLeadX = 10, kMarkX = 17, kWordsX = 32;  // from the bubble's left
constexpr const char* kNotTaken = "Not accepted. Answer at the PC.";

enum class Kind : uint8_t { None, Live, Sent, Shown };  // of cards.ask, answered and gone from it, the card's own

// one answered from here, or from the Question page while its card was up
struct Rec {
  uint32_t id;     // the alert's, 0: free
  uint32_t at;     // when this kept it
  uint32_t taken;  // when its card was found gone, 0 while it is there; once done, when that was
  bool done;       // the talk says it: `turnAt` is that turn's time
  int before;      // turns that said these words already, -1 before the card is read
  int turn;        // the one drawn as its bubble, -1 for none
  uint8_t picks[cqlink::kQuestions];
  char key[cqlink::kKeySize];
  char turnAt[cqlink::textSize(cqlink::kLabelChars)];
  char refused[cqlink::textSize(cqlink::kSayChars)];  // said after its card was gone, "" for not
  cqlink::ShownAsk ask;
};

struct Ticks {
  uint32_t qh;  // 0: free
  uint8_t picks[cqlink::kQuestions];
};

struct Row {
  float y0, y1;  // in the talk
  uint8_t q, o;
};

Rec* g_recs = nullptr;  // kChoiceSets - 1
cqlink::ShownAsk* g_now = nullptr;
ChoiceBit* g_bits = nullptr;
char* g_text = nullptr;
int g_n = 0;
size_t g_used = 0;
Ticks g_ticks[8] = {};
int g_tickNext = 0;

Kind g_kind = Kind::None;
uint32_t g_id = 0;  // the alert's, of Live and Sent
uint32_t g_qh = 0;  // the question's own, of Live and Sent
uint32_t g_is = 0;  // the question shown: another is copied anew
uint32_t g_opened = 0;
bool g_canAnswer = false;
bool g_part = false;  // some of it cannot be shown
uint32_t g_armAt = 0;
float g_placed = NAN;  // where the bubble stands on the glass
char g_say[cqlink::textSize(cqlink::kSayChars)] = "";

// card text passes through these: wiped with the rest (choiceForget)
constexpr size_t kJoinedMost = cqlink::kOptions * (cqlink::textSize(120) + 2);
char g_joined[kJoinedMost], g_want[kJoinedMost], g_line[sizeof(cqlink::Turn::text)];
char g_wrap[1600];
char g_notTaken[sizeof(cqlink::AskCard::why) + 16];

ChoiceBubble g_bubbles[kChoiceSets] = {};
ChoiceStyle g_style = {};  // the waiting bubble's, for the finger
float g_bubbleY = 0;       // its top in the talk, -1 with none
bool g_laid = false;
Row g_rows[kRows];
int g_rowCount = 0;

struct {
  bool on, live;  // it came down on the bubble; and it may still tick or send
  int row;        // of g_rows, -1 between them
} g_press = {};
float g_gauge = 0;
#if CHATQ_DEV
float g_demoGauge = 0;
#endif

const cqlink::Card* g_read = nullptr;  // the card up, once it is read

const cqlink::AskCard* askById(uint32_t id) {
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(snap(), cards(), all);
  for (int i = 0; i < n; i++) {
    if (all[i].kind == kit::AlertKind::Question && all[i].id == id) return &cards().ask[all[i].index];
  }
  return nullptr;
}

uint32_t idOfAsk(const cqlink::Cards& c, int index) {
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(snap(), c, all);
  for (int i = 0; i < n; i++) {
    if (all[i].kind == kit::AlertKind::Question && all[i].index == index) return all[i].id;
  }
  return 0;
}

uint32_t textsOf(const cqlink::Question* q, int count) {
  uint32_t h = 2166136261u;
  for (int i = 0; i < count; i++) h = (h ^ kit::idOf(q[i].text)) * 16777619u;
  return h ? h : 1;
}

uint8_t* ticksOf(uint32_t qh) {
  for (Ticks& t : g_ticks) {
    if (t.qh == qh) return t.picks;
  }
  Ticks& t = g_ticks[g_tickNext++ % (sizeof(g_ticks) / sizeof(*g_ticks))];
  t = {qh, {}};
  return t.picks;
}

Rec* recOf(uint32_t id) {
  for (int i = 0; i < kChoiceSets - 1; i++) {
    if (g_recs[i].id == id) return &g_recs[i];
  }
  return nullptr;
}

const cqlink::ShownAsk& setOf(int set) { return set ? g_recs[set - 1].ask : *g_now; }

const uint8_t* picksOf(int set) {
  static const uint8_t none[cqlink::kQuestions] = {};
  if (set) return g_recs[set - 1].picks;
  if (g_kind == Kind::Live) {
    if (const Sent* s = answerSent(g_id)) return s->picks;
    return ticksOf(g_qh);
  }
  if (g_kind == Kind::Sent) {
    if (const Rec* r = recOf(g_id)) return r->picks;
  }
  return none;
}

bool hasOptions(const cqlink::ShownAsk& a) {
  for (int i = 0; i < a.count; i++) {
    if (a.q[i].optionCount) return true;
  }
  return false;
}

bool everyHasOptions(const cqlink::ShownAsk& a) {
  for (int i = 0; i < a.count; i++) {
    if (!a.q[i].optionCount) return false;
  }
  return a.count > 0;
}

bool ready() {
  const uint8_t* p = picksOf(0);
  for (int i = 0; i < g_now->count; i++) {
    if (!p[i]) return false;
  }
  return g_now->count > 0;
}

// runs of blanks as one, none at the ends
void squash(const char* s, size_t n, char* out, size_t cap) {
  size_t at = 0;
  bool gap = false;
  for (size_t i = 0; i < n && at + 2 < cap; i++) {
    if (isspace(static_cast<unsigned char>(s[i]))) {
      gap = at > 0;
      continue;
    }
    if (gap) out[at++] = ' ';
    gap = false;
    out[at++] = s[i];
  }
  out[at] = 0;
}

constexpr char kEllipsis[] = "\xE2\x80\xA6";

bool endsCut(const char* s) {
  const size_t n = strlen(s);
  return n >= 3 && !strcmp(s + n - 3, kEllipsis);
}

// the PC cut this turn: it is as long as one may be and ends in an ellipsis
bool cutTurn(const char* s) {
  size_t chars = 0;
  for (const char* p = s; *p; p++) chars += (*p & 0xC0) != 0x80;
  return chars == cqlink::kTurnChars && endsCut(s);
}

// Whether `line` is the labels picked of `of`, joined by ", ". A label the PC cut
// stands for whatever follows its stem; a line of a cut turn may stop anywhere.
bool lineSays(const char* line, const cqlink::Question& of, uint8_t picks, bool cut) {
  const char* p = line;
  bool first = true, open = false;  // open: the last label was cut, its tail is still to pass
  for (int o = 0; o < of.optionCount; o++) {
    if (!(picks >> o & 1)) continue;
    squash(of.o[o].label, strlen(of.o[o].label), g_joined, sizeof(g_joined));
    size_t n = strlen(g_joined);
    const bool part = endsCut(g_joined);
    if (part) g_joined[n -= 3] = 0;
    if (!first) {
      if (open) {
        snprintf(g_want, sizeof(g_want), ", %s", g_joined);
        const char* next = strstr(p, g_want);
        if (!next) return cut;
        p = next;
      }
      if (strncmp(p, ", ", 2)) return cut && !strncmp(", ", p, strlen(p));
      p += 2;
    }
    if (strncmp(p, g_joined, n)) return cut && !strncmp(g_joined, p, strlen(p));
    p += n;
    first = false;
    open = part;
  }
  return !first && (open || !*p);
}

// Whether a turn's words are the answer `r` holds: a line a question, the labels
// picked joined by ", " (answers_of() in native/overlay/collect/src/card/tail.rs).
bool says(const cqlink::Turn& t, const Rec& r) {
  if (strcmp(t.who, "me") || !r.ask.count) return false;
  const bool cut = cutTurn(t.text);
  const size_t len = strlen(t.text) - (cut ? 3 : 0);
  const char* at = t.text;
  for (int q = 0; q < r.ask.count; q++) {
    if (!at) return cut;
    const char* end = static_cast<const char*>(memchr(at, '\n', t.text + len - at));
    squash(at, (end ? end : t.text + len) - at, g_line, sizeof(g_line));
    if (!lineSays(g_line, r.ask.q[q], r.picks[q], cut && !end)) return false;
    at = end ? end + 1 : nullptr;
  }
  return !at;
}

int saidTimes(const cqlink::Card* c, const Rec& r) {
  int n = 0;
  for (int i = 0; c && i < c->turnCount; i++) n += says(c->turns[i], r);
  return n;
}

// Keeps what went, for the bubble to stand until the talk says it.
void keepSent(uint32_t id, const char* key, const uint8_t* picks) {
  if (recOf(id)) return;
  Rec* to = &g_recs[0];
  for (int i = 0; i < kChoiceSets - 1 && to->id; i++) {
    if (!g_recs[i].id || static_cast<int32_t>(g_recs[i].at - to->at) < 0) to = &g_recs[i];
  }
  to->id = id;
  to->at = g.ms;
  to->taken = 0;
  to->done = false;
  to->turn = -1;
  memcpy(to->picks, picks, sizeof(to->picks));
  strlcpy(to->key, key, sizeof(to->key));
  to->turnAt[0] = 0;
  to->refused[0] = 0;
  to->ask = *g_now;
  to->before = g_read ? saidTimes(g_read, *to) : -1;
}

// The records of this chat: refused ones go, taken ones find their turn.
void tendRecs(const char* key) {
  for (int i = 0; i < kChoiceSets - 1; i++) {
    Rec& r = g_recs[i];
    r.turn = -1;
    if (!r.id || strcmp(r.key, key)) continue;
    if (!r.done) {
      if (askById(r.id)) {
        r.taken = 0;
        if (!answerSent(r.id)) r.id = 0;
      } else {
        if (!r.taken) r.taken = max<uint32_t>(g.ms, 1);
        // refused, and its card gone already: said under the bubble all the same
        if (const char* say = answerSettle(r.id, nullptr)) {
          strlcpy(r.refused, *say ? say : kNotTaken, sizeof(r.refused));
        }
      }
      if (!r.id || !g_read) continue;
      // read only now: the turns that said it before are counted while the card waits
      if (r.before < 0) {
        if (r.taken) {
          r.id = 0;
          continue;
        }
        r.before = saidTimes(g_read, r);
      }
      if (saidTimes(g_read, r) > r.before) {
        r.done = true;
        r.taken = max<uint32_t>(g.ms, 1);
        for (int t = g_read->turnCount - 1; t >= 0; t--) {
          if (!says(g_read->turns[t], r)) continue;
          strlcpy(r.turnAt, g_read->turns[t].at, sizeof(r.turnAt));
          break;
        }
      } else if (r.taken && g.ms - r.taken >= kTakeMs) {
        r.id = 0;
        continue;
      }
    }
    if (!r.done || !g_read) continue;
    // the newest turn of that time with those words: the same said later is only a message
    for (int t = g_read->turnCount - 1; t >= 0 && r.turn < 0; t--) {
      if (!strcmp(g_read->turns[t].at, r.turnAt) && says(g_read->turns[t], r)) r.turn = t;
    }
  }
}

// Which question stands after the talk: cards.ask's of this chat, the nearest
// `until` first as the list comes; else one sent and not yet in the talk; else
// the card's own, which is only shown.
void find(const char* key) {
  Kind kind = Kind::None;
  uint32_t id = 0, is = 0;
  const cqlink::AskCard* live = nullptr;
  const Rec* gone = nullptr;
  for (int i = 0; i < cards().askCount && !live; i++) {
    const cqlink::AskCard& a = cards().ask[i];
    if (strcmp(a.key, key) || !a.count) continue;
    const uint32_t its = idOfAsk(cards(), i);
    const Rec* r = recOf(its);
    if (r && r->done) continue;
    live = &a, kind = Kind::Live, id = its;
    is = kit::idOf(a.qh) ^ textsOf(a.q, a.count);
  }
  for (int i = 0; i < kChoiceSets - 1 && kind == Kind::None; i++) {
    const Rec& r = g_recs[i];
    if (!r.id || r.done || strcmp(r.key, key)) continue;
    gone = &r, kind = Kind::Sent, id = r.id;
    is = textsOf(r.ask.q, r.ask.count) * 3;
  }
  if (kind == Kind::None && g_read && g_read->ask.count) {
    const uint32_t its = textsOf(g_read->ask.q, g_read->ask.count);
    bool answered = false;  // a card older than the answer; later, the same asked again is new
    for (int i = 0; i < kChoiceSets - 1; i++) {
      const Rec& r = g_recs[i];
      answered = answered || (r.id && r.done && g.ms - r.taken < kTakeMs && !strcmp(r.key, key) &&
                              textsOf(r.ask.q, r.ask.count) == its);
    }
    if (!answered) kind = Kind::Shown, is = its * 5 ^ kit::idOf(g_read->ask.why);
  }

  if (kind != g_kind || is != g_is) {
    if (live) {
      g_now->count = live->count;
      g_now->at = live->at;
      memcpy(g_now->q, live->q, sizeof(g_now->q));
    } else if (gone) {
      *g_now = gone->ask;
    } else if (kind == Kind::Shown) {
      *g_now = g_read->ask;
    } else {
      g_now->count = 0;
    }
    if (id != g_id) g_say[0] = 0;
    g_armAt = g.ms;
    g_press.live = false;
    g_part = false;
  }
  g_kind = kind;
  g_id = id;
  g_is = is;
  g_qh = live ? kit::idOf(live->qh) : 0;
  if (live) strlcpy(g_now->why, live->why, sizeof(g_now->why));
}

const char* status(const cqlink::AskCard* a) {
  if (g_kind == Kind::Shown) return *g_now->why ? g_now->why : "Answer at the PC or on the phone";
  if (g_kind == Kind::Sent) {
    const Rec* r = recOf(g_id);
    return r ? r->refused : "";
  }
  if (g_kind != Kind::Live) return "";
  if (const Sent* s = answerSent(g_id)) return g.ms - s->at < kAnswerLateMs ? "" : kNotTaken;
  if (!a || !answerStamped(a->btn, a->until)) return "Answer at the PC or on the phone";
  if (!everyHasOptions(*g_now)) return "Answer this one at the PC";
  if (!*a->why) return "";
  // turned down, and it can be sent again: the Question page's words
  snprintf(g_notTaken, sizeof(g_notTaken), "Not taken: %s", a->why);
  return g_notTaken;
}

const char* keep(const char* s) {
  const size_t n = strlen(s);
  if (g_used + n + 1 > kTextMost) return "";
  char* at = g_text + g_used;
  memcpy(at, s, n + 1);
  g_used += n + 1;
  return at;
}

void addBit(float x, float y, ChoiceInk ink, const char* text, bool about) {
  if (g_n < kBits) g_bits[g_n++] = {false, false, false, about, ink, static_cast<int16_t>(x), static_cast<int32_t>(y), text};
}

// some words, wrapped whole, from `y` down; where the next begin
float words(const lv_font_t* f, const char* s, float x, float y, float wide, float line, float first, ChoiceInk ink,
            bool about) {
  uint16_t at[kChoiceLines];
  const int n = pen::wrap(f, s, static_cast<int>(wide), kChoiceLines, g_wrap, sizeof(g_wrap), at);
  for (int i = 0; i < n; i++, y += line) addBit(x, y + first, ink, keep(g_wrap + at[i]), about);
  return y;
}

// the PC cuts a long text short with an ellipsis
bool whole(const lv_font_t* f, const char* s) {
  const size_t n = strlen(s);
  return drawable(f, s) && !(n >= 3 && !strcmp(s + n - 3, "\xE2\x80\xA6"));
}

void send() {
  const cqlink::AskCard* a = askById(g_id);
  if (!a) return;
  uint8_t picks[cqlink::kQuestions];
  memcpy(picks, ticksOf(g_qh), sizeof(picks));
  g_say[0] = 0;
  if (answerSeal(g_id, nullptr, false, a, picks)) keepSent(g_id, a->key, picks);
  else strlcpy(g_say, "Not sent. Try again.", sizeof(g_say));
}

bool onBubble(float x, float y) {
  return g_laid && x >= g_style.x && x <= g_style.x + g_style.w && y >= g_bubbleY && y <= g_bubbleY + g_bubbles[0].h;
}

}  // namespace

bool choiceBegin() {
  g_recs = static_cast<Rec*>(cqlink::psAlloc((kChoiceSets - 1) * sizeof(Rec)));
  g_now = static_cast<cqlink::ShownAsk*>(cqlink::psAlloc(sizeof(cqlink::ShownAsk)));
  g_bits = static_cast<ChoiceBit*>(cqlink::psAlloc(kBits * sizeof(ChoiceBit)));
  g_text = static_cast<char*>(cqlink::psAlloc(kTextMost));
  if (!g_recs || !g_now || !g_bits || !g_text) return false;
  choiceForget();
  return true;
}

void choiceOpen() {
  g_kind = Kind::None;
  g_id = g_is = g_opened = 0;
  g_press = {};
  g_gauge = 0;
  g_laid = false;
  g_placed = NAN;
  g_say[0] = 0;
  g_read = nullptr;
  if (g_now) g_now->count = 0;
}

void choiceForget() {
  if (!g_recs) return;
  choiceOpen();
  memset(g_recs, 0, (kChoiceSets - 1) * sizeof(Rec));
  memset(g_now, 0, sizeof(*g_now));
  memset(g_text, 0, kTextMost);
  memset(g_ticks, 0, sizeof(g_ticks));
  memset(g_joined, 0, sizeof(g_joined));
  memset(g_want, 0, sizeof(g_want));
  memset(g_line, 0, sizeof(g_line));
  memset(g_wrap, 0, sizeof(g_wrap));
  memset(g_notTaken, 0, sizeof(g_notTaken));
  g_n = 0;
  g_used = 0;
#if CHATQ_DEV
  g_demoGauge = 0;
#endif
}

uint32_t choiceTick(const cqlink::Card* card, const char* key) {
  g_read = card;
  // refused: said under the bubble, and it can be sent again
  if (const cqlink::AskCard* now = g_kind == Kind::Live ? askById(g_id) : nullptr) {
    if (const char* say = answerSettle(g_id, now->why)) strlcpy(g_say, say, sizeof(g_say));
  }
  tendRecs(key);
  find(key);
  const cqlink::AskCard* a = g_kind == Kind::Live ? askById(g_id) : nullptr;
  // sent from the Question page: the bubble stands here as if sent from here
  if (a) {
    if (const Sent* s = answerSent(g_id)) keepSent(g_id, key, s->picks);
  }
  const bool can = a && !answerSent(g_id) && answerStamped(a->btn, a->until) && everyHasOptions(*g_now);
  if (can != g_canAnswer) {
    g_canAnswer = can;
    g_armAt = g.ms;
    g_press.live = false;
  }
  if (!can) g_gauge = 0;

  const char* hint = choiceHint();
  uint32_t h = static_cast<uint32_t>(g_kind) ^ g_is * 3 ^ (can ? 2u << 8 : 0);
  if (g_kind != Kind::None) {
    const uint8_t* p = picksOf(0);
    for (int i = 0; i < cqlink::kQuestions; i++) h = h * 31 + p[i];
    h ^= kit::idOf(hint ? hint : "") * 7 ^ kit::idOf(*g_say ? g_say : status(a)) * 11;
  }
  for (int i = 0; i < kChoiceSets - 1; i++) {
    const Rec& r = g_recs[i];
    if (r.id && !strcmp(r.key, key)) h = h * 131 + r.id + (r.done ? 1 : 0) + static_cast<uint32_t>(r.turn + 1) * 977;
  }
  return h;
}

bool choiceShown() { return g_kind != Kind::None; }
// not before the card is read: a chat only passed over has shown nothing
uint32_t choiceAlert() { return g_kind == Kind::Live && g_read ? g_id : 0; }

int choiceRow(uint32_t id) {
  const cqlink::AskCard* a = askById(id);
  for (int i = 0; a && *a->key && i < chats(); i++) {
    if (!strcmp(snap().rows[i].key, a->key)) return i;
  }
  return -1;
}

int choiceAnswered(int turn) {
  for (int i = 0; i < kChoiceSets - 1; i++) {
    if (g_recs[i].id && g_recs[i].done && g_recs[i].turn == turn) return i + 1;
  }
  return -1;
}

int choiceCount(int set) { return set || g_kind != Kind::None ? setOf(set).count : 0; }
const char* choiceQuestion(int set, int i) { return setOf(set).q[i].text; }
int64_t choiceAsked(int set) { return setOf(set).at; }

// as with_questions() in native/overlay/src/card/ask.rs
bool choiceSaysCall(const char* tool) {
  return g_kind != Kind::None && (!strcmp(tool, "Asks") || !strcmp(tool, "Allow ask_user"));
}

void choiceLayBegin() {
  g_n = 0;
  g_used = 0;
  g_rowCount = 0;
  g_laid = false;
}

const ChoiceBubble* choiceLay(int set, const ChoiceStyle& st, float y) {
  if (!set && g_kind == Kind::None) return nullptr;
  const cqlink::ShownAsk& a = setOf(set);
  if (!set) {
    bool part = false;
    for (int q = 0; q < a.count; q++) {
      const cqlink::Question& of = a.q[q];
      part = part || !whole(st.font, of.text) || !whole(st.font, of.head);
      for (int o = 0; o < of.optionCount; o++) {
        part = part || !whole(st.font, of.o[o].label) || !whole(st.about, of.o[o].about);
      }
    }
    g_part = part;
  }
  if (!hasOptions(a)) return nullptr;
  const uint8_t* picks = picksOf(set);
  const int from = g_n;
  const float wide = st.w - kWordsX - kLeadX;
  float at = kPad;
  bool all = true;
  for (int q = 0; q < a.count; q++) {
    const cqlink::Question& of = a.q[q];
    all = all && picks[q];
    if (!of.optionCount) continue;
    char lead[sizeof(of.head) + 24];
    if (a.count == 1) strlcpy(lead, picks[q] ? "I'd go with" : "Hmm, maybe", sizeof(lead));
    else if (!q) snprintf(lead, sizeof(lead), *of.head ? "For %s, I'd go with" : "I'd go with", of.head);
    else snprintf(lead, sizeof(lead), *of.head ? "And for %s," : "And", of.head);
    at = words(st.font, lead, st.x + kLeadX, at, st.w - 2 * kLeadX, st.line, st.first, ChoiceInk::Bright, false) + 3;
    for (int o = 0; o < of.optionCount; o++) {
      const bool on = picks[q] >> o & 1;
      const float top = at;
      if (g_n < kBits) {
        g_bits[g_n++] = {true, of.multi, on, false, on ? ChoiceInk::Bright : ChoiceInk::Dim,
                         static_cast<int16_t>(st.x + kMarkX), static_cast<int32_t>(at + st.line / 2), ""};
      }
      at = words(st.font, of.o[o].label, st.x + kWordsX, at, wide, st.line, st.first,
                 on ? ChoiceInk::Bright : ChoiceInk::Dim, false);
      // the first line of a description stands `sub` under the label's last
      const float under = at - st.line;
      const int was = g_n;
      words(st.about, of.o[o].about, st.x + kWordsX, under + st.sub, wide, st.sub, st.first,
            on ? ChoiceInk::Dim : ChoiceInk::Faint, true);
      at += (g_n - was) * st.sub + 4;
      if (!set && g_rowCount < kRows) g_rows[g_rowCount++] = {y + top - 2, y + at - 2, static_cast<uint8_t>(q),
                                                              static_cast<uint8_t>(o)};
    }
  }
  // its room is kept while a question has no pick
  if (all) addBit(st.x + kLeadX, at + st.first, ChoiceInk::Bright, "Go ahead with that.", false);
  at += st.line + kPad;
  g_bubbles[set] = {y, at, g_bits + from, g_n - from};
  if (!set) {
    g_style = st;
    g_bubbleY = y;
    g_laid = true;
  }
  return &g_bubbles[set];
}

const ChoiceBubble* choiceBubble(int set) { return &g_bubbles[set]; }

const char* choiceHint() {
  if (g_kind == Kind::None || !hasOptions(*g_now)) return nullptr;
  if (g_kind == Kind::Sent) return *status(nullptr) ? nullptr : "sending...";
  if (g_kind != Kind::Live) return nullptr;
  if (const Sent* s = answerSent(g_id)) return g.ms - s->at < kAnswerLateMs ? "sending..." : nullptr;
  return g_canAnswer && ready() ? "Hold to send" : nullptr;
}

const char* choiceWhy() {
  if (g_kind == Kind::None) return "";
  const cqlink::AskCard* a = g_kind == Kind::Live ? askById(g_id) : nullptr;
  // nothing to pick: one shown only is its words alone, as on the PC
  if (!hasOptions(*g_now)) return g_kind == Kind::Live ? status(a) : "";
  if (*g_say) return g_say;
  const char* s = status(a);  // why it cannot go, or did not, comes before what is cut
  return *s ? s : g_part ? "NOT ALL IS SHOWN" : "";
}

float choiceGauge() {
#if CHATQ_DEV
  if (g_demoGauge > 0) return g_demoGauge;
#endif
  return g_gauge;
}

bool choiceDown(float x, float y, uint32_t downAt, float seen) {
  g_press = {};
  if (!onBubble(x, y)) return false;
  g_press.on = true;
  g_press.live = g_canAnswer && static_cast<int32_t>(downAt - g_armAt) >= static_cast<int32_t>(kAnswerGuardMs);
  g_press.row = -1;
  // no row is ticked that cannot be seen: the pinned hint covers what is under it
  for (int i = 0; i < g_rowCount && y >= seen; i++) {
    if (y >= g_rows[i].y0 && y < g_rows[i].y1) g_press.row = i;
  }
  return true;
}

void choiceHold(uint32_t held) {
  if (!g_press.live || !g_canAnswer || !ready()) return;
  g_gauge = held < kGaugeMs ? 0 : min(1.0f, (held - kGaugeMs) / static_cast<float>(kSendMs - kGaugeMs));
  if (held < kSendMs) return;
  g_press.live = false;
  g_gauge = 0;
  send();
}

void choiceCancel() {
  g_press.live = false;
  g_gauge = 0;
}

bool choiceUp() {
  const bool was = g_press.on;
  if (g_press.live && g_canAnswer && g_press.row >= 0 && g_press.row < g_rowCount) {
    const Row& row = g_rows[g_press.row];
    uint8_t& p = ticksOf(g_qh)[row.q];
    const uint8_t bit = 1 << row.o;
    p = g_now->q[row.q].multi ? p ^ bit : p == bit ? 0 : bit;
    g_say[0] = 0;
  }
  g_press = {};
  g_gauge = 0;
  return was;
}

void choicePlaced(float screenY, bool pulled) {
  // and its first coming: the card may have been read long after the question
  if (!pulled && !isnan(screenY) && screenY != g_placed) {
    g_armAt = g.ms;
    choiceCancel();
  }
  g_placed = screenY;
}

bool choiceOpens() {
  if (g_kind == Kind::None) return false;
  const uint32_t of = textsOf(g_now->q, g_now->count);
  if (of == g_opened) return false;
  g_opened = of;
  return true;
}

#if CHATQ_DEV
namespace {

struct Sample {
  const char *head, *text;
  bool multi;
  const char* o[cqlink::kOptions][2];
};

constexpr Sample kShort[] = {
    {"Branch", "Which branch should the fix go to?", false,
     {{"main", "Goes out with the next release"}, {"release", "Goes out today"}, {"A new branch", "You merge it yourself"}}},
    {"Checks", "Which checks should run first?", true,
     {{"Unit tests", "40 seconds"}, {"Lint", "10 seconds"}, {"The browser tests", "6 minutes"}}}};

#define LONG_ABOUT                                                                                                   \
  "Keeps the old address in a cookie for ten minutes, so a second try and a reload both find it again; the cookie " \
  "is dropped once the person is back, and nothing about it is written to the server's log or database."
constexpr Sample kLong[] = {
    {"Storage", "Where should the return address be kept while the person signs in a second time?", false,
     {{"In a short cookie that only the login page reads", LONG_ABOUT}, {"In the session on the server", LONG_ABOUT},
      {"In the address bar, checked against a list", LONG_ABOUT}, {"Nowhere: always go to the home page", LONG_ABOUT}}},
    {"Checks", "Which checks should run before this goes out?", true,
     {{"Unit tests of the whole login and session code", LONG_ABOUT}, {"Lint and the type checker", LONG_ABOUT},
      {"The browser tests on all three engines", LONG_ABOUT}, {"A manual try on a phone", LONG_ABOUT}}},
    {"Branch", "Which branch should the fix go to?", false,
     {{"main, with the next release", LONG_ABOUT}, {"release, to go out today", LONG_ABOUT},
      {"A new branch you merge yourself", LONG_ABOUT}, {"A branch behind a feature flag", LONG_ABOUT}}},
    {"Notes", "What should the release notes say about it?", true,
     {{"That sign in now returns you where you were", LONG_ABOUT}, {"That a second try is fixed", LONG_ABOUT},
      {"Nothing: it is too small to tell", LONG_ABOUT}, {"A link to the report that found it", LONG_ABOUT}}}};
#undef LONG_ABOUT

void sample(cqlink::Question* to, int& count, const Sample* from, int n) {
  for (count = 0; count < n; count++) {
    cqlink::Question& q = to[count];
    const Sample& s = from[count];
    memset(&q, 0, sizeof(q));
    strlcpy(q.head, s.head, sizeof(q.head));
    strlcpy(q.text, s.text, sizeof(q.text));
    q.multi = s.multi;
    for (; q.optionCount < cqlink::kOptions && s.o[q.optionCount][0]; q.optionCount++) {
      strlcpy(q.o[q.optionCount].label, s.o[q.optionCount][0], sizeof(q.o[0].label));
      strlcpy(q.o[q.optionCount].about, s.o[q.optionCount][1], sizeof(q.o[0].about));
    }
  }
}

void turn(cqlink::Card& c, const char* who, const char* at, const char* text) {
  cqlink::Turn& t = c.turns[c.turnCount++];
  strlcpy(t.who, who, sizeof(t.who));
  strlcpy(t.at, at, sizeof(t.at));
  strlcpy(t.text, text, sizeof(t.text));
}

}  // namespace

// Demo steps 40 to 47: sample data into the card and cards.ask, and the state
// the finger would have made. All that follows is the real code.
void choiceDemo(int step, cqlink::Card& c, cqlink::Cards& cards, const char* key) {
  answerForget();
  const bool tall = step == 45 || step == 46;
  const int count = tall ? 4 : step == 42 || step == 43 || step == 47 ? 2 : 1;
  c.turnCount = 0;
  c.todoCount = 0;
  c.from = 0;
  c.tool[0] = c.what[0] = 0;
  memset(&c.ask, 0, sizeof(c.ask));
  cards.askCount = 0;
  turn(c, "me", "14:02", "The login page sends people back to the wrong place. Fix it.");
  turn(c, "tool", "", "Read src/login.ts");
  turn(c, "ai", "14:09", "Found it: the return address is dropped on a second try.");
  strlcpy(c.label, step == 47 ? "NOW" : "WAITS", sizeof(c.label));
  strlcpy(c.tone, step == 47 ? "busy" : "wait", sizeof(c.tone));
  if (step != 47) strlcpy(c.tool, "Asks", sizeof(c.tool));
  // asked at 14:09 of today, as the talk above it says
  const int64_t day = 86400000, tz = g.m.tz * 60000LL;
  const int64_t asked = (g.m.utcMs + tz) / day * day + (14 * 60 + 9) * 60000LL - tz;

  if (step == 44) {
    sample(c.ask.q, c.ask.count, kShort, 1);
    c.ask.at = asked;
    strlcpy(c.ask.why, "Answer it in the terminal.", sizeof(c.ask.why));
    return;
  }
  cqlink::AskCard& a = cards.ask[cards.askCount++];
  memset(&a, 0, sizeof(a));
  snprintf(a.rid, sizeof(a.rid), "demochoice%d", tall ? 4 : count);
  snprintf(a.qh, sizeof(a.qh), "demo%d", tall ? 4 : count);
  strlcpy(a.key, key, sizeof(a.key));
  a.until = g.m.utcMs + 3600000;
  a.btn = true;
  sample(a.q, a.count, tall ? kLong : kShort, count);
  a.at = asked;

  uint8_t* p = ticksOf(kit::idOf(a.qh));
  if (step == 41) p[0] = 2;
  if (step == 42 || step == 43 || step == 47) p[0] = 2, p[1] = 5;
  if (step == 46) p[0] = 2, p[1] = 3, p[2] = 1, p[3] = 8;
  if (step == 42) g_demoGauge = 0.6f;
  if (step == 43) answerSeal(idOfAsk(cards, 0), nullptr, false, &a, p);
  if (step != 47) return;
  // answered a while ago: its card gone, the talk saying it, the chat going on
  *g_now = {};
  g_now->count = count;
  g_now->at = a.at;
  memcpy(g_now->q, a.q, sizeof(g_now->q));
  g_read = nullptr;
  keepSent(idOfAsk(cards, 0), key, p);
  if (Rec* r = recOf(idOfAsk(cards, 0))) r->before = 0;  // the turn below is the first to say it
  cards.askCount = 0;
  turn(c, "me", "14:11", "release\nUnit tests, The browser tests");
  turn(c, "ai", "14:12", "Going to release, with the unit and the browser tests.");
  strlcpy(c.tool, "Bash", sizeof(c.tool));
  strlcpy(c.what, "run the tests", sizeof(c.what));
}
#endif

}  // namespace hud
