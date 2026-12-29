#include "ota.h"

#include <Arduino.h>
#include <Update.h>
#include <esp_app_desc.h>
#include <esp_ota_ops.h>
#include <mbedtls/sha256.h>
#include <string.h>

#include <atomic>

#include "guard.h"
#include "log.h"

namespace ota {

namespace {

constexpr uint32_t kAskMs = 60000;
constexpr uint8_t kChipS3 = 9;
// an image starts with its header (24 bytes) and its first segment's (8); the
// app descriptor is the first thing in that segment
constexpr size_t kDescAt = 32;
constexpr size_t kHead = kDescAt + sizeof(esp_app_desc_t);

enum class At : uint8_t { Idle, Asking, Yes, No, Taking, Installed, Told };
std::atomic<At> g_at{At::Idle};
std::atomic<int> g_percent{-1};

// written before Asking is set and left alone until Idle
char g_fw[16];
char g_ui[12];
int64_t g_n = 0;
uint32_t g_size = 0;
uint8_t g_want[32];
uint32_t g_askedAt = 0;

// while Taking, the link task's
uint32_t g_got = 0;
bool g_failed = false;
uint8_t g_head[kHead];
mbedtls_sha256_context g_sha;

// Whether what arrived is this board's firmware, of the version offered.
// Deferred: DEFERRED.md "The desk device's firmware is not signed"
bool ours() {
  if (g_size < kHead || g_head[0] != 0xE9 || g_head[12] != kChipS3) return false;
  esp_app_desc_t d;
  memcpy(&d, g_head + kDescAt, sizeof(d));
  return d.magic_word == ESP_APP_DESC_MAGIC_WORD && !strncmp(d.project_name, "chatq-device", sizeof(d.project_name)) &&
         !strncmp(d.version, g_fw, sizeof(d.version));
}

void over() {
  g_percent = -1;
  guard::stage("");
  g_at = At::Idle;
}

}  // namespace

const char* offer(const cqlink::Offer& o) {
  if (g_at != At::Idle) return "busy";
  if (!o.fw[0]) return "image";
  if (!guard::allowed(o.fw)) return "old";
  const esp_partition_t* slot = esp_ota_get_next_update_partition(nullptr);
  if (!slot || o.size > slot->size) return "room";
  strlcpy(g_fw, o.fw, sizeof(g_fw));
  strlcpy(g_ui, o.ui, sizeof(g_ui));
  g_n = o.n;
  g_size = o.size;
  memcpy(g_want, o.sha256, sizeof(g_want));
  g_askedAt = millis();
  g_at = At::Asking;
  dlog::line("update: firmware %s offered, %lu bytes", g_fw, static_cast<unsigned long>(g_size));
  return "";
}

bool answered(const char*& why) {
  At at = g_at;
  if (at == At::Asking) {
    // unless the tap comes in this very moment
    if (millis() - g_askedAt < kAskMs || !g_at.compare_exchange_strong(at, At::No)) return false;
    why = "timeout";
  } else if (at == At::No) {
    why = "declined";
  } else if (at == At::Yes) {
    why = Update.begin(g_size, U_FLASH) ? "" : "room";
  } else {
    return false;
  }
  if (*why) {
    dlog::line("update: not installed, %s", why);
    over();
    return true;
  }
  g_got = 0;
  g_failed = false;
  mbedtls_sha256_init(&g_sha);
  mbedtls_sha256_starts(&g_sha, 0);
  g_percent = 0;
  guard::stage("update");
  g_at = At::Taking;
  return true;
}

int64_t number() { return g_n; }
bool open() { return g_at != At::Idle; }
bool receiving() { return g_at == At::Taking; }

bool data(const uint8_t* bytes, size_t n) {
  if (g_at != At::Taking || n > g_size - g_got) return false;
  if (g_got < kHead) memcpy(g_head + g_got, bytes, min<size_t>(n, kHead - g_got));
  g_got += n;
  if (!g_failed) {
    mbedtls_sha256_update(&g_sha, bytes, n);
    g_failed = Update.write(const_cast<uint8_t*>(bytes), n) != n;
  }
  g_percent = static_cast<int>(g_got * 100ull / g_size);
  return true;
}

const char* finish() {
  uint8_t sum[32];
  mbedtls_sha256_finish(&g_sha, sum);
  mbedtls_sha256_free(&g_sha);
  const char* why = "";
  if (g_got != g_size) why = "size";
  else if (g_failed) why = "room";
  else if (memcmp(sum, g_want, sizeof(sum))) why = "hash";
  else if (!ours()) why = "image";
  if (*why) {
    Update.abort();
  } else {
    // armed first: a power cut between the two then costs nothing
    if (!guard::arm() || !Update.end(true)) {
      dlog::line("update: %s", Update.errorString());
      Update.abort();
      guard::disarm();
      why = "image";
    }
  }
  if (*why) {
    dlog::line("update: firmware %s not installed, %s", g_fw, why);
    over();
    return why;
  }
  dlog::line("update: firmware %s installed, restarting", g_fw);
  g_percent = -1;
  g_at = At::Installed;
  return "";
}

void told() {
  if (g_at == At::Installed) g_at = At::Told;
}

void drop() {
  At at = g_at;
  if (at == At::Installed) return told();
  if (at == At::Idle || at == At::Told) return;
  if (at == At::Taking) {
    mbedtls_sha256_free(&g_sha);
    Update.abort();
  }
  dlog::line("update: the session ended, firmware %s not installed", g_fw);
  over();
}

int percent() { return g_percent; }

bool asking(char (&what)[40]) {
  if (g_at != At::Asking) return false;
  const char* ui = !strcmp(g_ui, "panel") ? "Panel " : !strcmp(g_ui, "character") ? "Character " : "";
  snprintf(what, sizeof(what), "%sfirmware %s", ui, g_fw);
  return true;
}

void answer(bool install) {
  At at = At::Asking;
  g_at.compare_exchange_strong(at, install ? At::Yes : At::No);
}

bool restartDue() { return g_at == At::Told; }

}  // namespace ota
