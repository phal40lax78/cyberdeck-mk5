/**
 * LVGL configuration for the chatq desk device, milestone M0.
 *
 * Written for LVGL v9.6.1 (the tag pinned in platformio.ini). It sets only what
 * differs from LVGL's own defaults (include/lvgl/config/lv_conf_internal.h in
 * the LVGL source); every other option keeps the library default. The template
 * to compare against is lv_conf_template.h in the LVGL source.
 *
 * unverified, M0 checks: the whole file, by the first build. No LVGL 9 example
 * for this board exists (the vendor's Arduino examples bundle LVGL 8.4.0).
 */
#ifndef LV_CONF_H
#define LV_CONF_H

/*-- Colour: RGB565, native byte order in memory. The GFX library's
 *   draw16bitRGBBitmap puts the high byte first on the wire itself
 *   (Arduino_ESP32QSPI::writePixels, MSB_32_16_16_SET), so LVGL must hand it
 *   native 16-bit words. With -DM0_LVGL_SWAPPED=1 the display is set to
 *   LV_COLOR_FORMAT_RGB565_SWAPPED instead (see ui.cpp). --*/
#define LV_COLOR_FORMAT_DEFAULT LV_COLOR_FORMAT_RGB565

/*-- Draw buffers are packed: no padding at the end of a row. The flush hands
 *   the GFX library a tightly packed block of the area's width, so a stride
 *   that differs from width * 2 would corrupt the picture (spec 10.1 reports
 *   such a mismatch in another project). ui.cpp checks this at compile time. --*/
#define LV_DRAW_BUF_STRIDE_ALIGN 1
#define LV_DRAW_BUF_ALIGN 4

/*-- Memory: LVGL's own allocator, but its pool lives in PSRAM so the draw
 *   buffers' neighbours (internal RAM, needed by the radio later) stay free.
 *   The two 46-line draw buffers are taken from the internal heap by main code,
 *   not from this pool. --*/
#define LV_USE_STDLIB_MALLOC LV_STDLIB_BUILTIN
#define LV_USE_STDLIB_STRING LV_STDLIB_CLIB
#define LV_USE_STDLIB_SPRINTF LV_STDLIB_BUILTIN
#define LV_MEM_SIZE (512U * 1024U)
#define LV_MEM_POOL_INCLUDE "esp_heap_caps.h"
#define LV_MEM_POOL_ALLOC(size) heap_caps_malloc((size), MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT)

/*-- Timing: the tick comes from lv_tick_set_cb (millis), set in ui.cpp. --*/
#define LV_DEF_REFR_PERIOD 16

/*-- No operating-system layer: LVGL runs only on the Arduino loop task. --*/
#define LV_USE_OS LV_OS_NONE

/*-- Logging to Serial: ui.cpp registers the print callback. --*/
#define LV_USE_LOG 1
#define LV_LOG_LEVEL LV_LOG_LEVEL_WARN
#define LV_LOG_PRINTF 0

/*-- Fonts the M0 screens use. --*/
#define LV_FONT_MONTSERRAT_14 1
#define LV_FONT_MONTSERRAT_20 1

/*-- The codes a phone reads to join the board's hotspot. --*/
#define LV_USE_QRCODE 1

/*-- Nothing from the demos, the monitors or the assert family. --*/
#define LV_USE_PERF_MONITOR 0
#define LV_USE_MEM_MONITOR 0
#define LV_USE_ASSERT_NULL 1
#define LV_USE_ASSERT_MALLOC 1

#endif /*LV_CONF_H*/
