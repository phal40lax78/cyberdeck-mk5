// M0 screens: the LVGL 9 glue (two DMA draw buffers, flush, invalidate hook,
// touch) and the three bring-up screens: radius chart, fill test, JPEG timing.
#pragma once

#include <Arduino.h>

namespace ui {

// Allocate the two internal DMA-capable draw buffers. Call this FIRST in
// setup(), before anything else takes internal RAM (spec 10.1).
bool allocBuffers();

// lv_init, the display and the touch input. Needs hw::displayInit() done.
bool init();

// Radius chart: circles every 4 px from r205 to r233 plus a touch readout.
void showRadius();

// Fill test: R, G, B, white, black, then a moving partial rectangle.
// Prints the time and flush counts of each step.
void runFill();

// Alignment chart: a labelled bar at each edge and a ring at r 231, to see
// which way the picture sits off the glass's centre.
void showAlign();

// JPEG timing: decode 320x256 and draw it 100 times, print mean and worst ms.
void runJpeg();

// The panel off and on. While dark nothing is drawn, and a touch only wakes it.
void setDark(bool dark);
bool dark();

// The touch now or last on the glass, as tick() last read it. One that woke a
// dark screen is not in here, nor in LVGL.
struct Touch {
  bool down;
  uint32_t count;  // touches so far: a new number is a new touch
  int16_t x0, y0;  // where it began
  int16_t x, y;    // where it is, or was when it lifted
  uint32_t at;     // when it began, which may be some passes ago
  bool two;        // another finger has come down beside it
};
const Touch& touch();
// a finger is down, or one was that touch() has not told of yet
bool touching();

// Run LVGL once and feed the task watchdog. Call from loop().
void tick();

// One of the two draw buffers, for glass.cpp while LVGL draws nothing.
uint16_t* drawBuffer(int i);

#if CHATQ_DEV
// Draw the screen again and print it, one base64 line of RGB565 per row, for
// tools/shot.py. Works while the panel is dark.
void shot();

// A finger at (x, y) for a moment, read by LVGL as the glass's own.
void tap(int16_t x, int16_t y);
// The same, for a second and a half.
void hold(int16_t x, int16_t y);
// The same, moving to (x2, y2) over about 300 ms before it lifts.
void drag(int16_t x1, int16_t y1, int16_t x2, int16_t y2);
#endif

// tick() repeatedly for about `ms` milliseconds.
void pump(uint32_t ms);

}  // namespace ui
