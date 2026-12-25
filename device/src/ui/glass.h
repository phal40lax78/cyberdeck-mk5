// The glass as a ball seen from outside (desk-device-spec 8.2): the character
// flat behind it, and before it two layers drawn flat with pen.h, off screen, and
// bent as they are put together. While it runs it owns the panel; LVGL's own
// display shows an empty screen. Loop task only, with a task of its own on core 0.
#pragma once

#include <Arduino.h>
#include <lvgl.h>

namespace glass {

constexpr int kN = 466;
constexpr float kC = 233;

// `Base` is what is on show at rest. `Over` is revealed across it from a side.
enum Layer : uint8_t { Base, Over };
enum class From : uint8_t { Right, Ten, Top, Bottom };  // Ten: 10 o'clock, where the gauge is

// Called for each part to be redrawn; `l->_clip_area` says which. Coordinates
// are flat ones: the bend comes after.
using Draw = void (*)(lv_layer_t* l);

// Once, after skin::player::build(), whose image is `img`. False: no memory.
bool begin(lv_obj_t* img);

// Take the panel (after an LVGL screen was on show) and give it back.
void take();
void leave();
bool on();

// For pen.h: what LVGL was given to draw is there after settle(); and drawn() is told of
// every place, within the clip, that something is drawn at.
void settle(lv_layer_t* l);
void drawn(int x1, int y1, int x2, int y2);

void painter(Layer layer, Draw draw);            // and all of it is to be drawn
void dirty(Layer layer);                         // all of it
void dirty(Layer layer, const lv_area_t& flat);  // this part
// What is drawn in `flat` moves down by `dy` whole pixels, up below 0; only what
// comes in at its end is drawn. It adds up until the layer is drawn next. One area
// for each layer; what is marked in it before a slide has to be marked again.
void slide(Layer layer, const lv_area_t& flat, int dy);

// The character keeps its frame in the next tick(): a new one sends the whole glass,
// and what moves under the finger is to keep up with it. Under a page that covers all,
// what is dirty in `Base` waits too.
void still();

// How much of `Over` is seen: 0 none, 1 all, its edge moving from the side. What is
// not seen yet is not drawn yet either.
void reveal(From from, float k);

// How much of the character is lost at each row, 0 to 32 (32: black). The
// function is asked for every row, at once.
void dim(uint8_t (*at)(int y));

// Once a loop: the character's next frame, what is dirty, and the picture sent
// if anything changed. True when one was sent.
bool tick(const char* mood);

// A point of the glass (a touch) in flat coordinates.
void flatOf(int x, int y, float& fx, float& fy);
// Where a point of the flat layer lands on the glass.
void toGlass(float x, float y, float& ox, float& oy);

#if CHATQ_DEV
void shot();  // for tools/shot.py, as ui::shot
struct Cost {
  uint32_t drawUs, bendUs, sendUs, frames, worstMs;
};
Cost cost();  // since the last call
#endif

}  // namespace glass
