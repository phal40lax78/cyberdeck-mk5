#include "report.h"

#include <string.h>

#include "sdkconfig.h"  // CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE and friends, as the prebuilt libs were configured
#include "esp_chip_info.h"
#include "esp_flash.h"
#include "esp_heap_caps.h"
#include "esp_ota_ops.h"
#include "esp_partition.h"
#include "esp_system.h"

// esp_image_verify lives in the bootloader_support component (spec 10.3: whether
// core 3 exposes it is unverified). It is used only if its header is on the
// include path and -DM0_NO_IMAGE_VERIFY is not given. If the header is there
// but the link step cannot find the function, build with -DM0_NO_IMAGE_VERIFY.
#if !defined(M0_NO_IMAGE_VERIFY) && defined(__has_include)
#if __has_include("esp_image_format.h")
#include "esp_image_format.h"
#define M0_HAVE_IMAGE_VERIFY 1
#endif
#endif

namespace report {

static const char* resetReasonName(esp_reset_reason_t r) {
  switch (r) {
    case ESP_RST_UNKNOWN:    return "unknown";
    case ESP_RST_POWERON:    return "power-on";
    case ESP_RST_EXT:        return "external pin";
    case ESP_RST_SW:         return "software restart";
    case ESP_RST_PANIC:      return "panic";
    case ESP_RST_INT_WDT:    return "interrupt watchdog";
    case ESP_RST_TASK_WDT:   return "task watchdog";
    case ESP_RST_WDT:        return "other watchdog";
    case ESP_RST_DEEPSLEEP:  return "deep sleep exit";
    case ESP_RST_BROWNOUT:   return "brownout";
    case ESP_RST_SDIO:       return "SDIO";
    case ESP_RST_USB:        return "USB";
    case ESP_RST_JTAG:       return "JTAG";
    case ESP_RST_EFUSE:      return "eFuse error";
    case ESP_RST_PWR_GLITCH: return "power glitch";
    case ESP_RST_CPU_LOCKUP: return "CPU lock-up";
    default:                 return "?";
  }
}

static const char* otaStateName(esp_ota_img_states_t s) {
  switch (s) {
    case ESP_OTA_IMG_NEW:            return "new";
    case ESP_OTA_IMG_PENDING_VERIFY: return "pending-verify";
    case ESP_OTA_IMG_VALID:          return "valid";
    case ESP_OTA_IMG_INVALID:        return "invalid";
    case ESP_OTA_IMG_ABORTED:        return "aborted";
    case ESP_OTA_IMG_UNDEFINED:      return "undefined";
    default:                         return "?";
  }
}

static const char* typeName(uint8_t t) {
  return t == 0x00 ? "app" : t == 0x01 ? "data" : "?";
}

static void subtypeName(uint8_t type, uint8_t sub, char* out, size_t n) {
  const char* s = nullptr;
  if (type == 0x00) {  // app
    if (sub == 0x00) s = "factory";
    else if (sub == 0x20) s = "test";
    else if (sub >= 0x10 && sub <= 0x1F) {
      snprintf(out, n, "ota_%d", sub - 0x10);
      return;
    }
  } else if (type == 0x01) {  // data
    switch (sub) {
      case 0x00: s = "ota"; break;
      case 0x01: s = "phy"; break;
      case 0x02: s = "nvs"; break;
      case 0x03: s = "coredump"; break;
      case 0x04: s = "nvs_keys"; break;
      case 0x05: s = "efuse_em"; break;
      case 0x06: s = "undefined"; break;
      case 0x80: s = "esphttpd"; break;
      case 0x81: s = "fat"; break;
      case 0x82: s = "spiffs"; break;
      case 0x83: s = "littlefs"; break;
      default: break;
    }
  }
  if (s) snprintf(out, n, "%s", s);
  else snprintf(out, n, "?");
}

void markValidIfRollback() {
#if defined(CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE)
  esp_err_t e = esp_ota_mark_app_valid_cancel_rollback();
  Serial.printf("rollback: CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE is defined; esp_ota_mark_app_valid_cancel_rollback() -> %s\n",
                esp_err_to_name(e));
#else
  Serial.println("rollback: CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE is not defined; nothing to mark");
#endif
}

void printHeap(const char* when) {
  Serial.printf("heap %s: internal free %u, largest internal block %u, PSRAM free %u, largest PSRAM block %u\n", when,
                (unsigned)heap_caps_get_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT),
                (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT),
                (unsigned)heap_caps_get_free_size(MALLOC_CAP_SPIRAM),
                (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_SPIRAM));
}

void printImageVerify() {
#if defined(M0_HAVE_IMAGE_VERIFY)
  const esp_partition_t* run = esp_ota_get_running_partition();
  if (!run) {
    Serial.println("esp_image_verify: available, but there is no running partition to check");
    return;
  }
  esp_partition_pos_t pos;
  pos.offset = run->address;
  pos.size = run->size;
  esp_image_metadata_t meta;
  memset(&meta, 0, sizeof(meta));
  uint32_t t0 = millis();
  esp_err_t e = esp_image_verify(ESP_IMAGE_VERIFY_SILENT, &pos, &meta);
  Serial.printf("esp_image_verify: available (linked). Running slot '%s': %s, image length %u bytes, %u ms\n", run->label,
                esp_err_to_name(e), (unsigned)meta.image_len, (unsigned)(millis() - t0));
#else
  Serial.println("esp_image_verify: not available in this build (header not found, or M0_NO_IMAGE_VERIFY given)");
#endif
}

void printAll() {
  Serial.println();
  Serial.println("==== chatq desk device, M0 bring-up report ====");
  Serial.printf("firmware built %s %s, Arduino-ESP32 %d.%d.%d, ESP-IDF %s\n", __DATE__, __TIME__, ESP_ARDUINO_VERSION_MAJOR,
                ESP_ARDUINO_VERSION_MINOR, ESP_ARDUINO_VERSION_PATCH, ESP.getSdkVersion());

  // Chip
  esp_chip_info_t ci;
  esp_chip_info(&ci);
  Serial.printf("chip: %s, revision %u (v%u.%u), %u core(s), %u MHz, features 0x%08X\n", ESP.getChipModel(),
                (unsigned)ESP.getChipRevision(), (unsigned)(ci.revision / 100), (unsigned)(ci.revision % 100), (unsigned)ci.cores,
                (unsigned)ESP.getCpuFreqMHz(), (unsigned)ci.features);
  Serial.printf("MAC (eFuse): %012llX\n", (unsigned long long)ESP.getEfuseMac());

  // Flash: the size the image header configures, and the size the chip reports.
  uint32_t physical = 0;
  esp_err_t pe = esp_flash_get_physical_size(esp_flash_default_chip, &physical);
  uint32_t jedec = 0;
  esp_err_t je = esp_flash_read_id(esp_flash_default_chip, &jedec);
  Serial.printf("flash configured: %u bytes (%u MB); physical (esp_flash_get_physical_size): %u bytes (%u MB) [%s]\n",
                (unsigned)ESP.getFlashChipSize(), (unsigned)(ESP.getFlashChipSize() >> 20), (unsigned)physical,
                (unsigned)(physical >> 20), esp_err_to_name(pe));
  Serial.printf("flash id (esp_flash_read_id): 0x%06X [%s], speed %u Hz, mode %d\n", (unsigned)jedec, esp_err_to_name(je),
                (unsigned)ESP.getFlashChipSpeed(), (int)ESP.getFlashChipMode());

  // PSRAM
  Serial.printf("PSRAM: found %s, size %u bytes (%u MB)\n", psramFound() ? "yes" : "no", (unsigned)ESP.getPsramSize(),
                (unsigned)(ESP.getPsramSize() >> 20));
  printHeap("now");

  // Reset reason
  esp_reset_reason_t rr = esp_reset_reason();
  Serial.printf("reset reason: %d (%s)\n", (int)rr, resetReasonName(rr));

  // Partition table, every entry
  Serial.println("partition table (as the running firmware sees it):");
  Serial.println("  label     type  subtype       offset      size       hex size");
  esp_partition_iterator_t it = esp_partition_find(ESP_PARTITION_TYPE_ANY, ESP_PARTITION_SUBTYPE_ANY, nullptr);
  int count = 0;
  while (it != nullptr) {
    const esp_partition_t* p = esp_partition_get(it);
    char sub[24];
    subtypeName((uint8_t)p->type, (uint8_t)p->subtype, sub, sizeof(sub));
    Serial.printf("  %-9s %-5s %-4s 0x%02X  0x%08X  %10u  0x%X%s\n", p->label, typeName((uint8_t)p->type), sub,
                  (unsigned)p->subtype, (unsigned)p->address, (unsigned)p->size, (unsigned)p->size,
                  p->encrypted ? "  encrypted" : "");
    ++count;
    it = esp_partition_next(it);  // releases the iterator at the end
  }
  Serial.printf("  %d partition(s)\n", count);

  // Running partition, the boot partition, its state and description
  const esp_partition_t* run = esp_ota_get_running_partition();
  const esp_partition_t* boot = esp_ota_get_boot_partition();
  const esp_partition_t* next = esp_ota_get_next_update_partition(nullptr);
  Serial.printf("running partition: %s; boot partition: %s; next update slot: %s\n", run ? run->label : "(none)",
                boot ? boot->label : "(none)", next ? next->label : "(none)");
  if (run) {
    esp_ota_img_states_t st;
    esp_err_t se = esp_ota_get_state_partition(run, &st);
    if (se == ESP_OK) {
      Serial.printf("running partition OTA state (esp_ota_get_state_partition): %d (%s)\n", (int)st, otaStateName(st));
    } else {
      Serial.printf("running partition OTA state: no state (%s); expected right after the first flash\n", esp_err_to_name(se));
    }
    esp_app_desc_t desc;
    if (esp_ota_get_partition_description(run, &desc) == ESP_OK) {
      Serial.printf("app descriptor: project '%s', version '%s', IDF '%s'\n", desc.project_name, desc.version, desc.idf_ver);
    }
  }
#if defined(CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE)
  Serial.println("CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE: defined (the app's libs were built with it; the prebuilt "
                 "bootloader's own setting shows as a 'pending-verify' state after the first update, not here)");
#else
  Serial.println("CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE: not defined");
#endif
#if defined(CONFIG_ESP_TASK_WDT_INIT)
  Serial.println("CONFIG_ESP_TASK_WDT_INIT: defined (the core starts the task watchdog)");
#else
  Serial.println("CONFIG_ESP_TASK_WDT_INIT: not defined");
#endif
  printImageVerify();
  Serial.println("==== end of report ====");
}

}  // namespace report
