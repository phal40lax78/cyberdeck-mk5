// A question with its two answers, and two words on time the other pages share.
#include <math.h>

#include "hud_in.h"

namespace hud {

namespace {

using pen::Al;

// ---- the question

kit::AlertKind g_askKind = kit::AlertKind::Ask;
uint32_t g_askId = 0, g_askFrom = 0;
int g_askAt = 0;
int64_t g_askLong = 0;  // from when it was first seen to its deadline
char g_askText[600];
Box* g_askBox = nullptr;
int g_askLeft = -1;
bool g_askNew = false;  // the page has just been opened
uint32_t g_askLook = 0;

bool findAsk() {
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(snap(), cards(), all);
  for (int i = 0; i < n; i++) {
    if (all[i].kind != g_askKind || all[i].id != g_askId) continue;
    g_askAt = all[i].index;
    return true;
  }
  return false;
}

const char* yesName() {
  static char go[24];
  if (g_askKind != kit::AlertKind::Ask) return strcmp(snap().reloads[g_askAt].state, "anyway") ? "Reload" : "Reload anyway";
  snprintf(go, sizeof(go), "Continue %ld", static_cast<long>(snap().ask.count));
  return go;
}
const char* noName() { return g_askKind == kit::AlertKind::Ask ? "Leave them" : "Later"; }

#if CHATQ_PANEL
// the PC's words bring no break or mark of panel/box.cpp's: a control byte becomes a space
void unmarked(char* s) {
  for (; *s; s++) {
    if (static_cast<uint8_t>(*s) < ' ') *s = ' ';
  }
}
#endif

}  // namespace

// ---- the question

void askOpen(kit::AlertKind kind, uint32_t id) {
  if (kind != g_askKind || id != g_askId) g_askLong = 0;  // opened again, its bar goes on
  g_askKind = kind;
  g_askId = id;
  g_askFrom = g.ms;
  g_askLook = 0;
  g_askLeft = -1;
  g_askNew = true;
}

uint32_t askNow() { return g_askId; }
kit::AlertKind askNowKind() { return g_askKind; }
bool askTick() {
  if (!g.m.linked || !findAsk()) return false;
  if (!g_askBox && !(g_askBox = boxNew())) return false;
  const bool cont = g_askKind == kit::AlertKind::Ask;
  char t[cqlink::textSize(max(cqlink::kReloadChars, cqlink::kAskSayChars))];
  const char* tag = "";
  if (cont) {
    const cqlink::Ask& a = snap().ask;
    if (*a.say) strlcpy(t, a.say, sizeof(t));
    else snprintf(t, sizeof(t), "%ld can continue", static_cast<long>(a.count));  // an overlay before `say`
    if (a.count == 1 && a.titleCount) tag = a.titles[0];
    const int64_t left = a.deadline - g.m.utcMs;
    if (!a.deadline) g_askLong = 0;
    if (g.m.utcMs && left > 0 && left > g_askLong) g_askLong = left;
    const int px = g_askLong > 0 ? static_cast<int>(max<int64_t>(left, 0) * 312 / g_askLong) : -1;
    if (px != g_askLeft) {
      if ((px < 0) != (g_askLeft < 0)) g_askLook = 0;
      g_askLeft = px;
      g_askBox->left = px / 312.0f;
      glass::dirty(glass::Over, boxArea(*g_askBox));
    }
  } else {
    strlcpy(t, snap().reloads[g_askAt].text, sizeof(t));
  }
  const uint32_t h = kit::idOf(t) + kit::idOf(yesName());
  if (h != g_askLook) {
    g_askLook = h;
    const BoxRow rows[2] = {{yesName(), true, true}, {noName(), false, false}};
#if CHATQ_PANEL
    // the sentence's two halves on a line each, the chats' titles dim under them (panel/box.cpp's marks)
    static char words[sizeof(t) + cqlink::kAskTitles * (cqlink::textSize(cqlink::kAskTitleChars) + 2)];
    strlcpy(words, t, sizeof(words));
    unmarked(words);
    if (cont) {
      if (char* dot = strstr(words, " \xC2\xB7 ")) {
        *dot = '\n';
        memmove(dot + 1, dot + 4, strlen(dot + 4) + 1);
      }
      const cqlink::Ask& a = snap().ask;
      for (int i = 0; i < a.titleCount; i++) {
        const size_t end = strlen(words);
        snprintf(words + end, sizeof(words) - end, "\n\022%s", a.titles[i]);
        unmarked(words + end + 2);  // past the break and the mark
      }
    }
    boxLay(*g_askBox, {cont ? "\003CONTINUE?" : "\004RELOAD?", words, "", rows, 2, 0, false, kBoxL, kBoxR, kBoxFoot},
           g_askNew);
#else
    boxLay(*g_askBox, {talkVoice(), t, tag, rows, 2, 0, g_askLeft >= 0, kBoxL, kBoxR, kBoxFoot}, g_askNew);
#endif
    g_askNew = false;
    glass::dirty(glass::Over);
  }
  if (boxMoves(*g_askBox)) glass::dirty(glass::Over, boxArea(*g_askBox));
  return true;
}

bool askTap(float x, float y) {
  if (!g.m.linked || !findAsk() || !g_askBox) return true;  // gone, or at another place in the list by now
  const int row = boxRowAt(*g_askBox, x, y);
  if (row < 0) {
    if (boxHas(*g_askBox, y)) boxHurry(*g_askBox);
    return false;
  }
  const bool yes = !row;
  if (g_askKind == kit::AlertKind::Ask) cqlink::tcp::act(yes ? "ask-go" : "ask-leave", "", "");
  else cqlink::tcp::act("reload", snap().reloads[g_askAt].key, yes ? "reload" : "later");
  return true;
}

void drawAsk(lv_layer_t* l) {
  if (findAsk() && g_askBox) boxDraw(l, *g_askBox);
}

// ---- time

// noon on top, a day round
float dayDeg(int64_t utc) {
  const int64_t min = (utc / 60000 + g.m.tz) % 1440;
  return fmodf(min / 4.0f + 180, 360);
}

void leftText(char* out, size_t cap, int64_t ms) {
  const long min = static_cast<long>((ms + 59999) / 60000);
  if (min >= 1440) snprintf(out, cap, "%ld d %ld h", min / 1440, min / 60 % 24);
  else if (min >= 60) snprintf(out, cap, "%ld h %ld m", min / 60, min % 60);
  else snprintf(out, cap, "%ld m", min);
}

}  // namespace hud
