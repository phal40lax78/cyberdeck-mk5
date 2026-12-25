/*******************************************************************************
 * Size: 6 px
 * Bpp: 4
 * Opts: --font native/overlay/fonts/Rajdhani-Medium.ttf --symbols ØOTN0123456789PRCLEIA-.  --size 6 --bpp 4 --no-compress --format lvgl --lv-include lvgl.h --lv-font-name font_nums -o device/src/ui/fonts/font_nums.c
 ******************************************************************************/

#ifdef LV_LVGL_H_INCLUDE_SIMPLE
#include "lvgl.h"
#else
#include "lvgl.h"
#endif

#ifndef FONT_NUMS
#define FONT_NUMS 1
#endif

#if FONT_NUMS

/*-----------------
 *    BITMAPS
 *----------------*/

/*Store the image of the glyphs*/
static LV_ATTRIBUTE_LARGE_CONST const uint8_t glyph_bitmap[] = {
    /* U+0020 " " */

    /* U+002D "-" */
    0x43,

    /* U+002E "." */
    0x60,

    /* U+0030 "0" */
    0x56, 0x67, 0x6, 0x70, 0x65, 0x66,

    /* U+0031 "1" */
    0x57, 0x7, 0x7, 0x6,

    /* U+0032 "2" */
    0x55, 0x51, 0x16, 0x37, 0x8, 0x63,

    /* U+0033 "3" */
    0x56, 0x53, 0x6, 0x4, 0x66, 0x56,

    /* U+0034 "4" */
    0x5, 0x60, 0x66, 0x51, 0x66, 0x6a,

    /* U+0035 "5" */
    0x86, 0x37, 0x53, 0x10, 0x65, 0x55,

    /* U+0036 "6" */
    0x56, 0x28, 0x63, 0x70, 0x66, 0x66,

    /* U+0037 "7" */
    0x59, 0x20, 0x70, 0x6, 0x5, 0x10,

    /* U+0038 "8" */
    0x66, 0x77, 0x7, 0x66, 0x76, 0x67,

    /* U+0039 "9" */
    0x66, 0x56, 0x7, 0x46, 0x82, 0x65,

    /* U+0041 "A" */
    0xa, 0x10, 0x14, 0x50, 0x56, 0x70, 0x60, 0x60,

    /* U+0043 "C" */
    0x56, 0x77, 0x1, 0x70, 0x15, 0x67,

    /* U+0045 "E" */
    0x76, 0x37, 0x0, 0x76, 0x17, 0x63,

    /* U+0049 "I" */
    0x67, 0x76,

    /* U+004C "L" */
    0x60, 0x7, 0x0, 0x70, 0x7, 0x63,

    /* U+004E "N" */
    0x82, 0x60, 0x77, 0x60, 0x73, 0xa0, 0x60, 0xa0,

    /* U+004F "O" */
    0x56, 0x77, 0x7, 0x70, 0x75, 0x67,

    /* U+0050 "P" */
    0x76, 0x77, 0x6, 0x76, 0x46, 0x0,

    /* U+0052 "R" */
    0x76, 0x77, 0x6, 0x76, 0x66, 0x7,

    /* U+0054 "T" */
    0x5a, 0x20, 0x70, 0x7, 0x0, 0x60,

    /* U+00D8 "Ø" */
    0x0, 0x0, 0x56, 0xa0, 0x72, 0xa0, 0x75, 0x70,
    0x76, 0x70, 0x0, 0x0
};


/*---------------------
 *  GLYPH DESCRIPTION
 *--------------------*/

static const lv_font_fmt_txt_glyph_dsc_t glyph_dsc[] = {
    {.bitmap_index = 0, .adv_w = 0, .box_w = 0, .box_h = 0, .ofs_x = 0, .ofs_y = 0} /* id = 0 reserved */,
    {.bitmap_index = 0, .adv_w = 24, .box_w = 0, .box_h = 0, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 0, .adv_w = 30, .box_w = 2, .box_h = 1, .ofs_x = 0, .ofs_y = 1},
    {.bitmap_index = 1, .adv_w = 19, .box_w = 1, .box_h = 1, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 2, .adv_w = 50, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 8, .adv_w = 31, .box_w = 2, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 12, .adv_w = 46, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 18, .adv_w = 48, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 24, .adv_w = 50, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 30, .adv_w = 47, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 36, .adv_w = 48, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 42, .adv_w = 38, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 48, .adv_w = 50, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 54, .adv_w = 48, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 60, .adv_w = 52, .box_w = 4, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 68, .adv_w = 52, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 74, .adv_w = 46, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 80, .adv_w = 23, .box_w = 1, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 82, .adv_w = 43, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 88, .adv_w = 56, .box_w = 4, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 96, .adv_w = 53, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 102, .adv_w = 50, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 108, .adv_w = 52, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 114, .adv_w = 41, .box_w = 3, .box_h = 4, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 120, .adv_w = 54, .box_w = 4, .box_h = 6, .ofs_x = 0, .ofs_y = -1}
};

/*---------------------
 *  CHARACTER MAPPING
 *--------------------*/

static const uint16_t unicode_list_0[] = {
    0x0, 0xd, 0xe, 0x10, 0x11, 0x12, 0x13, 0x14,
    0x15, 0x16, 0x17, 0x18, 0x19, 0x21, 0x23, 0x25,
    0x29, 0x2c, 0x2e, 0x2f, 0x30, 0x32, 0x34, 0xb8
};

/*Collect the unicode lists and glyph_id offsets*/
static const lv_font_fmt_txt_cmap_t cmaps[] =
{
    {
        .range_start = 32, .range_length = 185, .glyph_id_start = 1,
        .unicode_list = unicode_list_0, .glyph_id_ofs_list = NULL, .list_length = 24, .type = LV_FONT_FMT_TXT_CMAP_SPARSE_TINY
    }
};



/*--------------------
 *  ALL CUSTOM DATA
 *--------------------*/

#if LVGL_VERSION_MAJOR == 8
/*Store all the custom data of the font*/
static  lv_font_fmt_txt_glyph_cache_t cache;
#endif

#if LVGL_VERSION_MAJOR >= 8
static const lv_font_fmt_txt_dsc_t font_dsc = {
#else
static lv_font_fmt_txt_dsc_t font_dsc = {
#endif
    .glyph_bitmap = glyph_bitmap,
    .glyph_dsc = glyph_dsc,
    .cmaps = cmaps,
    .kern_dsc = NULL,
    .kern_scale = 0,
    .cmap_num = 1,
    .bpp = 4,
    .kern_classes = 0,
    .bitmap_format = 0,
#if LVGL_VERSION_MAJOR == 8
    .cache = &cache
#endif
};



/*-----------------
 *  PUBLIC FONT
 *----------------*/

/*Initialize a public general font descriptor*/
#if LVGL_VERSION_MAJOR >= 8
const lv_font_t font_nums = {
#else
lv_font_t font_nums = {
#endif
    .get_glyph_dsc = lv_font_get_glyph_dsc_fmt_txt,    /*Function pointer to get glyph's data*/
    .get_glyph_bitmap = lv_font_get_bitmap_fmt_txt,    /*Function pointer to get glyph's bitmap*/
    .line_height = 6,          /*The maximum line height required by the font*/
    .base_line = 1,             /*Baseline measured from the bottom of the line*/
#if !(LVGL_VERSION_MAJOR == 6 && LVGL_VERSION_MINOR == 0)
    .subpx = LV_FONT_SUBPX_NONE,
#endif
#if LV_VERSION_CHECK(7, 4, 0) || LVGL_VERSION_MAJOR >= 8
    .underline_position = 0,
    .underline_thickness = 0,
#endif
    .dsc = &font_dsc,          /*The custom font data. Will be accessed by `get_glyph_bitmap/dsc` */
#if LV_VERSION_CHECK(8, 2, 0) || LVGL_VERSION_MAJOR >= 9
    .fallback = NULL,
#endif
    .user_data = NULL,
};



#endif /*#if FONT_NUMS*/

