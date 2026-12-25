// Waveshare ESP32-S3-Touch-AMOLED-1.75C: every pin and I2C address, in one place.
//
// "Vendor repo" below is waveshareteam/ESP32-S3-Touch-AMOLED-1.75C (read at its
// HEAD c2f5ee1b, Apache-2.0). Paths are relative to that repo. "unverified"
// means no file there says so: M0 checks it on the board (spec 10.1, T2-1).
#pragma once

#include <stdint.h>

// XPowersLib picks its chip class from this define, so it must come before
// XPowersLib.h. Vendor: examples/arduino/libraries/board_config/pin_config.h.
#ifndef XPOWERS_CHIP_AXP2101
#define XPOWERS_CHIP_AXP2101
#endif

namespace board {

// ---- Display: CO5300, 466x466, QSPI --------------------------------------
// Vendor: examples/arduino/libraries/board_config/pin_config.h
constexpr int LCD_SDIO0 = 4;
constexpr int LCD_SDIO1 = 5;
constexpr int LCD_SDIO2 = 6;
constexpr int LCD_SDIO3 = 7;
constexpr int LCD_SCLK  = 38;
constexpr int LCD_CS    = 12;
constexpr int LCD_RESET = 1;
constexpr int LCD_WIDTH  = 466;
constexpr int LCD_HEIGHT = 466;
// Vendor: examples/arduino/examples/01_HelloWorld/01_HelloWorld.ino and
// 13_LVGL_Widgets.ino: Arduino_CO5300(bus, LCD_RESET, 0, 466, 466, 6, 0, 0, 0).
// The visible area starts 6 columns into the controller's memory.
constexpr int LCD_COL_OFFSET = 6;
// No LCD tearing-effect pin is defined in the C repo. The plain 1.75 board's
// HARDWARE_REFERENCE.md puts it on GPIO13. unverified (nothing here drives it).
constexpr int LCD_TE_PLAIN_BOARD = 13;
// Brightness is a panel command (0x51), there is no backlight pin.
// Vendor: libraries/GFX_Library_for_Arduino/src/display/Arduino_CO5300.cpp
// (setBrightness) and 13_LVGL_Widgets.ino (setBrightness(200)).
constexpr int LCD_BRIGHTNESS = 200;

// ---- I2C bus, shared by touch, PMU, IMU and the audio chips ---------------
// Vendor: pin_config.h
constexpr int IIC_SDA = 15;
constexpr int IIC_SCL = 14;

// ---- Touch: CST9217 ------------------------------------------------------
constexpr int     TP_INT = 11;  // vendor: pin_config.h
constexpr int     TP_RST = 2;   // vendor: pin_config.h
constexpr uint8_t TOUCH_ADDR = 0x5A;  // vendor: 13_LVGL_Widgets.ino touch.begin(Wire, 0x5A, ...)
                                      // and SensorLib TouchDrvCST92xx.h CST92XX_SLAVE_ADDRESS

// ---- Power: AXP2101 ------------------------------------------------------
// Vendor: XPowersLib src/REG/AXP2101Constants.h AXP2101_SLAVE_ADDRESS (0x34).
// No GPIO is wired to the PMU's IRQ line in the vendor sketches: they poll.
constexpr uint8_t PMU_ADDR = 0x34;

// ---- Other I2C parts on the same bus (scanned for; the ES8311 is the chime's)
constexpr uint8_t IMU_QMI8658_ADDR = 0x6B;  // vendor: SensorLib QMI8658Constants.h QMI8658_L_SLAVE_ADDRESS
constexpr uint8_t ADC_ES7210_ADDR  = 0x40;  // vendor: examples/arduino/examples/06_ES7210/es7210.h
constexpr uint8_t DAC_ES8311_ADDR  = 0x18;  // vendor: examples/arduino/examples/07_ES8311/es8311.h
// The product page says no RTC; the docs page's list says "RTC included"
// (spec 10.1). The plain 1.75 board has a PCF85063 at 0x51 and a TCA9554
// expander at 0x20: the scan looks for both. unverified.
constexpr uint8_t RTC_PCF85063_ADDR_PLAIN_BOARD = 0x51;
constexpr uint8_t IO_TCA9554_ADDR_PLAIN_BOARD   = 0x20;

// ---- Buttons -------------------------------------------------------------
// BOOT on GPIO0: checked on the board (2026-12-22).
constexpr int BTN_BOOT = 0;
// PWR on GPIO3: spec 10.1 says one source gives it. The C repo reads the power
// key through the AXP2101 PKEY interrupt instead (XPOWERS_AXP2101_PKEY_SHORT_IRQ,
// 05_LVGL_AXP2101_ADC_Data.ino), and so does M0: checked on the board
// (2026-12-22). What GPIO3 carries is not known; M0 only reports its level.
constexpr int BTN_PWR = 3;

// ---- Native USB (the cable) ----------------------------------------------
// The plain 1.75's HARDWARE_REFERENCE.md puts the S3's own USB on GPIO19 (D-)
// and GPIO20 (D+). Nothing else may drive them. unverified for the C board.
constexpr int USB_DM = 19;
constexpr int USB_DP = 20;

// ---- Audio pins: the chime (src/sys/chime.cpp) ----------------------------
// Vendor: pin_config.h. The two chips share the clocks; the ES7210 (the
// microphones) is not used, and its DIN is listed so nothing else claims it.
constexpr int PIN_ES7210_BCLK = 9;
constexpr int PIN_ES7210_LRCK = 45;
constexpr int PIN_ES7210_DIN  = 10;
constexpr int PIN_ES7210_MCLK = 16;
constexpr int PIN_ES8311_DOUT = 8;
constexpr int PIN_PA          = 46;  // speaker amplifier enable

// ---- LVGL draw buffers (spec 10.5) ----------------------------------------
// Two buffers of 24 lines x 466 px x 2 bytes = 22,368 bytes each, 44,736 in all,
// internal and DMA-capable, taken first thing at start.
constexpr int DRAW_LINES = 24;
constexpr int DRAW_BUF_BYTES = LCD_WIDTH * DRAW_LINES * 2;

}  // namespace board
