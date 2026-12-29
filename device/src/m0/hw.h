// M0 hardware bring-up: the I2C bus, the AXP2101, the CST9217 touch and the
// CO5300 panel, each brought up the way the vendor's examples do it. Nothing
// here knows LVGL.
#pragma once

#include <Arduino.h>

#include "board_175c.h"  // must precede Arduino_GFX_Library.h and XPowersLib.h users

class Arduino_CO5300;

namespace hw {

// The panel, created by displayInit(). Valid only after it returned true.
extern Arduino_CO5300* gfx;

// Wire.begin on the board's I2C pins, once.
void i2cBegin();

// Probe every address 0x08..0x77 and print each one that answers, with the
// part it most likely is (a name from board_175c.h's table, or "unknown").
void i2cScan();

// AXP2101 as the vendor's AXP sketch does it (05_LVGL_AXP2101_ADC_Data.ino):
// begin, all IRQs off, charge target, clear, PWR key IRQs and its 4 s power-off on, ADC
// measures on. Returns false if the chip does not answer.
bool pmuInit();
// One block of readings: VBUS, battery, charger state, the power key IRQ and
// every rail with its state and voltage.
void pmuReport();
// The cell's gauge in percent; below 0 when there is no cell or no AXP2101.
int batteryPercent();
// Is there power on USB, and does it go into the cell. Loop task only.
struct Supply {
  bool in, charging;
};
Supply supply();
#if CHATQ_DEV
extern int fakeCable;  // 0 out, 1 in and charging, below 0 as it is
#endif

// CST9217: the vendor's reset, begin, sleep, reset, max coordinates and
// mirror, then a task that reads it at each INT edge. Returns false if it is
// not found.
bool touchInit();
// The next step of what the finger did: where it began, where it is, its end.
// True while it is down; x and y are the first point's coordinates as the
// driver reports them, `at` the millis() it came down at.
bool touchRead(int16_t& x, int16_t& y, uint32_t& at);
// touchRead() has more to tell: a finger is down, or one was that it has not told of
bool touchWaits();
// a second finger has come down beside the one touchRead() tells
bool touchTwo();
// How many falling edges the INT pin has shown since touchInit().
uint32_t touchIntCount();
const char* touchModel();

// CO5300 over QSPI: the vendor's constructor calls, begin(), brightness.
bool displayInit();
// Blocks sent past the vendor's class, on the bus's interrupts: up to kSends at a
// time, each with a slot of its own, 0 to kSends - 1. Even sides, high byte first;
// `px` is DMA memory and stays as it is until sent() has told of its slot, and
// nothing else is written to the panel before all are. One task at a time.
constexpr int kSends = 4;
void send(int slot, int x, int y, int w, int h, const uint16_t* px);
int sent(bool wait);  // a slot whose block has gone, or -1
extern void (*beforeCommand)();  // waits until all blocks have gone
void sendOver();      // the vendor's class sends again
#if CHATQ_DEV
int busMhz();
void busMhz(int mhz);  // 40 or 80, from the next restart
#endif

// BOOT (GPIO0) and PWR (GPIO3) levels, and the touch INT edge count.
void buttonsReport();

// Look at both buttons once; call from loop(). BOOT counts when it goes down,
// PWR (the AXP2101's own key) when a short press ends.
enum class Button { None, Boot, Pwr };
Button buttonPressed();

// Cuts the board's power in the AXP2101, as PWR held for 4 s does; a press of PWR
// starts it again. Returns only if that did not work.
void powerOff();

// Writes the ES8311's registers, {address, value} each. False: it did not answer.
bool codec(const uint8_t (*regs)[2], size_t n);

// The panel's sleep and wake. The picture must be drawn again after a wake.
void screenOn(bool on);
// The panel's brightness in percent, kept over a sleep.
void brightness(int percent);

}  // namespace hw
