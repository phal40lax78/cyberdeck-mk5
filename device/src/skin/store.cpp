#include "store.h"

#include <ArduinoJson.h>
#include <LittleFS.h>
#include <freertos/FreeRTOS.h>
#include <freertos/semphr.h>
#include <mbedtls/sha256.h>
#include <string.h>

#include <atomic>

#include "../link/mem.h"
#include "pack.h"  // the head and the limits

namespace skin {
namespace store {

namespace {

constexpr const char* kDir = "/skins";
// The ids of the packs, a line each, oldest stored first: the device has no
// clock of its own, so the files' times say nothing.
constexpr const char* kOrder = "/skins/order";
constexpr size_t kPathSize = 48;  // "/skins/", the id, ".part"
constexpr size_t kSrcSize = 17;
constexpr uint32_t kHourMs = 60 * 60 * 1000;
constexpr int kHeld = 4;  // files the player has open at once, with room to spare

struct Entry {
  char id[kIdSize];
  char src[kSrcSize];
};

struct Held {
  char id[kIdSize];
  File file;
};

// under the Lock
Entry g_packs[kMost];  // oldest first
int g_count = 0;
Held g_held[kHeld];
int g_next = 0;

uint32_t g_total = 0;  // 0: no file system
std::atomic<uint32_t> g_free{0};
std::atomic<uint32_t> g_generation{0};
std::atomic<int> g_percent{-1};
portMUX_TYPE g_showMux = portMUX_INITIALIZER_UNLOCKED;
char g_onShow[kIdSize] = {};  // under g_showMux

// the transfer under way, the link task's: there is one while g_part is open
File g_part;
char g_id[kIdSize];
uint32_t g_size = 0, g_got = 0;
bool g_failed = false;
uint8_t g_want[32];
mbedtls_sha256_context g_sha;
uint32_t g_storedAt[kFilesAnHour];  // millis() of the last ones, since boot
uint32_t g_stored = 0;

SemaphoreHandle_t mutex() {
  static SemaphoreHandle_t h = xSemaphoreCreateMutex();
  return h;
}

void packPath(char (&out)[kPathSize], const char* id) { snprintf(out, sizeof(out), "%s/%s.cqs", kDir, id); }
void partPath(char (&out)[kPathSize], const char* id) { snprintf(out, sizeof(out), "%s/%s.part", kDir, id); }

// the id of "<id>.cqs"
bool idOf(const char* name, char (&out)[kIdSize]) {
  const size_t n = strlen(name);
  if (n <= 4 || n - 4 >= kIdSize || strcmp(name + n - 4, ".cqs")) return false;
  memcpy(out, name, n - 4);
  out[n - 4] = 0;
  return validId(out);
}

// usedBytes() walks the whole file system
void measure() { g_free = g_total ? g_total - static_cast<uint32_t>(LittleFS.usedBytes()) : 0; }

bool shown(const char* id) {
  portENTER_CRITICAL(&g_showMux);
  const bool same = !strcmp(g_onShow, id);
  portEXIT_CRITICAL(&g_showMux);
  return same;
}

// The head and the manifest of the file at `path`: true for a version 1 pack of
// `id`, and then `src` is its.
bool readPack(const char* path, const char* id, char (&src)[kSrcSize]) {
  File f = LittleFS.open(path, "r");
  if (!f) return false;
  uint8_t head[kHead];
  bool ok = f.read(head, kHead) == kHead && !memcmp(head, "CQSK", 4) && head[4] == 1 && head[5] == 0;
  const uint32_t m = static_cast<uint32_t>(head[8]) | static_cast<uint32_t>(head[9]) << 8 |
                     static_cast<uint32_t>(head[10]) << 16 | static_cast<uint32_t>(head[11]) << 24;
  ok = ok && m && m <= kManifestMax;
  uint8_t* text = ok ? static_cast<uint8_t*>(cqlink::psAlloc(m)) : nullptr;
  ok = text && f.read(text, m) == m;
  if (ok) {
    JsonDocument doc(cqlink::psramAllocator());
    ok = deserializeJson(doc, reinterpret_cast<const char*>(text), m) == DeserializationError::Ok &&
         !strcmp(doc["id"] | "", id);
    if (ok) strlcpy(src, doc["src"] | "", sizeof(src));
  }
  cqlink::psFree(text);
  f.close();
  return ok;
}

// ---- the list, all under the Lock

int find(const char* id) {
  for (int i = 0; i < g_count; i++) {
    if (!strcmp(g_packs[i].id, id)) return i;
  }
  return -1;
}

void unlist(int at) {
  memmove(g_packs + at, g_packs + at + 1, (--g_count - at) * sizeof(Entry));
}

// LittleFS renames and removes no open file, so what open() gave for this pack
// is closed first. The copy kept here shares the reader's handle: the reader's
// File reads nothing from now on, and generation() tells it to open again.
void closeHeld(const char* id) {
  for (Held& h : g_held) {
    if (h.file && !strcmp(h.id, id)) h.file.close();
  }
}

bool erase(const char* id) {
  char path[kPathSize];
  packPath(path, id);
  closeHeld(id);
  const bool ok = LittleFS.remove(path);
  const int at = find(id);
  if (ok && at >= 0) unlist(at);
  return ok;
}

// as the newest
void add(const char* id, const char* src) {
  const int at = find(id);
  if (at >= 0) {
    unlist(at);
  } else if (g_count == kMost) {
    // full: the oldest makes way, never the one on show
    const int old = shown(g_packs[0].id) ? 1 : 0;
    if (!erase(g_packs[old].id)) unlist(old);
  }
  Entry& e = g_packs[g_count++];
  strlcpy(e.id, id, sizeof(e.id));
  strlcpy(e.src, src, sizeof(e.src));
}

void writeOrder() {
  File f = LittleFS.open(kOrder, "w");
  if (!f) return;
  for (int i = 0; i < g_count; i++) {
    f.print(g_packs[i].id);
    f.print('\n');
  }
  f.close();
}

// every .part deleted, the packs listed
void scan() {
  LittleFS.mkdir(kDir);
  File dir = LittleFS.open(kDir);
  for (String path = dir.getNextFileName(); path.length(); path = dir.getNextFileName()) {
    char id[kIdSize], src[kSrcSize];
    if (path.endsWith(".part")) LittleFS.remove(path);
    else if (g_count < kMost && idOf(path.c_str() + strlen(kDir) + 1, id) && readPack(path.c_str(), id, src)) add(id, src);
  }
  dir.close();
  // each listed id moved to the end, in the file's order; one it does not name
  // stays before them all
  File f = LittleFS.open(kOrder, "r");
  while (f && f.available()) {
    const String id = f.readStringUntil('\n');
    const int at = find(id.c_str());
    if (at < 0) continue;
    const Entry e = g_packs[at];
    unlist(at);
    g_packs[g_count++] = e;
  }
  if (f) f.close();
}

void endPart() {
  g_part.close();
  mbedtls_sha256_free(&g_sha);
  g_percent = -1;
}

}  // namespace

Lock::Lock() { xSemaphoreTake(mutex(), portMAX_DELAY); }
Lock::~Lock() { xSemaphoreGive(mutex()); }

bool validId(const char* id) {
  size_t n = 0;
  for (; id[n]; n++) {
    const char c = id[n];
    if (n + 1 >= kIdSize || !((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_' || c == '-')) return false;
  }
  return n > 0;
}

// Also called around a format: with false before the unmount, which closes what
// open() gave, and again after.
bool begin(bool fsOk) {
  Lock l;
  for (Held& h : g_held) h.file.close();
  g_count = 0;
  g_total = fsOk ? static_cast<uint32_t>(LittleFS.totalBytes()) : 0;
  if (fsOk) scan();
  g_generation++;
  measure();
  return fsOk;
}

const char* offer(const char* name, uint32_t size, const uint8_t sha256[32]) {
  if (g_part) return "busy";
  if (strncmp(name, "skins/", 6) || !idOf(name + 6, g_id)) return "name";
  if (g_stored >= kFilesAnHour && millis() - g_storedAt[g_stored % kFilesAnHour] < kHourMs) return "busy";
  // beside the pack it replaces, which stays until the rename
  if (size > kFileMax || size + kSpare > g_free) return "room";
  char part[kPathSize];
  partPath(part, g_id);
  g_part = LittleFS.open(part, "w");
  if (!g_part) return "room";
  g_size = size;
  g_got = 0;
  g_failed = false;
  memcpy(g_want, sha256, sizeof(g_want));
  mbedtls_sha256_init(&g_sha);
  mbedtls_sha256_starts(&g_sha, 0);
  g_percent = 0;
  return "";
}

bool receiving() { return static_cast<bool>(g_part); }

bool data(const uint8_t* bytes, size_t n) {
  if (!g_part || n > g_size - g_got) return false;
  g_got += n;
  if (!g_failed) {
    mbedtls_sha256_update(&g_sha, bytes, n);
    g_failed = g_part.write(bytes, n) != n;
  }
  g_percent = static_cast<int>(g_got * 100ull / g_size);
  return true;
}

const char* finish() {
  if (!g_part) return "size";
  g_part.close();
  uint8_t sum[32];
  mbedtls_sha256_finish(&g_sha, sum);
  char part[kPathSize], path[kPathSize], src[kSrcSize];
  partPath(part, g_id);
  packPath(path, g_id);
  // a write that failed may show only once the file is closed
  File f = LittleFS.open(part, "r");
  const bool whole = f && f.size() == g_got;
  if (f) f.close();

  const char* why = "";
  if (g_failed || !whole) {
    why = "room";
  } else if (g_got != g_size) {
    why = "size";
  } else if (memcmp(sum, g_want, sizeof(sum))) {
    why = "hash";
  } else if (!readPack(part, g_id, src)) {
    why = "image";
  } else {
    Lock l;
    closeHeld(g_id);
    // over the old pack, if there is one
    if (!LittleFS.rename(part, path)) {
      why = "room";
    } else {
      add(g_id, src);
      writeOrder();
      g_generation++;
    }
  }
  if (*why) LittleFS.remove(part);
  else g_storedAt[g_stored++ % kFilesAnHour] = millis();
  endPart();
  measure();
  return why;
}

void drop() {
  if (!g_part) return;
  endPart();
  char part[kPathSize];
  partPath(part, g_id);
  LittleFS.remove(part);
  measure();
}

bool remove(const char* name) {
  char id[kIdSize];
  if (strncmp(name, "skins/", 6) || !idOf(name + 6, id) || shown(id)) return false;
  {
    Lock l;
    if (!erase(id)) return false;
    writeOrder();
    g_generation++;
  }
  measure();
  return true;
}

size_t list(cqlink::Pack* out, size_t most) {
  static Entry listed[kMost];
  Lock l;
  size_t n = 0;
  for (; n < most && n < static_cast<size_t>(g_count); n++) {
    listed[n] = g_packs[n];
    out[n] = {listed[n].id, listed[n].src};
  }
  return n;
}

uint32_t freeBytes() { return g_free; }

int percent() { return g_percent; }

void onShow(const char* id) {
  portENTER_CRITICAL(&g_showMux);
  strlcpy(g_onShow, id, sizeof(g_onShow));
  portEXIT_CRITICAL(&g_showMux);
}

uint32_t generation() { return g_generation; }

File open(const char* id) {
  if (!g_total || !validId(id)) return File();
  char path[kPathSize];
  packPath(path, id);
  File f = LittleFS.open(path, "r");
  if (!f) return File();
  int at = 0;
  while (at < kHeld && g_held[at].file) at++;
  if (at == kHeld) at = g_next++ % kHeld;
  strlcpy(g_held[at].id, id, sizeof(g_held[at].id));
  g_held[at].file = f;
  return f;
}

}  // namespace store
}  // namespace skin
