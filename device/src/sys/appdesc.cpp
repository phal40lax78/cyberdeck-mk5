// What this image says it is (spec 10.6): an update is taken only from a project
// of this name and of the version offered. It takes the place of the framework's
// own, weak one, which calls every sketch `arduino-lib-builder`. The build fills in the
// ELF's hash.
#include <esp_app_desc.h>
#include <esp_idf_version.h>
#include <sdkconfig.h>

#include "../link/cable.h"

extern "C" const esp_app_desc_t esp_app_desc;
const __attribute__((section(".rodata_desc"), used)) esp_app_desc_t esp_app_desc = {
    .magic_word = ESP_APP_DESC_MAGIC_WORD,
    .secure_version = 0,
    .reserv1 = {},
    .version = CHATQ_FW,
    .project_name = "chatq-device",
    .time = __TIME__,
    .date = __DATE__,
    .idf_ver = IDF_VER,
    .app_elf_sha256 = {},
    .min_efuse_blk_rev_full = CONFIG_ESP_EFUSE_BLOCK_REV_MIN_FULL,
    .max_efuse_blk_rev_full = CONFIG_ESP_EFUSE_BLOCK_REV_MAX_FULL,
    .mmu_page_size = 31 - __builtin_clz(CONFIG_MMU_PAGE_SIZE),
    .reserv3 = {},
    .reserv2 = {},
};
