/*******************************************************************************
 * Size: 10 px
 * Bpp: 4
 * Opts: --font native/overlay/fonts/Rajdhani-SemiBold.ttf --symbols CONETI .0123456789UPLADG%RS --size 10 --bpp 4 --no-compress --format lvgl --lv-include lvgl.h --lv-font-name font_head -o device/src/ui/fonts/font_head.c
 ******************************************************************************/

#ifdef LV_LVGL_H_INCLUDE_SIMPLE
#include "lvgl.h"
#else
#include "lvgl.h"
#endif

#ifndef FONT_HEAD
#define FONT_HEAD 1
#endif

#if FONT_HEAD

/*-----------------
 *    BITMAPS
 *----------------*/

/*Store the image of the glyphs*/
static LV_ATTRIBUTE_LARGE_CONST const uint8_t glyph_bitmap[] = {
    /* U+0020 " " */

    /* U+0025 "%" */
    0x5a, 0xb0, 0x92, 0x7, 0x38, 0x3a, 0x0, 0x39,
    0x98, 0x30, 0x0, 0x0, 0xb7, 0x96, 0x0, 0x65,
    0xb0, 0xb0, 0xb, 0x9, 0x99,

    /* U+002E "." */
    0x43, 0x87,

    /* U+0030 "0" */
    0x2d, 0xde, 0x56, 0x90, 0x5a, 0x69, 0x4, 0xb6,
    0x90, 0x4b, 0x69, 0x5, 0xa2, 0xdd, 0xe5,

    /* U+0031 "1" */
    0x4d, 0x85, 0x88, 0x7, 0x80, 0x78, 0x7, 0x80,
    0x68,

    /* U+0032 "2" */
    0x3d, 0xdd, 0x17, 0x70, 0xa5, 0x0, 0x2d, 0x20,
    0x5c, 0x30, 0x4d, 0x10, 0x7, 0xfd, 0xd4,

    /* U+0033 "3" */
    0x3d, 0xdd, 0x37, 0x70, 0x86, 0x0, 0xbe, 0x10,
    0x0, 0x96, 0x77, 0x8, 0x63, 0xdd, 0xd1,

    /* U+0034 "4" */
    0x0, 0x7f, 0x30, 0x1, 0xcb, 0x30, 0xa, 0x4b,
    0x30, 0x3a, 0xb, 0x30, 0x8d, 0xdf, 0xe1, 0x0,
    0xa, 0x30,

    /* U+0035 "5" */
    0x6f, 0xee, 0x46, 0x90, 0x0, 0x6d, 0xbc, 0x21,
    0x20, 0x87, 0x68, 0x8, 0x72, 0xdd, 0xd2,

    /* U+0036 "6" */
    0x2d, 0xdd, 0x37, 0x80, 0x0, 0x7e, 0xdc, 0x37,
    0x80, 0x69, 0x79, 0x6, 0x92, 0xdd, 0xe3,

    /* U+0037 "7" */
    0xbe, 0xee, 0x0, 0x6a, 0x0, 0xd3, 0x4, 0xc0,
    0xb, 0x50, 0x2e, 0x0,

    /* U+0038 "8" */
    0x2d, 0xde, 0x76, 0x90, 0x4b, 0x1e, 0xce, 0x55,
    0xa0, 0x4a, 0x69, 0x4, 0xb1, 0xdd, 0xe5,

    /* U+0039 "9" */
    0x2d, 0xde, 0x37, 0x80, 0x78, 0x78, 0x6, 0x92,
    0xcd, 0xe9, 0x0, 0x7, 0x82, 0xdd, 0xd3,

    /* U+0041 "A" */
    0x1, 0xf9, 0x0, 0x6, 0xae, 0x0, 0xb, 0x4c,
    0x30, 0xf, 0x8, 0x80, 0x5f, 0xcd, 0xc0, 0x96,
    0x0, 0xe1,

    /* U+0043 "C" */
    0x1d, 0xde, 0x75, 0xa0, 0x2d, 0x69, 0x0, 0x6,
    0x90, 0x0, 0x5a, 0x2, 0xd1, 0xdd, 0xe7,

    /* U+0044 "D" */
    0x4f, 0xde, 0x84, 0xb0, 0x1e, 0x4b, 0x1, 0xe4,
    0xb0, 0x1e, 0x4b, 0x1, 0xe4, 0xfd, 0xe8,

    /* U+0045 "E" */
    0x4f, 0xdd, 0x34, 0xb0, 0x0, 0x4f, 0xdc, 0x4,
    0xb0, 0x0, 0x4b, 0x0, 0x4, 0xfd, 0xd3,

    /* U+0047 "G" */
    0x1d, 0xde, 0x65, 0xa0, 0x3c, 0x69, 0x0, 0x6,
    0x93, 0xdb, 0x5a, 0x3, 0xc1, 0xdd, 0xe7,

    /* U+0049 "I" */
    0x3b, 0x3c, 0x3c, 0x3c, 0x3c, 0x3b,

    /* U+004C "L" */
    0x4b, 0x0, 0x4, 0xb0, 0x0, 0x4b, 0x0, 0x4,
    0xb0, 0x0, 0x4b, 0x0, 0x4, 0xfd, 0xd3,

    /* U+004E "N" */
    0x4d, 0x0, 0xd1, 0x4f, 0x80, 0xd1, 0x4b, 0xd2,
    0xd1, 0x4b, 0x4b, 0xd1, 0x4b, 0xa, 0xf1, 0x4a,
    0x2, 0xf1,

    /* U+004F "O" */
    0x1d, 0xde, 0x75, 0xa0, 0x2e, 0x69, 0x1, 0xe6,
    0x90, 0x1e, 0x5a, 0x2, 0xe1, 0xdd, 0xe7,

    /* U+0050 "P" */
    0x4f, 0xde, 0x64, 0xb0, 0x3c, 0x4b, 0x3, 0xc4,
    0xfd, 0xd6, 0x4b, 0x0, 0x4, 0xb0, 0x0,

    /* U+0052 "R" */
    0x4f, 0xde, 0x60, 0x4b, 0x3, 0xc0, 0x4b, 0x4,
    0xb0, 0x4f, 0xcf, 0x40, 0x4b, 0xd, 0x30, 0x4b,
    0x4, 0xc0,

    /* U+0053 "S" */
    0x1d, 0xde, 0x65, 0xa0, 0x3b, 0x2e, 0x74, 0x0,
    0x26, 0xb9, 0x59, 0x2, 0xd1, 0xdd, 0xe7,

    /* U+0054 "T" */
    0xae, 0xfd, 0x20, 0x5a, 0x0, 0x5, 0xa0, 0x0,
    0x5a, 0x0, 0x5, 0xa0, 0x0, 0x4a, 0x0,

    /* U+0055 "U" */
    0x4a, 0x1, 0xe5, 0xa0, 0x1e, 0x5a, 0x1, 0xe5,
    0xa0, 0x1e, 0x4b, 0x2, 0xe1, 0xdd, 0xe7
};


/*---------------------
 *  GLYPH DESCRIPTION
 *--------------------*/

static const lv_font_fmt_txt_glyph_dsc_t glyph_dsc[] = {
    {.bitmap_index = 0, .adv_w = 0, .box_w = 0, .box_h = 0, .ofs_x = 0, .ofs_y = 0} /* id = 0 reserved */,
    {.bitmap_index = 0, .adv_w = 38, .box_w = 0, .box_h = 0, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 0, .adv_w = 117, .box_w = 7, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 21, .adv_w = 32, .box_w = 2, .box_h = 2, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 23, .adv_w = 84, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 38, .adv_w = 52, .box_w = 3, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 47, .adv_w = 78, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 62, .adv_w = 81, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 77, .adv_w = 85, .box_w = 6, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 95, .adv_w = 80, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 110, .adv_w = 82, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 125, .adv_w = 66, .box_w = 4, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 137, .adv_w = 85, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 152, .adv_w = 82, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 167, .adv_w = 88, .box_w = 6, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 185, .adv_w = 86, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 200, .adv_w = 89, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 215, .adv_w = 77, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 230, .adv_w = 87, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 245, .adv_w = 40, .box_w = 2, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 251, .adv_w = 72, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 266, .adv_w = 93, .box_w = 6, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 284, .adv_w = 88, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 299, .adv_w = 84, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 314, .adv_w = 87, .box_w = 6, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 332, .adv_w = 88, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 347, .adv_w = 69, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0},
    {.bitmap_index = 362, .adv_w = 89, .box_w = 5, .box_h = 6, .ofs_x = 0, .ofs_y = 0}
};

/*---------------------
 *  CHARACTER MAPPING
 *--------------------*/

static const uint8_t glyph_id_ofs_list_0[] = {
    0, 0, 0, 0, 0, 1, 0, 0,
    0, 0, 0, 0, 0, 0, 2, 0,
    3, 4, 5, 6, 7, 8, 9, 10,
    11, 12, 0, 0, 0, 0, 0, 0,
    0, 13, 0, 14, 15, 16, 0, 17,
    0, 18, 0, 0, 19, 0, 20, 21,
    22, 0, 23, 24, 25, 26
};

/*Collect the unicode lists and glyph_id offsets*/
static const lv_font_fmt_txt_cmap_t cmaps[] =
{
    {
        .range_start = 32, .range_length = 54, .glyph_id_start = 1,
        .unicode_list = NULL, .glyph_id_ofs_list = glyph_id_ofs_list_0, .list_length = 54, .type = LV_FONT_FMT_TXT_CMAP_FORMAT0_FULL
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
const lv_font_t font_head = {
#else
lv_font_t font_head = {
#endif
    .get_glyph_dsc = lv_font_get_glyph_dsc_fmt_txt,    /*Function pointer to get glyph's data*/
    .get_glyph_bitmap = lv_font_get_bitmap_fmt_txt,    /*Function pointer to get glyph's bitmap*/
    .line_height = 6,          /*The maximum line height required by the font*/
    .base_line = 0,             /*Baseline measured from the bottom of the line*/
#if !(LVGL_VERSION_MAJOR == 6 && LVGL_VERSION_MINOR == 0)
    .subpx = LV_FONT_SUBPX_NONE,
#endif
#if LV_VERSION_CHECK(7, 4, 0) || LVGL_VERSION_MAJOR >= 8
    .underline_position = -1,
    .underline_thickness = 1,
#endif
    .dsc = &font_dsc,          /*The custom font data. Will be accessed by `get_glyph_bitmap/dsc` */
#if LV_VERSION_CHECK(8, 2, 0) || LVGL_VERSION_MAJOR >= 9
    .fallback = NULL,
#endif
    .user_data = NULL,
};



#endif /*#if FONT_HEAD*/

