// The two pages that answer (spec 8.3, 8.5): a permit, and Claude's questions.
// Card text is drawn and never logged.
#include <esp_random.h>
#include <math.h>

#include "../link/mem.h"
#include "../link/seal.h"
#include "../sys/nvs.h"
#include "hud_in.h"

namespace hud {

namespace {

using pen::Al;

constexpr uint32_t kGuardMs = 600;  // what has just come up takes no answer: a second tap, a finger already on its way
constexpr uint32_t kLateMs = 5000;  // still a card: the answer was not taken
// an answer that went out, while its card is still there
struct Sent {
  uint32_t id;  // 0: free
  uint32_t at;
  uint32_t n;    // 0: no `ans` behind it (the demo)
  uint32_t why;  // a new `why` is a new chance
};

kit::AlertKind g_kind = kit::AlertKind::Permit;
uint32_t g_id = 0;
uint32_t g_from = 0;  // since when this page, or this question of it, is up
int g_at = -1;  // the card's place among its kind
int g_q = 0;
uint8_t g_picks[cqlink::kQuestions] = {};
uint32_t g_is = 0;  // qh and why, or the digest: another is another card
int64_t g_long = 0;  // from when it was first seen to its end
int g_left = -1;
uint32_t g_look = 0;
char g_say[cqlink::textSize(cqlink::kSayChars)] = "";
Sent g_sent[cqlink::kPermits + cqlink::kAsks] = {};

Box* g_box = nullptr;  // Character view's
bool g_new = false;    // it is another card or question than the one laid out
int g_last = -1;       // the option last tapped, of several to pick
char g_words[max(sizeof(cqlink::Question::text) + sizeof(cqlink::AskCard::why),
                 sizeof(cqlink::PermitCard::what) + sizeof(cqlink::PermitCard::about)) + 96];
float g_scrollHeld = 0;
bool g_part = false;  // some of it cannot be shown

const cqlink::PermitCard& permit() { return cards().permit[g_at]; }
const cqlink::AskCard& question() { return cards().ask[g_at]; }
bool isPermit() { return g_kind == kit::AlertKind::Permit; }

bool find() {
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(snap(), cards(), all);
  for (int i = 0; i < n; i++) {
    if (all[i].kind != g_kind || all[i].id != g_id) continue;
    g_at = all[i].index;
    return true;
  }
  g_at = -1;
  return false;
}

Sent* sent() {
  for (Sent& s : g_sent) {
    if (s.id == g_id) return &s;
  }
  return nullptr;
}

// a question with nothing to choose from leaves the whole card to the PC
int atPc() {
  if (isPermit()) return -1;
  const cqlink::AskCard& c = question();
  for (int i = 0; i < c.count; i++) {
    if (!c.q[i].optionCount) return i;
  }
  return -1;
}

int64_t untilNow() { return isPermit() ? permit().until : question().until; }

bool hasButtons() {
  const bool btn = isPermit() ? permit().btn : question().btn;
  return btn && g.m.timed && g.m.utcMs < untilNow();
}

bool answerable() { return !sent() && hasButtons() && atPc() < 0; }

const char* status() {
  if (const Sent* s = sent()) return g.ms - s->at < kLateMs ? "Sent" : "Not accepted. Answer at the PC.";
  if (!hasButtons()) return "Answer at the PC or on the phone";
  if (atPc() >= 0) return "Answer this one at the PC";
  return "";
}

// the second plate: Send, or the next question
const char* plateName() {
  if (isPermit() || sent()) return nullptr;
  const cqlink::AskCard& c = question();
  if (answerable()) return c.q[g_q].multi ? (g_q + 1 < c.count ? "Next" : "Send") : nullptr;
  return atPc() < 0 && c.count > 1 ? "Next" : nullptr;  // to read them all
}

// every character of it is in the font
bool drawable(const lv_font_t* f, const char* s) {
  for (uint32_t i = 0; s[i];) {
    const uint8_t c = s[i++];
    uint32_t v = c;
    if (c >= 0x80) {
      int more = c >= 0xF0 ? 3 : c >= 0xE0 ? 2 : 1;
      v = c & (0x3F >> more);
      for (; more && (s[i] & 0xC0) == 0x80; more--) v = v << 6 | (s[i++] & 0x3F);
    }
    if (v == '\n') continue;
    lv_font_glyph_dsc_t d;
    if (!lv_font_get_glyph_dsc(f, &d, v, 0) || d.is_placeholder) return false;
  }
  return true;
}

// The chosen row: the picked ones; with nothing picked the first, as the PC's
// picker stands. Of several to pick none is chosen yet.
bool litRow(int i) {
  if (g_picks[g_q]) return g_picks[g_q] >> i & 1;
  return !i && !question().q[g_q].multi && answerable();
}

void layQuestion() {
  const cqlink::AskCard& c = question();
  const cqlink::Question& q = c.q[g_q];
  snprintf(g_words, sizeof(g_words), *c.why ? "Not taken: %s\n%s" : "%s%s", c.why, q.text);
  BoxRow rows[cqlink::kOptions + 1];
  int n = 0, sel = -1;
  g_part = !drawable(&font_l, g_words) || !drawable(&font_l, q.head);
  for (; n < q.optionCount; n++) {
    rows[n] = {q.o[n].label, true, litRow(n)};
    if (rows[n].lit && (sel < 0 || n == g_last)) sel = n;
    g_part = g_part || !drawable(&font_row, q.o[n].label);
  }
  if (const char* name = plateName()) {
    const bool lit = !answerable() || g_picks[g_q];
    rows[n++] = {name, false, lit};
  }
  boxLay(*g_box, {q.head, g_words, c.chat, rows, n, sel, false, kBoxL, kBoxR, kBoxFoot}, g_new);
  g_part = g_part || g_box->part;
  for (int i = 0; i < g_box->count; i++) g_part = g_part || g_box->rows[i].n >= Box::kRowLines;
  g_new = false;
}

// A card's risk letters in words: chatq-core's risk::LABELS, a letter not
// known left out.
constexpr struct {
  char letter;
  const char* words;
} kRisk[] = {{'d', "DELETES FILES"}, {'f', "FORCE PUSH"}, {'i', "INSTALLS"}, {'o', "OUTSIDE PROJECT"}};

void riskWords(const char* letters, char* out, size_t cap) {
  out[0] = 0;
  for (const auto& r : kRisk) {
    if (!strchr(letters, r.letter)) continue;
    if (*out) strlcat(out, ", ", cap);
    strlcat(out, r.words, cap);
  }
}

// A permit has no dialog on the PC, so it takes a question's: the tool speaks,
// and the answers are its replies.
void layPermit() {
  const cqlink::PermitCard& c = permit();
  // why it is risky stands over the call, in red
  char red[64];
  riskWords(c.risk, red, sizeof(red));
  const int head = snprintf(g_words, sizeof(g_words), *red ? "%s\n" : "%s", red);
  snprintf(g_words + head, sizeof(g_words) - head, *c.about ? "%s\n%s" : "%s%s", c.what, c.about);
  const BoxRow rows[2] = {{"Allow once (hold)", true, true}, {"Deny", true, false}};
  const int n = answerable() ? 2 : 0;
  boxLay(*g_box, {c.tool, g_words, c.chat, rows, n, n ? 0 : -1, true, kBoxL, kBoxR, kBoxFoot, red}, g_new);
  if (g_new) g_box->rowsAt = min(g_box->rowsAt, g.ms + 800);  // a long call is not waited for
  g_part = c.part || g_box->part || !drawable(&font_l, g_words) || !drawable(&font_l, c.tool);
  g_new = false;
}

void remember(uint32_t n) {
  Sent* to = sent();
  for (Sent& s : g_sent) {
    if (!to && !s.id) to = &s;
  }
  if (!to) {  // one whose card is gone
    kit::Alert all[kit::kAlertMost];
    const int count = kit::alerts(snap(), cards(), all);
    for (Sent& s : g_sent) {
      bool there = false;
      for (int i = 0; i < count; i++) there = there || all[i].id == s.id;
      if (!there) to = &s;
    }
  }
  if (to) *to = {g_id, g.ms, n, isPermit() ? 0 : kit::idOf(question().why)};
}

// Seals and queues the answer. `allow` is a permit's button.
void send(bool allow) {
  g_say[0] = 0;
#if CHATQ_DEV
  if (demoing()) return remember(0);  // a sample sends nothing
#endif
  cqlink::Entropy e;
  esp_fill_random(&e, sizeof(e));
  static char raw[cqlink::kRawSize];
  store::Config c;
  store::get(c);
  const size_t len = isPermit()
                         ? cqlink::answerPermit(c.akey, permit(), allow, e, g.m.utcMs, raw, sizeof(raw))
                         : cqlink::answerAsk(c.akey, question(), g_picks, e, g.m.utcMs, raw, sizeof(raw));
  cqlink::wipe(&c, sizeof(c));
  uint32_t n = 0;
  if (len) {
    n = isPermit() ? cqlink::tcp::answer("permit", permit().rid, permit().job, allow ? "permit" : "refuse", raw)
                   : cqlink::tcp::answer("ask", question().rid, "", "", raw);
  }
  cqlink::wipe(raw, sizeof(raw));
  if (n) remember(n);
  else strlcpy(g_say, "Not sent. Try again.", sizeof(g_say));
}

// taken from a touch that began `downAt`
bool mayAnswer(uint32_t downAt) {
  const uint32_t up = g_box->rowsAt;  // the replies come after the words
  return answerable() && static_cast<int32_t>(downAt - g_from) >= static_cast<int32_t>(kGuardMs) &&
         static_cast<int32_t>(downAt - up) >= static_cast<int32_t>(kGuardMs);
}

void onward() {
  if (g_q + 1 >= question().count) return send(false);
  g_q++;
  g_from = millis();
  g_new = true;
  g_look = 0;
}

}  // namespace

bool answerBegin() {
  g_box = boxNew();
  return g_box;
}

void answerForget() {
  memset(g_sent, 0, sizeof(g_sent));
  if (g_box) memset(g_box, 0, sizeof(*g_box));
  memset(g_words, 0, sizeof(g_words));
}

void answerOpen(kit::AlertKind kind, uint32_t id) {
  g_kind = kind;
  g_id = id;
  g_from = millis();
  g_q = 0;
  g_is = 0;
  g_long = 0;
  g_left = -1;
  g_look = 0;
  g_new = true;
  g_last = -1;
  g_box->held = 0;
  g_say[0] = 0;
  memset(g_picks, 0, sizeof(g_picks));
}

uint32_t answerId() { return g_id; }
kit::AlertKind answerKind() { return g_kind; }

bool answerTick() {
  if (!g.m.linked || !find()) return false;
  const uint32_t is = isPermit() ? kit::idOf(permit().h) : kit::idOf(question().qh) ^ kit::idOf(question().why) * 3;
  if (is != g_is) {
    if (g_is) {  // changed under the finger: as if it had just come
      g_from = millis();
      memset(g_picks, 0, sizeof(g_picks));
      g_q = 0;
      g_new = true;
    } else if (atPc() > 0) {
      g_q = atPc();
    }
    g_is = is;
    g_look = 0;
  }
  if (!isPermit()) g_q = min(g_q, question().count - 1);
  if (Sent* s = sent()) {
    // the hook still waits after a refusal, and one for the same reason changes nothing on the card
    const bool again = !isPermit() && *question().why && g.ms - s->at >= kLateMs;
    if (!isPermit() && s->why != kit::idOf(question().why)) {
      s->id = 0;
    } else if (again) {
      strlcpy(g_say, "Not accepted. Try again.", sizeof(g_say));
      s->id = 0;
    } else if (s->n && g.v->ackN == s->n && !g.v->ackOk) {
      strlcpy(g_say, g.v->ackSay, sizeof(g_say));
      s->id = 0;
    }
  }

  uint32_t h = g_is ^ kit::idOf(status()) * 5 ^ kit::idOf(g_say) * 7 ^ (g_q * 131u + g_picks[g_q] * 17u + 1);
  h ^= kit::idOf(isPermit() ? permit().what : question().q[g_q].text) * 11;
  h ^= kit::idOf(isPermit() ? permit().chat : question().chat) * 13;
  if (h != g_look) {
    g_look = h;
    isPermit() ? layPermit() : layQuestion();
    glass::dirty(glass::Over);
  }
  if (boxMoves(*g_box)) glass::dirty(glass::Over, boxArea(*g_box));
  if (isPermit()) {
    const int64_t left = permit().until - g.m.utcMs;
    if (g.m.utcMs && left > g_long) g_long = left;
    const int px = g.m.utcMs && g_long > 0 ? static_cast<int>(max<int64_t>(left, 0) * 312 / g_long) : 0;
    if (px != g_left) {  // a pixel of the bar
      g_left = px;
      g_box->left = px / 312.0f;
      if (g_box->timed) glass::dirty(glass::Over, boxTimer(*g_box));
    }
  }
  return true;
}

void answerTap(float x, float y, uint32_t downAt) {
  if (!g.m.linked || !find()) return;
  const int i = boxRowAt(*g_box, x, y);
  if (i < 0) {
    if (boxHas(*g_box, y)) boxHurry(*g_box);  // as a click on the PC's box
    return;
  }
  if (isPermit()) {  // the first is held, not tapped
    if (i == 1 && mayAnswer(downAt)) send(false);
    return;
  }
  if (i >= question().q[g_q].optionCount) {  // Next or Send
    if (!answerable()) {
      g_q = (g_q + 1) % question().count;
      g_new = true;
    } else if (mayAnswer(downAt) && g_picks[g_q]) {
      onward();
    }
    return;
  }
  if (!mayAnswer(downAt)) return;
  if (question().q[g_q].multi) {
    g_picks[g_q] ^= 1 << i;
    g_last = i;
  } else {
    g_picks[g_q] = 1 << i;
    onward();
  }
}

bool answerAllowAt(float x, float y, uint32_t downAt) {
  return g.m.linked && find() && isPermit() && !boxRowAt(*g_box, x, y) && mayAnswer(downAt);
}

void answerAllow(uint32_t downAt) {
  if (g.m.linked && find() && isPermit() && mayAnswer(downAt)) send(true);
}

void answerHeld() {
  g_box->held = g.held;
  if (g_box->count) glass::dirty(glass::Over, boxRow(*g_box, 0));
}

bool answerScrolls(float y) { return boxScrolls(*g_box, y); }
void answerHold() { g_scrollHeld = g_box->scroll; }

void answerScroll(float dy) { boxPull(*g_box, g_scrollHeld - dy); }

bool answerBack() {
  if (g_at < 0 || isPermit() || !g_q || sent() || atPc() >= 0) return false;
  g_q--;
  g_from = millis();
  g_new = true;
  return true;
}

void drawAnswer(lv_layer_t* l) {
  if (!find()) return;
  boxDraw(l, *g_box);
  // all of these stay: g_say is kept, the others are literals
  const char* s = *g_say ? g_say : g_part ? "NOT ALL IS SHOWN" : status();
  if (*s) pen::said(l, s, &font_s, kC, 408, *g_say || g_part ? pen::kRed : pen::kYellow, Al::Mid);
}

#if CHATQ_DEV
void answerDemo(cqlink::Cards& c, int64_t now) {
  memset(&c, 0, sizeof(c));
  cqlink::PermitCard& p = c.permit[c.permitCount++];
  strlcpy(p.rid, "demopermit", sizeof(p.rid));
  strlcpy(p.h, "demo", sizeof(p.h));
  strlcpy(p.tool, "Bash", sizeof(p.tool));
  strlcpy(p.what,
          "cargo test --workspace\ncargo clippy --all-targets -- -D warnings\ngit status --short\n"
          "git diff --stat HEAD~3\nls -la target/debug\ncat Cargo.toml\nrustc --version\necho done\n\xE2\x80\xA6",
          sizeof(p.what));
  strlcpy(p.about, "Run the tests and the lints before the commit", sizeof(p.about));
  strlcpy(p.chat, "Port the card to the round screen", sizeof(p.chat));
  p.n = 12;
  p.until = now + 300000;
  p.part = p.btn = true;

  cqlink::AskCard& a = c.ask[c.askCount++];
  strlcpy(a.rid, "demoask", sizeof(a.rid));
  strlcpy(a.qh, "demo", sizeof(a.qh));
  strlcpy(a.chat, "Tidy the release notes", sizeof(a.chat));
  a.until = now + 3600000;
  a.btn = true;
  static const char* const kQ[2][5] = {{"Branch", "Which branch should the fix go to?", "main", "release", nullptr},
                                       {"Checks", "Which checks should run first?", "Unit tests", "Clippy", "Format"}};
  for (const auto& d : kQ) {
    cqlink::Question& q = a.q[a.count];
    strlcpy(q.head, d[0], sizeof(q.head));
    strlcpy(q.text, d[1], sizeof(q.text));
    q.multi = a.count++ == 1;
    for (int i = 2; i < 5 && d[i]; i++) strlcpy(q.o[q.optionCount++].label, d[i], sizeof(q.o[0].label));
  }
  strlcpy(a.q[0].o[0].about, "the default one", sizeof(a.q[0].o[0].about));
  for (int i = 0; i < 2; i++) {  // more alerts than the page holds
    cqlink::AskCard& b = c.ask[c.askCount++];
    b = a;
    snprintf(b.rid, sizeof(b.rid), "demoask%d", i);
    strlcpy(b.chat, i ? "Name the new skins" : "Split the long test", sizeof(b.chat));
  }
}
#endif

}  // namespace hud
