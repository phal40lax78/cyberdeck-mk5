// The PC's Panel view on the round board: what the files of this folder share.
// They stand in for hud.cpp, hud_main.cpp, hud_box.cpp, hud_card.cpp,
// hud_settings.cpp, hud_talk.cpp, hud_banner.cpp, hud_transfer.cpp and
// skin/player.cpp (platformio.ini, esp32s3-175c-panel); the rest is the same.
#pragma once

#include "../hud_in.h"
#include "../../link/snap.h"
#include "../pace.h"

namespace hud {
namespace panel {

// ---- hue.cpp: Panel view's colours, which are the PC's theme (native/overlay/src/look.rs)
struct Tint {  // one that lets the ground through
  uint32_t rgb;
  uint8_t o;
};
struct Hue {
  uint32_t text, dim, faint, accent, exp;
  uint32_t frame, under;             // the ground of all; and as the PC has it, before frame's rounding
  uint32_t input;                    // a box's in the settings
  uint32_t red, amber, warn;         // what is wrong or cut off, waits, warns
  uint32_t near;                     // a gauge near its limit
  uint32_t busy, running, grey, queued;  // grey: idle, and the block of a pulled tile
  uint32_t bin, ink;                 // the red block of one, and the marks on both
  Tint edge;                         // a hairline
  Tint box;                          // a box's border in the settings
  Tint track;                        // a bar's empty part
  Tint ghost;                        // an unlit segment, a reply's ground
  uint8_t washNeed, washWork;        // of its state's colour on a tile
  bool light;                        // dark words on a light ground
};
extern Hue hue;
extern uint32_t hueSeq;                    // moves with each change of it
void wear(const cqlink::Look& look);       // the PC's: all of the glass is drawn anew
void wearSaved();                          // the last one, or the dark theme
uint32_t blend(uint32_t a, uint32_t b, float k);  // from a to b
int lightness(uint32_t rgb);               // 0 to 255
#if CHATQ_DEV
void sampleLook(int which);                // 1 dark, 2 light, 3 high contrast; 0 the PC's again
#endif

// ---- shapes.cpp: on a flat layer, clipped to l->_clip_area like pen.h's
// A box with round corners, filled; and its outline, `w` wide about the edge given, dashed when `dash` is not 0.
void rrFill(lv_layer_t* l, float x, float y, float w, float h, float r, uint32_t rgb, uint8_t o = 255);
void rrLine(lv_layer_t* l, float x, float y, float w, float h, float r, float line, uint32_t rgb, uint8_t o = 255,
            float dash = 0, float gap = 0);
// Strokes with round ends and joins, drawn as one shape: no darker where two meet.
struct Seg {
  float x0, y0, x1, y1;
};
constexpr int kSegs = 64;
void stroke(lv_layer_t* l, const Seg* s, int n, float w, uint32_t rgb, uint8_t o = 255);
// A picture in SVG's words (M L H V Q A Z, upper case), stroked `w` wide on its own grid, `k` times its size.
void path(lv_layer_t* l, const char* d, float x, float y, float k, float w, uint32_t rgb, uint8_t o = 255);
// A band about kMid with round ends, `r` its middle, the ends inside d0..d1; degrees clockwise from 12 o'clock.
void band(lv_layer_t* l, float r, float w, float d0, float d1, uint32_t rgb, uint8_t o = 255);

// The seven segment clock, `k` times the PC's size, from its top left corner; `t` is clockOf()'s.
void segments(lv_layer_t* l, const char* t, float x, float y, float k, uint32_t rgb);
// `cells` of its digits side by side, `t` at their right; a cell with none is a ghost as the clock's are.
void digits(lv_layer_t* l, const char* t, int cells, float x, float y, float k, uint32_t rgb);
float digitsWide(int cells);  // at the PC's size; they are 27 high

enum class Glyph : uint8_t { Error, Warn, Info };
void glyph(lv_layer_t* l, Glyph g, float x, float y, float k, uint32_t rgb);  // about its middle, 12 * k high
void wheel(lv_layer_t* l, float x, float y, float r, float w, float turn, uint32_t rgb);  // three quarters of a ring
enum class Bubble : uint8_t { Mine, Theirs, Reply, Lit };  // Mine and both replies have the tail at the right
void bubble(lv_layer_t* l, float x, float y, float w, float h, Bubble b);

uint32_t tone(const cqlink::Row& r);        // the colour of a chat's tile
uint32_t barTone(const cqlink::Usage& u, const cqlink::UsageWindow& w);  // by the worse of its severity and its pace
const char* letter(const cqlink::Usage& u);  // Cl, Cx, Cp, Ag, Co, or its first two
void fullName(const cqlink::Usage& u, char* out, size_t cap);  // Claude, Copilot CLI

// a heavier letter than the font has: drawn again a pixel to the right
inline void bold(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t rgb,
                 pen::Al al = pen::Al::Left) {
  pen::text(l, s, f, x, y, rgb, al);
  pen::text(l, s, f, x + 1, y, rgb, al);
}

// A battery about its middle, `k` 1 being 30 wide, filled to `percent`; with `bolted` a cable's bolt on it.
void battery(lv_layer_t* l, float x, float y, float k, float percent, bool bolted, uint32_t rgb, uint32_t under);

// ---- list.cpp: the main screen
constexpr float kS = 1.52f;                       // the list's size, of the PC's
constexpr float kListW = 112 * kS;
constexpr float kListX = 233 + 22 - kListW / 2;
constexpr float kListY = 30;                      // where it begins, not scrolled
void listTo(float px);        // g.list: scrolls the list, on Base
enum class Part : uint8_t { None, Tile, Menu, Bin };
Part partAt(float x, float y, int& row);  // what of the list is under a finger; `row` its chat
bool onList(float x, float y);            // within the list's column, a tile there or not
bool onGauges(float x, float y);          // on the usage at the rim, or near it
bool onNotes(float x, float y);           // right of the list, where the alerts stand
// One tile at a time is pulled aside, by its key since the list may change under it.
void swipeTo(int row, float px);  // the finger pulls it, px <= 0 on the glass
void swipeLet();                  // lifted: open or shut, whichever is nearer
void swipeShut();
bool swipeOpen();                 // one is open, or being pulled
bool canDelete(const cqlink::Row& r);
bool linkLost();                  // the PC is away: a page of its own on the main screen
constexpr float kTurnRest = 0.12f;  // where the opening wheel starts, in turns
void signFor(const kit::Alert& a, Glyph& shape, uint32_t& rgb);  // an alert's status glyph and its colour

// ---- pages.cpp: all the usage and the alerts, each a column of cards that scrolls
void pageDown();               // a finger comes down: a thrown column stops
bool pageCaught();             // and did stop: that touch is no tap
void pageHold();               // a drag begins, goes on, and is let go with its speed
void pageScroll(float dy);
void pageThrow();
void usageOpen();              // Page::Ring, from its top
void usageCardsTick();
void drawUsageCards(lv_layer_t* l);
bool alertPressed(float x, float y, kit::Alert& a);  // the alert whose card is under a finger
uint32_t alertsMovedAt();      // when the cards last stood elsewhere

// ---- menu.cpp: what the three dots of a pulled tile open (the PC's trayicon::row_menu)
void rowMenuOpen(int row);
bool rowMenuTick();                       // false: the chat is gone
bool rowMenuTap(float x, float y, uint32_t downAt);  // true: done, close it
bool rowMenuScrolls(float y);
void rowMenuHold();
void rowMenuScroll(float dy);
void drawRowMenu(lv_layer_t* l);          // Page::Talk

}  // namespace panel
}  // namespace hud
