// What hud.cpp and the files of its pages share. Not for anyone else.
#pragma once

#include "../link/tcp.h"
#include "../sys/wifi.h"
#include "glass.h"
#include "hud.h"
#include "kit.h"
#include "pen.h"

namespace hud {

enum class Page : uint8_t { Main, Titles, Alerts, Usage, Card, Settings, Ask, Permit, Question, Talk, Face, Chats, Ring };

constexpr float kC = 233;
constexpr float kPitch = 37;                   // of the chats at the rim
constexpr int kSeen = 7;                       // chats that stand still; with more the list turns
constexpr float kGrownPitch = 48;              // the same two for Page::Chats, the chats grown in place
constexpr int kGrownSeen = 5;
constexpr uint32_t kGrownMs = 7000;            // what a tap has grown shrinks by itself
constexpr float kNext = 118;                   // one grown gauge to the next, in degrees along the rim

struct State {
  kit::Model m;
  const cqlink::tcp::View* v;
  uint32_t ms;
  bool anim;  // off: no blink, no slide, no banner
  Page page;
  float open;    // of the page over the main screen, 0 to 1
  float roll;    // the chat in the middle
  float list;    // how far the page of titles is scrolled
  float usage;   // how far the gauges are turned along the rim, in kNext
  int usageAt;   // the one it goes to
  pen::Key heldKey;
  float held;    // of the 0.8 s, 0 when no key is
  int bright;
};
extern State g;

inline const cqlink::Snapshot& snap() { return *g.m.snap; }
inline const cqlink::Cards& cards() { return *g.m.cards; }
inline int chats() { return snap().rowCount; }
inline bool isChat(int n) { return n >= 0 && n < chats(); }
float pitch();      // from one chat at the rim to the next
bool rolls();       // more chats than are seen: the list turns, from its first to its last
float rollIn(float roll);  // the nearest the list can stand at
float restRoll();   // where the roll stands when nobody has moved it
float chatX(float e);     // where the clock of a chat `e` places from the middle ends
float chatSeen(float e);  // how much of that chat shows, 0 to 1

pen::Sign signOf(const cqlink::Row& r);
void clockOf(const cqlink::Row& r, char* out, size_t cap);     // "0h23", down "-0h23", "" with no clock
void spanText(int64_t ms, bool down, char* out, size_t cap);   // "1h50", "1d06"
void providerName(const cqlink::Usage& u, char* out, size_t cap);
float rimX(float y);  // where a line at this height ends at the rim

// how far round the glass a finger has gone, clockwise, in degrees
inline float turned(float x0, float y0, float dx, float dy) {
  const float a = atan2f(y0 + dy - kC, x0 + dx - kC) - atan2f(y0 - kC, x0 - kC);
  return remainderf(a, 2 * static_cast<float>(M_PI)) * 180 / static_cast<float>(M_PI);
}
constexpr float kTurn = 1.6f;  // the gauges turn by this much more than the finger

// bars::levels: the 5 hours that were to end at `was` have ended, or now end at a later
// `to` with that near. One that ended longer ago was not watched.
inline bool windowCame(int64_t was, int64_t to, int64_t now) {
  return was && (was <= now || !to || to > was) && llabs(now - was) <= 120000;
}

// The log's words for it: a gauge with no 5h window counts to its week's reset.
inline const char* windowVerb(const cqlink::Usage& u) { return u.expLen < 86400000LL ? "NEW 5H WINDOW" : "NEW WINDOW"; }

// ---- hud_log.cpp
void logLine(const char* verb, const char* what);  // types itself out at the lower left, as the PC's pickup log
bool logOn();
void logTick(bool seen, const lv_area_t& area);
void logDraw(lv_layer_t* l, float foot, uint32_t rgb, uint32_t ground = 0);  // 0: on the picture itself

// ---- hud_box.cpp: Character view's speech box, words with replies under them
constexpr float kTopMost = 60;  // the highest a box begins
constexpr float kTopWide = 100;  // and one with words, which are wider: the rim cuts them higher up
constexpr float kLineL = 44, kLineR = 396, kLineFoot = 404;  // the words' own width; the foot with no replies
constexpr float kBoxL = 44, kBoxR = 396, kBoxFoot = 386;     // one with replies
// Character view's typing: how many of `total` characters are out since then,
// and the first `left` of `s`, which it takes off `left`. Good until the next call.
int typedAt(uint32_t since, int total);
const char* typedPart(const char* s, int& left);

struct BoxRow {
  const char* text;
  bool main, lit;  // main: gold, else cyan
};
struct BoxIn {
  const char *name, *text, *tag;  // "" for none; the tag stands left of the replies
  const BoxRow* rows;
  int count, sel;  // sel: the row with the key badge, or -1
  bool timed;      // a bar over the replies: Box::left
  float left, right, foot;  // what it may take
  const char* red;          // what the words begin with, in red; null for none
};
struct Box {
  static constexpr int kRows = 10, kWords = 30, kRowLines = 6;
  struct Row {
    char words[500];
    uint16_t at[kRowLines];
    int n, y, high;
    float wide;
    bool main, lit;
  };
  char name[260], tag[260], words[2700];
  uint16_t at[kWords];
  Row rows[kRows];
  int n, chars, under, count, sel, was, gap;  // chars: of the words; gap: between two rows
  int red;  // the first lines of the words that are red
  float x, wordsX, in, tagW, plateW, plateH, timerY, rowsY;  // from the box's top
  float top, foot, high, scroll;
  float low;  // how much lower the words stand until the replies come
  float left;  // of the timer, 0 to 1
  float held;  // how far the chosen row is held, 0 to 1
  bool timed, part;  // part: not all of the words are in it
  uint32_t lineAt, rowsAt, switchAt, look;
};
Box* boxNew();
void boxLay(Box& b, const BoxIn& in, bool fresh);  // fresh: it comes anew, its line first, then its replies
bool boxRowsUp(const Box& b);
bool boxTypes(const Box& b);      // its words are still being typed
void boxHurry(Box& b);            // all its words and the replies at once
bool boxMoves(Box& b);            // it is to be drawn again
lv_area_t boxArea(const Box& b);
lv_area_t boxRow(const Box& b, int i);
lv_area_t boxTimer(const Box& b);
int boxRowAt(const Box& b, float x, float y);  // or -1
bool boxHas(const Box& b, float y);
bool boxScrolls(const Box& b, float y);
void boxPull(Box& b, float to);  // scrolls it, on Over
void boxDraw(lv_layer_t* l, const Box& b);
void boxShade(lv_layer_t* l, float x, float y, float w, float h);  // the dark behind its words, alone

// ---- hud_main.cpp
void mainSnap();                // a new snapshot: what changed in it
void mainTick();                // what is to be drawn again
void drawMain(lv_layer_t* l);
void drawTitles(lv_layer_t* l);
void listOpen(int n, float y);  // the page of titles comes, chat `n` at this height or near it
bool listRolls();               // it has a chat to scroll
float listIn(float list);       // the nearest it can stand at
int listNear(float y);          // the chat at this height, or -1
void drawChats(lv_layer_t* l);  // Page::Chats
void drawUsage(lv_layer_t* l);
void usageTick();               // the page is open
int usageOrder(int i);          // the i-th gauge's provider: nearest its limit first
bool limitedAt(int provider);
const cqlink::UsageWindow* resetOf(const cqlink::Usage& u);  // the window it waits for, or null; its reset may be past or 0
void say(const char* text);     // the character says it, for some seconds
bool saying();
void sayStop();
void sayNow();                  // what it says when tapped

// ---- hud_menu.cpp: the pages of all the usage and of the alerts
// Panel view's firmware has of these drawAlerts, alertsOpen and alertsTick, in panel/pages.cpp.
void drawHexes(lv_layer_t* l);  // Page::Ring
void hexesTick();
void drawAlerts(lv_layer_t* l);  // Page::Alerts, a row of them, one in the middle
void alertsTick();
void alertsOpen();              // the row at its first
void alertsHold();              // a finger takes the row, pulls it sideways, and lifts
void alertsPull(float dx);
void alertsLet(float dx);
void alertsEase(float eased, bool held);  // once a pass: on to its place; `held`: a finger has it
int alertAt(float x, float y);  // the alert under a finger, or -1; the words are the middle one's
bool alertsGo(int i);           // brings it to the middle; true: it is there already
#if CHATQ_DEV
void alertsDemo(cqlink::Snapshot& s, cqlink::Cards& c);  // the first one goes
#endif

// ---- hud_card.cpp
bool cardBegin();
// a finger comes down on the card at x, y; true: on the waiting question's bubble
bool cardChoiceDown(float x, float y, uint32_t downAt);
void cardOpen(int row);
void cardClose();
bool cardTick();                // false: the chat is gone
void cardScroll(float dy);
bool cardNewest(float x, float y);  // a tap on the button back to the newest      // since cardHold()
void cardHold();
void cardMove(int rows);        // to another chat, `rows` from the one at cardHold()
void cardLet();                 // the finger lifted
const cqlink::Row* cardRow();
bool keyAt(float x, float y, pen::Key& k);  // a key that can be pressed
void cardAct(pen::Key k);
void keyPress(pen::Key k);      // it blinks, on whichever page it is
bool keyBlinks();               // the blink is not over
bool keyOut(pen::Key k);        // in one of its dark halves
void keyTick();                 // once a pass, first
void keyMoved(pen::Key k, float x, float y);  // drawn at x, y: again, if the blink has moved
void drawCard(lv_layer_t* l);
#if CHATQ_DEV
void cardDemo();
void cardAskDemo(int step, cqlink::Cards& cards);  // demo 40 to 47, the card open
#endif

// ---- hud_settings.cpp
void settingsOpen();
void settingsTick();
void settingsHold();                     // a drag begins, goes on, and is let go with its speed
void settingsScroll(float dy);
void settingsThrow();
bool settingsPulls(float x, float y, bool down);  // a pull from here, down or sideways, closes the page
void settingsDown(float x, float y);     // a finger comes down
bool settingsHeld(uint32_t held, const Hooks& hooks);  // and stays, for so long; true: a held row has done its work
void settingsLet();                      // it is off the row
bool settingsTap(float x, float y, const Hooks& hooks);  // false: not on a row
void drawSettings(lv_layer_t* l);

// ---- hud_pages.cpp
void askOpen(kit::AlertKind kind, uint32_t id);
bool askTick();                          // false: it is gone
bool askTap(float x, float y);           // true: answered
uint32_t askNow();
kit::AlertKind askNowKind();
void drawAsk(lv_layer_t* l);
float dayDeg(int64_t utc);               // where a time stands on a day's dial
void leftText(char* out, size_t cap, int64_t ms);  // "2 h 8 m"

// ---- hud_face.cpp: the clock at rest, and the battery as a cable goes in
void faceOpen(bool charge);
void faceTick();
void drawFace(lv_layer_t* l);
void bolt(lv_layer_t* l, float x, float y, float z, uint32_t rgb);  // about its middle, 18 * z high

// ---- hud_answer.cpp
bool answerBegin();
void answerForget();                     // the session ended: its text goes
void answerOpen(kit::AlertKind kind, uint32_t id);
bool answerTick();                       // false: the card is gone
uint32_t answerId();
kit::AlertKind answerKind();
void answerTap(float x, float y, uint32_t downAt);
bool answerAllowAt(float x, float y, uint32_t downAt);  // "Allow once" can be held here
void answerAllow(uint32_t downAt);
void answerHeld();                       // g.held moved
bool answerScrolls(float y);
void answerHold();
void answerScroll(float dy);
bool answerBack();                       // to the question before
void drawAnswer(lv_layer_t* l);
// shared with hud_choice.cpp
constexpr uint32_t kAnswerGuardMs = 600;  // what has just come up takes no answer: a second tap, a finger already on its way
constexpr uint32_t kAnswerLateMs = 5000;  // still a card: the answer was not taken
// an answer that went out, while its card is still there: one record for both pages
struct Sent {
  uint32_t id;  // the alert's; 0: free
  uint32_t at;
  uint32_t n;    // 0: no `ans` behind it (the demo)
  uint32_t why;  // a new `why` is a new chance
  uint8_t picks[cqlink::kQuestions];
};
const Sent* answerSent(uint32_t id);  // or null
// Refused or not taken: the record goes and it says what to show, else null. `why` is the
// question's now, null for a permit.
const char* answerSettle(uint32_t id, const char* why);
// Seals, queues and records an answer to `p` (`allow`) or to `a` (`picks`); false: not sent.
bool answerSeal(uint32_t id, const cqlink::PermitCard* p, bool allow, const cqlink::AskCard* a, const uint8_t* picks);
bool answerStamped(bool btn, int64_t until);  // it takes an answer, and one can be stamped
bool drawable(const lv_font_t* f, const char* s);  // every character of it is in the font
#if CHATQ_DEV
void answerDemo(cqlink::Cards& c, int64_t now);
#endif

// ---- hud_choice.cpp: the waiting question of the open chat, and those answered from
// here. All of it but the drawing: a card lays its talk with these and draws the bits.
// A "set" is one bubble's questions: 0 the waiting one, 1 and up the answered ones.
constexpr int kChoiceSets = 5;
constexpr int kChoiceLines = 60;  // of a question's words, wrapped
struct ChoiceStyle {
  const lv_font_t *font, *about;  // the leads and labels; the descriptions
  float x, w;                     // the bubble, across
  float line, sub, first;         // a line of each, and a first line's baseline from its top
};
enum class ChoiceInk : uint8_t { Bright, Dim, Faint };
struct ChoiceBit {
  bool mark;       // a mark about (x, y), else a line of words with its baseline at y
  bool multi, on;  // of a mark: square rather than round, and ticked
  bool about;      // of words: in ChoiceStyle::about
  ChoiceInk ink;
  int16_t x;  // as ChoiceStyle::x is
  int32_t y;  // from the bubble's top
  const char* text;
};
struct ChoiceBubble {
  float y, h;  // its top in the talk, as given to choiceLay()
  const ChoiceBit* bits;
  int count;
};

bool choiceBegin();
void choiceForget();  // the session ended: its text goes (answerForget() calls it)
void choiceOpen();    // the card opens, or moves to another chat
// Once a pass while the card is up, `card` null until it is read. A new number: the talk
// is to be laid out again.
uint32_t choiceTick(const cqlink::Card* card, const char* key);
bool choiceShown();                  // a question stands after the talk
uint32_t choiceAlert();              // its alert's id while cards.ask has it, else 0
int choiceRow(uint32_t id);          // the listed row of that question alert's chat, or -1
int choiceAnswered(int turn);        // the set to draw in this turn's place, or -1
int choiceCount(int set);            // its questions, which go before its bubble as Claude's words
const char* choiceQuestion(int set, int i);
int64_t choiceAsked(int set);        // when they were asked, epoch ms, 0 when not said
bool choiceSaysCall(const char* tool);  // the state line's call only says the question again
void choiceLayBegin();                   // the talk is laid out anew
// The set's bubble at `y` of the talk; null with nothing to pick. Stands until choiceLayBegin().
const ChoiceBubble* choiceLay(int set, const ChoiceStyle& st, float y);
const ChoiceBubble* choiceBubble(int set);  // the one laid out
const char* choiceHint();  // "Hold to send" or "sending...", null for neither
const char* choiceWhy();   // the dim line under the waiting bubble, "" for none
float choiceGauge();       // of the waiting bubble, 0 to 1
// The finger, x across the glass and y in the talk. Down: true on the waiting bubble. Above
// `seen`, in the talk's y, no row shows, and none is ticked.
bool choiceDown(float x, float y, uint32_t downAt, float seen);
void choiceHold(uint32_t held);  // still down and not moved: sends at 800 ms, once
void choiceCancel();             // it moved, left, or a second one came: nothing is sent or ticked
bool choiceUp();                 // lifted; true: it was the bubble's, a tap on a row has ticked it
// Where the waiting bubble stands on the glass after a layout or a pull. A move not the
// finger's own takes no touch for a moment.
void choicePlaced(float screenY, bool pulled);
bool choiceOpens();  // true once a question: the card is to show its top
#if CHATQ_DEV
void choiceDemo(int step, cqlink::Card& card, cqlink::Cards& cards, const char* key);
#endif

// ---- hud_talk.cpp: the PC's lines and the question menu
bool talkBegin();
void talkTick();                // the PC's line: comes, turns its boxes, ends
bool lineComes();               // one is shown, or kept for the screen to light
void talkCover();               // a page or a banner comes over: the line ends, the menu closes
bool lineOn();                  // a line of the PC's is on show
void lineTap(uint32_t downAt);  // to the next box; on the last, it is dismissed
void lineStop(const char* how);  // "done" or "dismissed", told to the PC
void drawLine(lv_layer_t* l);
const char* talkMood();         // the line's or the menu's, null with neither up
const char* talkVoice();        // the character's name as the PC last said it, or ""
void menuAsk();                 // a tap on the character: the menu, or the firmware's own words
bool menuAsked();               // and it is on its way
bool menuCame();                // what was asked for is there: open Page::Talk
bool menuTick();                // the page is open; false: it is to close
void menuLeft();                // the page is gone
bool menuTap(float x, float y, uint32_t downAt);  // true: close
bool menuScrolls(float y);
void menuHold();
void menuScroll(float dy);
void drawTalk(lv_layer_t* l);
#if CHATQ_DEV
bool talkDemo(int step);        // true: open Page::Talk
#endif

// ---- hud_banner.cpp
void bannerStart(const char* kind, const char* key, const char* title);
bool bannerOn();
bool bannerHeld();
const char* bannerMood();
void bannerTick();
void bannerStop();
void bannerHold(bool hold);  // it is not seen: it stops, and goes on once it is
void drawBanner(lv_layer_t* l);

// ---- hud_transfer.cpp: a skin arrives, or the PC is waited for
void transferTick(uint32_t landed, wlan::State air);
const char* linkLost();  // why there is no PC, "" while there is or it is waited for
bool transferOn();
void drawTransfer(lv_layer_t* l);

}  // namespace hud
