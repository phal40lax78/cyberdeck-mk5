#include "nvs.h"

#include <Preferences.h>
#include <freertos/FreeRTOS.h>
#include <freertos/semphr.h>

#include "../link/seal.h"
#include "../ui/rest.h"
#include "trace.h"

namespace store {

namespace {

constexpr const char* kSpace = "chatq";

SemaphoreHandle_t g_lock = nullptr;
Config g_now{};  // what NVS holds
Net g_nets[kNets] = {};
int g_netCount = 0;
int g_bright = rest::kBrightDefault;
bool g_anim = true;
char g_skin[33] = {};
constexpr const char* kNumKey[] = {"night", "rest", "carrier", "chime", "face"};
constexpr int kNums = 5;
int g_num[kNums] = {0, -1, kAuto, 0, kNever};
char g_minFw[16] = {};
cqlink::Look g_look{};
bool g_haveLook = false;

struct Locked {
  trace::Took took{"nvs"};
  Locked() { xSemaphoreTake(g_lock, portMAX_DELAY); }
  ~Locked() { xSemaphoreGive(g_lock); }
};

// isKey first: a getter on an absent key logs an error line
void readText(Preferences& p, const char* key, char* out, size_t cap) {
  out[0] = 0;
  if (p.isKey(key)) p.getString(key, out, cap);
}

bool writeText(Preferences& p, const char* key, const char* value) {
  // an empty value is an absent key: putString reports 0 for it either way
  if (!*value) return !p.isKey(key) || p.remove(key);
  return p.putString(key, value) == strlen(value);
}

int clampBright(int percent) { return constrain(percent, rest::kBrightMin, rest::kBrightMax); }

// `ssid` and `pass` are the newest network, as older firmware reads them; `more`
// holds the others
void loadNets(Preferences& p) {
  cqlink::wipe(g_nets, sizeof(g_nets));
  g_netCount = 0;
  readText(p, "ssid", g_nets[0].ssid, sizeof(g_nets[0].ssid));
  readText(p, "pass", g_nets[0].pass, sizeof(g_nets[0].pass));
  // none in front is none at all: older firmware forgets without removing `more`
  if (!g_nets[0].ssid[0]) return;
  g_netCount = 1;
  Net more[kNets - 1] = {};
  if (p.isKey("more") && p.getBytesLength("more") == sizeof(more) && p.getBytes("more", more, sizeof(more)) == sizeof(more)) {
    for (Net& m : more) {
      m.ssid[sizeof(m.ssid) - 1] = 0;
      m.pass[sizeof(m.pass) - 1] = 0;
      bool skip = !m.ssid[0];
      // a write cut short can leave one twice
      for (int i = 0; i < g_netCount; i++) skip = skip || !strcmp(m.ssid, g_nets[i].ssid);
      if (!skip) g_nets[g_netCount++] = m;
    }
  }
  cqlink::wipe(more, sizeof(more));
}

void load(Preferences& p) {
  cqlink::wipe(&g_now, sizeof(g_now));
  readText(p, "id", g_now.id, sizeof(g_now.id));
  readText(p, "host", g_now.host, sizeof(g_now.host));
  loadNets(p);
  const bool keys = p.isKey("key") && p.getBytes("key", g_now.key, 32) == 32 && p.isKey("akey") &&
                    p.getBytes("akey", g_now.akey, 32) == 32;
  if (!keys) g_now.id[0] = 0;
}

}  // namespace

void begin() {
  g_lock = xSemaphoreCreateMutex();
  Preferences p;
  // read-write, so the namespace exists from the first start
  if (p.begin(kSpace, false)) {
    load(p);
    if (p.isKey("bright")) g_bright = clampBright(p.getUChar("bright"));
    if (p.isKey("anim")) g_anim = p.getUChar("anim") != 0;
    for (int i = 0; i < kNums; i++) {
      if (p.isKey(kNumKey[i])) g_num[i] = p.getInt(kNumKey[i], g_num[i]);
    }
    readText(p, "skin", g_skin, sizeof(g_skin));
    readText(p, "minfw", g_minFw, sizeof(g_minFw));
    // one of another size is of another firmware
    g_haveLook = p.isKey("look") && p.getBytesLength("look") == sizeof(g_look) &&
                 p.getBytes("look", &g_look, sizeof(g_look)) == sizeof(g_look);
    p.end();
  }
}

void get(Config& out) {
  Locked l;
  out = g_now;
}

bool paired() {
  Locked l;
  return g_now.paired();
}

int nets(Net (&out)[kNets]) {
  Locked l;
  memcpy(out, g_nets, sizeof(g_nets));
  return g_netCount;
}

bool savePairing(const char* id, const uint8_t key[32], const uint8_t akey[32], const char* host) {
  Locked l;
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  if (p.isKey("id")) p.remove("id");
  const bool ok = p.putBytes("key", key, 32) == 32 && p.putBytes("akey", akey, 32) == 32 &&
                  writeText(p, "host", host) && writeText(p, "id", id);
  load(p);
  p.end();
  return ok;
}

bool saveWifi(const char* ssid, const char* pass) {
  Locked l;
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  Net more[kNets - 1] = {};
  int n = 0;
  for (int i = 0; i < g_netCount && n < kNets - 1; i++) {
    if (strcmp(g_nets[i].ssid, ssid)) more[n++] = g_nets[i];
  }
  // the others first: a power cut after it keeps the front one, which is then
  // there twice; one sent again with a new password may be gone until sent again
  const bool ok = p.putBytes("more", more, sizeof(more)) == sizeof(more) && writeText(p, "ssid", ssid) &&
                  writeText(p, "pass", pass);
  cqlink::wipe(more, sizeof(more));
  load(p);
  p.end();
  return ok;
}

bool saveHost(const char* host) {
  Locked l;
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  const bool ok = writeText(p, "host", host);
  load(p);
  p.end();
  return ok;
}

int bright() {
  Locked l;
  return g_bright;
}

bool saveBright(int percent) {
  percent = clampBright(percent);
  Locked l;
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  const bool ok = p.putUChar("bright", percent) == 1;
  if (ok) g_bright = percent;
  p.end();
  return ok;
}

bool anim() {
  Locked l;
  return g_anim;
}

bool saveAnim(bool on) {
  Locked l;
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  const bool ok = p.putUChar("anim", on) == 1;
  if (ok) g_anim = on;
  p.end();
  return ok;
}

int num(Num which) {
  Locked l;
  return g_num[static_cast<int>(which)];
}

bool saveNum(Num which, int value) {
  const int i = static_cast<int>(which);
  Locked l;
  if (g_num[i] == value) return true;
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  const bool ok = p.putInt(kNumKey[i], value) == sizeof(int32_t);
  if (ok) g_num[i] = value;
  p.end();
  return ok;
}

void skin(char* out, size_t cap) {
  Locked l;
  strlcpy(out, g_skin, cap);
}

bool saveSkin(const char* id) {
  if (strlen(id) >= sizeof(g_skin)) return false;
  Locked l;
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  const bool ok = writeText(p, "skin", id);
  if (ok) strlcpy(g_skin, id, sizeof(g_skin));
  p.end();
  return ok;
}

bool look(cqlink::Look& out) {
  Locked l;
  if (g_haveLook) out = g_look;
  return g_haveLook;
}

bool saveLook(const cqlink::Look& look) {
  Locked l;
  if (g_haveLook && !memcmp(&look, &g_look, sizeof(look))) return true;
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  const bool ok = p.putBytes("look", &look, sizeof(look)) == sizeof(look);
  if (ok) g_look = look, g_haveLook = true;
  p.end();
  return ok;
}

void minFw(char* out, size_t cap) {
  Locked l;
  strlcpy(out, g_minFw, cap);
}

bool saveMinFw(const char* fw) {
  if (strlen(fw) >= sizeof(g_minFw)) return false;
  Locked l;
  if (!strcmp(fw, g_minFw)) return true;
  Preferences p;
  if (!p.begin(kSpace, false)) return false;
  const bool ok = writeText(p, "minfw", fw);
  if (ok) strlcpy(g_minFw, fw, sizeof(g_minFw));
  p.end();
  return ok;
}

void forget() {
  Locked l;
  Preferences p;
  if (!p.begin(kSpace, false)) return;
  for (const char* k : {"id", "key", "akey", "host", "ssid", "pass", "more", "carrier"}) {
    if (p.isKey(k)) p.remove(k);
  }
  g_num[static_cast<int>(Num::Carrier)] = kAuto;  // or the next pairing's WiFi would not be joined
  load(p);
  p.end();
}

}  // namespace store
