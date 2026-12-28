// What hud.cpp and the files of its pages share. Not for anyone else.
#pragma once

#include "../link/tcp.h"
#include "../sys/wifi.h"
#include "glass.h"
#include "hud.h"
#include "kit.h"
#include "pen.h"

namespace hud {

enum class Page : uint8_t { Main, Titles, Alerts, Usage, Card, Settings, Ask, Wait, Permit, Question, Talk, Face };

constexpr float kC = 233;
constexpr float kPitch = 37;                   // of the chats at the rim
constexpr int kSeen = 7;                       // chats that stand still; with more the list turns
constexpr pen::Pt kAskAt = {122, 386};         // the usage page's key
constexpr float kNext = 72;                    // one usage gauge to the next, inward

struct State {
  kit::Model m;
  const cqlink::tcp::View* v;
  uint32_t ms;
  bool anim;  // off: no blink, no slide, no banner
  Page page;
  float open;    // of the page over the main screen, 0 to 1
  float roll;    // the chat in the middle
  float list;    // how far the page of titles is scrolled
  float alerts;  // and the page of alerts
  float usage;   // how far the gauges are pulled in, in kNext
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

// ---- hud_box.cpp: Character view's speech box, words with replies under them
constexpr float kTopMost = 60;  // the highest a box begins
constexpr float kTopWide = 100;  // and one with words, which are wider: the rim cuts them higher up
constexpr float kLineL = 44, kLineR = 396, kLineFoot = 404;  // the words' own width; the foot with no replies
constexpr float kBoxL = 44, kBoxR = 396, kBoxFoot = 386;     // one with replies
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
  int n, under, count, sel, was, gap;  // gap: between two rows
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
void boxHurry(Box& b);            // the replies at once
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
void listOpen();                // the page of titles comes: the chats at the rim are in it
bool listRolls();               // it is longer than the glass
float listIn(float list);       // the nearest it can stand at
int listNear(float y);          // the chat at this height, or -1
void drawAlerts(lv_layer_t* l);
float alertsIn(float to);       // the nearest the alerts can stand at
int alertNear(float y);         // the alert at this height, or -1
void drawUsage(lv_layer_t* l);
void usageTick();               // the page is open
int levelUp();                  // a provider whose 5 hour window has just begun anew, once; else -1
int usageOrder(int i);          // the i-th gauge's provider: nearest its limit first
bool limitedAt(int provider);
const cqlink::UsageWindow* resetOf(const cqlink::Usage& u);  // the window it waits for, or null; its reset may be past or 0
void say(const char* text);     // the character says it, for some seconds
bool saying();
void sayStop();
void sayNow();                  // what it says when tapped

// ---- hud_card.cpp
bool cardBegin();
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
bool waitHas(int provider);              // it has a reset to wait for
void waitOpen(int provider);
bool waitTick();                         // false: the reset has come
void drawWait(lv_layer_t* l);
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
#if CHATQ_DEV
void answerDemo(cqlink::Cards& c, int64_t now);
#endif

// ---- hud_talk.cpp: the PC's lines and the question menu
bool talkBegin();
void talkTick();                // the PC's line: comes, turns its boxes, ends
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
const char* bannerMood();
void bannerTick();
void bannerStop();
void drawBanner(lv_layer_t* l);

// ---- hud_transfer.cpp: a skin arrives, or the PC is waited for
void transferTick(uint32_t landed, wlan::State air);
const char* linkLost();  // why there is no PC, "" while there is or it is waited for
bool transferOn();
void drawTransfer(lv_layer_t* l);

}  // namespace hud
