#include "snap.h"

#include <algorithm>
#include <string.h>

#include "mem.h"
#include "seal.h"

namespace cqlink {

namespace {

struct PsramAllocator : ArduinoJson::Allocator {
  void* allocate(size_t n) override { return psAlloc(n); }
  void deallocate(void* p) override { psFree(p); }
  void* reallocate(void* p, size_t n) override { return psRealloc(p, n); }
};

// ArduinoJson checks no UTF-8
bool utf8Ok(const uint8_t* p, size_t n) {
  for (size_t i = 0; i < n;) {
    const uint8_t c = p[i];
    size_t more;
    uint32_t v, least;
    if (c < 0x80) {
      i++;
      continue;
    } else if ((c & 0xE0) == 0xC0) {
      more = 1, v = c & 0x1F, least = 0x80;
    } else if ((c & 0xF0) == 0xE0) {
      more = 2, v = c & 0x0F, least = 0x800;
    } else if ((c & 0xF8) == 0xF0) {
      more = 3, v = c & 0x07, least = 0x10000;
    } else {
      return false;
    }
    if (n - i <= more) return false;
    for (size_t k = 1; k <= more; k++) {
      if ((p[i + k] & 0xC0) != 0x80) return false;
      v = v << 6 | (p[i + k] & 0x3F);
    }
    if (v < least || v > 0x10FFFF || (v >= 0xD800 && v <= 0xDFFF)) return false;
    i += more + 1;
  }
  return true;
}

// Counts what the parser took: it stops at the object's end and says nothing
// of what follows.
struct Counted {
  const uint8_t* p;
  size_t n, at;
  int read() { return at < n ? p[at++] : -1; }
  size_t readBytes(char* out, size_t len) {
    if (len > n - at) len = n - at;
    memcpy(out, p + at, len);
    at += len;
    return len;
  }
};

// At most `chars` characters and `size - 1` bytes, never half a character.
void copyText(char* dst, size_t size, JsonVariantConst v, size_t chars) {
  const char* s = v | "";
  size_t at = 0;
  for (size_t c = 0; s[at] && c < chars; c++) {
    size_t next = at + 1;
    while ((s[next] & 0xC0) == 0x80) next++;
    if (next >= size) break;
    at = next;
  }
  memcpy(dst, s, at);
  dst[at] = 0;
}

template <size_t N>
void copyWord(char (&dst)[N], JsonVariantConst v) {
  copyText(dst, N, v, N - 1);
}

// a key is never cut: a cut one would name nothing
bool keyFits(JsonVariantConst v, size_t size) {
  const char* s = v | "";
  return *s && strlen(s) < size;
}

uint8_t actBits(JsonArrayConst acts) {
  uint8_t bits = 0;
  for (JsonVariantConst a : acts) {
    const char* s = a | "";
    if (!strcmp(s, "continue")) bits |= kActContinue;
    else if (!strcmp(s, "dont")) bits |= kActDont;
    else if (!strcmp(s, "read")) bits |= kActRead;
    else if (!strcmp(s, "unread")) bits |= kActUnread;
    else if (!strcmp(s, "snooze")) bits |= kActSnooze;
    else if (!strcmp(s, "open")) bits |= kActOpen;
    else if (!strcmp(s, "archive")) bits |= kActArchive;
    else if (!strcmp(s, "delete")) bits |= kActDelete;
  }
  return bits;
}

// hud::row_sign's rule (native/overlay/src/hud.rs), for a PC that sends no `sg`
const char* signOf(const Row& r) {
  const char* s = r.status;
  if (!strcmp(s, "waiting") || !strcmp(s, "needs-input")) return "need";
  if (!strcmp(s, "cutoff")) return "cut";
  if (!strcmp(s, "busy") || !strcmp(s, "running")) return "work";
  if (r.unread) return "unread";
  return strcmp(s, "queued") ? "done" : "queue";
}

int hexDigit(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  if (c >= 'A' && c <= 'F') return c - 'A' + 10;
  return -1;
}

// ---- cards

// an id goes back into an answer: whole, and of plain characters
bool idFits(JsonVariantConst v, size_t size) {
  if (!keyFits(v, size)) return false;
  for (const char* s = v | ""; *s; s++) {
    if (!isalnum(static_cast<unsigned char>(*s)) && !strchr("_.:-", *s)) return false;
  }
  return true;
}

// Control characters become spaces, a line feed stays where `lines` says. True
// when all of the text fitted.
template <size_t N>
bool copyShown(char (&dst)[N], JsonVariantConst v, size_t chars, bool lines = false) {
  copyText(dst, N, v, chars);
  const size_t n = strlen(dst);
  for (size_t i = 0; i < n; i++) {
    const uint8_t c = dst[i];
    if ((c < 0x20 || c == 0x7F) && !(lines && c == '\n')) dst[i] = ' ';
  }
  return n == strlen(v | "");
}

bool permitOk(JsonObjectConst m) {
  return idFits(m["rid"], kIdSize) && idFits(m["job"], kJobSize) && idFits(m["aid"], kIdSize) &&
         idFits(m["h"], kHashSize) && *(m["tool"] | "") && *(m["what"] | "") && m["until"].as<int64_t>() > 0;
}

// a question set: one at least, each with a text and labelled options
bool questionsOk(JsonVariantConst list) {
  if (!list.size()) return false;
  for (JsonVariantConst q : list.as<JsonArrayConst>()) {
    if (!*(q["text"] | "") || !q["o"].is<JsonArrayConst>()) return false;
    for (JsonVariantConst o : q["o"].as<JsonArrayConst>()) {
      if (!*(o["l"] | "")) return false;
    }
  }
  return true;
}

// Up to kQuestions of them into `out`, their count into `count`. False when
// there were more.
bool readQuestions(JsonArrayConst list, Question (&out)[kQuestions], int& count) {
  for (JsonObjectConst q : list) {
    if (count == kQuestions) return false;
    Question& to = out[count++];
    copyShown(to.head, q["head"], 60);
    copyShown(to.text, q["text"], 600, true);
    to.multi = q["multi"] | false;
    JsonArrayConst options = q["o"];
    if (options.size() > kOptions) continue;  // not all to choose from: the PC's
    for (JsonObjectConst o : options) {
      Option& opt = to.o[to.optionCount++];
      copyShown(opt.label, o["l"], 120);
      copyShown(opt.about, o["d"], 300);
    }
  }
  return true;
}

bool askOk(JsonObjectConst m) {
  return idFits(m["rid"], kIdSize) && idFits(m["qh"], kHashSize) && idFits(m["sid8"], 9) &&
         m["until"].as<int64_t>() > 0 && questionsOk(m["q"]);
}

void readPermit(JsonObjectConst m, PermitCard& c) {
  memset(&c, 0, sizeof(c));
  strlcpy(c.rid, m["rid"], sizeof(c.rid));
  strlcpy(c.job, m["job"], sizeof(c.job));
  strlcpy(c.aid, m["aid"], sizeof(c.aid));
  strlcpy(c.h, m["h"], sizeof(c.h));
  const bool named = copyShown(c.tool, m["tool"], 64);
  // a name the link cut ends in an ellipsis, with no `part` of its own
  const size_t len = strlen(c.tool);
  const bool cut = len >= 3 && !strcmp(c.tool + len - 3, "\xE2\x80\xA6");
  const bool whole = copyShown(c.what, m["what"], 600, true);
  copyShown(c.about, m["about"], 160);
  strlcpy(c.risk, m["risk"] | "", sizeof(c.risk));
  copyShown(c.folder, m["folder"], kProjectChars);
  copyShown(c.chat, m["chat"], kTitleChars);
  c.n = m["n"] | 0;
  c.until = m["until"];
  c.part = (m["part"] | false) || !whole || !named || cut;
  c.btn = m["btn"] | false;
}

void readAsk(JsonObjectConst m, AskCard& c) {
  memset(&c, 0, sizeof(c));
  strlcpy(c.rid, m["rid"], sizeof(c.rid));
  strlcpy(c.qh, m["qh"], sizeof(c.qh));
  strlcpy(c.sid8, m["sid8"], sizeof(c.sid8));
  c.until = m["until"];
  c.btn = m["btn"] | false;
  if (keyFits(m["k"], sizeof(c.key))) strlcpy(c.key, m["k"], sizeof(c.key));
  c.at = m["at"] | static_cast<int64_t>(0);
  copyShown(c.chat, m["chat"], kTitleChars);
  copyShown(c.why, m["why"], 200);
  // an answer needs one list for every question: with one missing, none
  if (!readQuestions(m["q"].as<JsonArrayConst>(), c.q, c.count)) c.btn = false;
}

// The `most` nearest of the good ones into `out`, nearest first; the rest count
// into `more`.
template <typename T>
int readNearest(JsonArrayConst list, T* out, int most, bool (*ok)(JsonObjectConst), void (*read)(JsonObjectConst, T&),
                int& more) {
  JsonObjectConst near[kAsks];
  int n = 0;
  for (JsonObjectConst m : list) {
    if (!ok(m)) continue;
    const int64_t until = m["until"];
    int at = n;
    while (at > 0 && until < near[at - 1]["until"].template as<int64_t>()) at--;
    if (n == most) more++;
    if (at == most) continue;
    if (n < most) n++;
    for (int i = n - 1; i > at; i--) near[i] = near[i - 1];
    near[at] = m;
  }
  for (int i = 0; i < n; i++) read(near[i], out[i]);
  return n;
}

size_t finish(const JsonDocument& doc, char* out, size_t cap) {
  const size_t n = measureJson(doc);
  if (doc.overflowed() || n >= cap) return 0;
  serializeJson(doc, out, cap);
  out[n] = 0;
  return n;
}

}  // namespace

ArduinoJson::Allocator* psramAllocator() {
  static PsramAllocator a;
  return &a;
}

bool parseBody(const uint8_t* body, size_t n, JsonDocument& doc) {
  doc.clear();
  if (!utf8Ok(body, n)) return false;
  Counted r{body, n, 0};
  if (deserializeJson(doc, r) != DeserializationError::Ok) return false;
  for (size_t i = r.at; i < n; i++) {
    if (!body[i] || !strchr(" \t\r\n", body[i])) return false;
  }
  return doc.is<JsonObject>() && doc["t"].is<const char*>();
}

Msg msgType(JsonObjectConst msg) {
  const char* t = msg["t"] | "";
  if (!strcmp(t, "snap")) return Msg::Snap;
  if (!strcmp(t, "time")) return Msg::Time;
  if (!strcmp(t, "cfg")) return Msg::Cfg;
  if (!strcmp(t, "ack")) return Msg::Ack;
  if (!strcmp(t, "file")) return Msg::File;
  if (!strcmp(t, "file-end")) return Msg::FileEnd;
  if (!strcmp(t, "rm")) return Msg::Rm;
  if (!strcmp(t, "card")) return Msg::Card;
  if (!strcmp(t, "cards")) return Msg::Cards;
  if (!strcmp(t, "ev")) return Msg::Ev;
  if (!strcmp(t, "say")) return Msg::Say;
  if (!strcmp(t, "say-end")) return Msg::SayEnd;
  if (!strcmp(t, "talk")) return Msg::Talk;
  if (!strcmp(t, "talk-end")) return Msg::TalkEnd;
  if (!strcmp(t, "crash-ok")) return Msg::CrashOk;
  return Msg::Unknown;
}

void groupRows(Snapshot& s) {
  for (int i = 1; i < s.rowCount; i++) {
    for (int j = i; j < s.rowCount; j++) {
      if (strcmp(s.rows[j].project, s.rows[i - 1].project)) continue;
      std::rotate(s.rows + i, s.rows + j, s.rows + j + 1);
      break;
    }
  }
}

void readSnap(JsonObjectConst m, Snapshot& s) {
  memset(&s, 0, sizeof(s));
  s.at = m["at"].as<int64_t>();
  s.stale = m["stale"] | false;
  JsonObjectConst c = m["counts"];
  s.counts = {c["waiting"], c["busy"],       c["idle"],   c["running"],
              c["queued"],  c["needsInput"], c["cutOff"], c["unread"]};
  copyWord(s.mood, m["mood"]);
  copyWord(s.watcher, m["watcher"]);
  s.more = m["more"] | 0;

  for (JsonObjectConst u : m["usage"].as<JsonArrayConst>()) {
    if (s.usageCount == kProviders) break;
    Usage& to = s.usage[s.usageCount++];
    copyWord(to.provider, u["p"]);
    to.old = u["old"] | false;
    to.asof = u["asof"].as<int64_t>();
    if (u["exp"]["len"].as<int64_t>() > 0) {
      to.expReset = u["exp"]["reset"].as<int64_t>();
      to.expLen = u["exp"]["len"].as<int64_t>();
    }
    to.back = u["back"] | -1;
    for (JsonObjectConst w : u["w"].as<JsonArrayConst>()) {
      if (to.windowCount == kWindows) break;
      UsageWindow& win = to.windows[to.windowCount++];
      copyText(win.label, sizeof(win.label), w["l"], kLabelChars);
      win.pct = w["pct"] | 0;
      win.reset = w["reset"].as<int64_t>();
      copyWord(win.sev, w["sev"]);
      win.limited = w["lim"] | false;
    }
  }

  for (JsonObjectConst r : m["rows"].as<JsonArrayConst>()) {
    // a row left out here counts in `more`, as one the PC left out does
    if (s.rowCount == kRows || !keyFits(r["k"], kKeySize)) {
      s.more++;
      continue;
    }
    Row& to = s.rows[s.rowCount++];
    copyWord(to.key, r["k"]);
    copyWord(to.kind, r["kind"]);
    copyWord(to.status, r["st"]);
    copyText(to.title, sizeof(to.title), r["t"], kTitleChars);
    copyText(to.project, sizeof(to.project), r["f"], kProjectChars);
    copyText(to.detail, sizeof(to.detail), r["d"], kDetailChars);
    to.since = r["since"].as<int64_t>();
    to.unread = r["new"] | false;
    copyWord(to.sign, r["sg"]);
    if (!to.sign[0]) strlcpy(to.sign, signOf(to), sizeof(to.sign));
    copyWord(to.mark, r["mk"]);
    to.clockFrom = r["ck"]["from"].as<int64_t>();
    to.clockTo = r["ck"]["to"].as<int64_t>();
    to.acts = actBits(r["acts"]);
    to.quiet = (r["q"] | 0) != 0;
  }

  if (m["ask"].is<JsonObjectConst>()) {
    JsonObjectConst a = m["ask"];
    s.hasAsk = true;
    s.ask.count = a["count"] | 0;
    uint32_t h = 2166136261u;  // FNV-1a
    for (JsonVariantConst k : a["keys"].as<JsonArrayConst>()) {
      for (const char* c = k | ""; *c; c++) h = (h ^ static_cast<uint8_t>(*c)) * 16777619u;
      h = (h ^ ',') * 16777619u;
    }
    s.ask.id = h ? h : 1;
    copyText(s.ask.say, sizeof(s.ask.say), a["say"], kAskSayChars);
    s.ask.deadline = a["deadline"].as<int64_t>();
    for (JsonVariantConst t : a["titles"].as<JsonArrayConst>()) {
      if (s.ask.titleCount == kAskTitles) break;
      char* to = s.ask.titles[s.ask.titleCount++];
      copyText(to, textSize(kAskTitleChars), t, kAskTitleChars);
    }
  }

  for (JsonObjectConst r : m["reload"].as<JsonArrayConst>()) {
    if (s.reloadCount == kReloads) break;
    if (!keyFits(r["k"], kReloadKeySize)) continue;
    Reload& to = s.reloads[s.reloadCount++];
    copyWord(to.key, r["k"]);
    copyText(to.text, sizeof(to.text), r["text"], kReloadChars);
    copyWord(to.state, r["state"]);
    copyText(to.window, sizeof(to.window), r["window"], kWindowChars);
    to.seen = r["seen"].as<int64_t>();
  }

  for (JsonObjectConst n : m["notes"].as<JsonArrayConst>()) {
    if (s.noteCount == kNotes) break;
    // an overlay before `w` sends every note: of those only an error is an alert
    const bool worded = *(n["w"] | "");
    if (!worded && strcmp(n["tone"] | "", "error")) continue;
    Note& to = s.notes[s.noteCount++];
    if (worded) copyWord(to.word, n["w"]);
    else strlcpy(to.word, "ERROR", sizeof(to.word));
    copyText(to.text, sizeof(to.text), n["t"], kNoteChars);
    copyWord(to.tone, n["tone"]);
    // an overlay before these three: a whole box in the tone's colour
    strlcpy(to.fig, n["fig"] | "", sizeof(to.fig));
    to.lit = constrain(n["lit"] | 100, 0, 100);
    to.red = n["red"] | !strcmp(to.tone, "error");
  }
}

bool readTime(JsonObjectConst m, Time& t) {
  if (!m["utc"].is<int64_t>()) return false;
  t.utc = m["utc"];
  t.tz = m["tz"] | 0;
  return true;
}

namespace {

// All of the theme or none of it: half of one could leave words on their own colour.
bool readLook(JsonObjectConst m, Look& out) {
  static const char* const kNames[kLookColours] = {"text",      "dim",     "faint",   "accent", "frame",   "edge",
                                                   "track",     "ghost",   "input",   "inputEdge", "waiting", "warning",
                                                   "warn",      "busy",    "running", "idle",   "queued",  "cutoff"};
  uint32_t all[kLookColours];
  for (int i = 0; i < kLookColours; i++) {
    const char* s = m[kNames[i]] | "";
    if (strlen(s) != 8) return false;
    all[i] = 0;
    for (; *s; s++) {
      const int d = hexDigit(*s);
      if (d < 0) return false;
      all[i] = all[i] << 4 | d;
    }
  }
  const int need = m["washNeed"] | -1, work = m["washWork"] | -1;
  if (need < 0 || need > 255 || work < 0 || work > 255) return false;
  static_assert(sizeof(Look) == (kLookColours + 2) * sizeof(uint32_t), "the names above are the struct's");
  memcpy(&out, all, sizeof(all));
  out.washNeed = need;
  out.washWork = work;
  return true;
}

}  // namespace

void readCfg(JsonObjectConst m, Cfg& c) {
  memset(&c, 0, sizeof(c));
  c.rest = m["rest"] | 10;
  if (c.rest < 0 || c.rest > 120) c.rest = 10;
  copyWord(c.skin, m["skin"]);
  copyText(c.host, sizeof(c.host), m["host"], kHostChars);
  for (JsonObjectConst s : m["skins"].as<JsonArrayConst>()) {
    if (c.skinCount == kSkins) break;
    if (!keyFits(s["id"], sizeof(c.skins[0].id))) continue;
    SkinName& to = c.skins[c.skinCount++];
    copyWord(to.id, s["id"]);
    copyText(to.name, sizeof(to.name), s["name"], kSkinChars);
  }
  c.hasMute = m["mute"].is<bool>();
  c.mute = m["mute"] | false;
  c.hasLook = readLook(m["look"], c.look);
}

bool readCard(JsonObjectConst m, Card& c) {
  memset(&c, 0, sizeof(c));
  if (!keyFits(m["k"], sizeof(c.key))) return false;
  copyWord(c.key, m["k"]);
  for (JsonObjectConst t : m["todos"].as<JsonArrayConst>()) {
    if (c.todoCount == kTodos) break;
    Todo& to = c.todos[c.todoCount++];
    copyWord(to.state, t["s"]);
    copyText(to.text, sizeof(to.text), t["t"], kTodoChars);
  }
  for (JsonObjectConst t : m["turns"].as<JsonArrayConst>()) {
    if (c.turnCount == kTurns) break;
    Turn& to = c.turns[c.turnCount++];
    copyWord(to.who, t["w"]);
    copyText(to.at, sizeof(to.at), t["at"], kLabelChars);
    copyText(to.text, sizeof(to.text), t["t"], kTurnChars);
  }
  copyWord(c.old, m["old"]["s"]);
  c.pages = m["old"]["n"] | 0;
  JsonObjectConst now = m["now"];
  copyText(c.label, sizeof(c.label), now["label"], kLabelChars);
  copyWord(c.tone, now["tone"]);
  copyText(c.tool, sizeof(c.tool), now["tool"], kToolChars);
  copyText(c.what, sizeof(c.what), now["what"], kWhatChars);
  c.from = now["from"].as<int64_t>();
  JsonObjectConst ask = m["ask"];
  if (questionsOk(ask["q"])) {
    readQuestions(ask["q"].as<JsonArrayConst>(), c.ask.q, c.ask.count);
    copyShown(c.ask.why, ask["why"], 200);
    c.ask.at = ask["at"] | static_cast<int64_t>(0);
  }
  return true;
}

bool readCards(JsonObjectConst m, Cards& c) {
  if (!m["permit"].is<JsonArrayConst>() || !m["ask"].is<JsonArrayConst>()) return false;
  memset(&c, 0, sizeof(c));
  static_assert(kPermits <= kAsks, "readNearest holds kAsks");
  c.permitCount = readNearest(m["permit"].as<JsonArrayConst>(), c.permit, kPermits, permitOk, readPermit, c.more);
  c.askCount = readNearest(m["ask"].as<JsonArrayConst>(), c.ask, kAsks, askOk, readAsk, c.more);
  return true;
}

bool readEv(JsonObjectConst m, Ev& e) {
  memset(&e, 0, sizeof(e));
  if (!keyFits(m["kind"], sizeof(e.kind)) || !keyFits(m["k"], sizeof(e.key))) return false;
  e.id = m["id"] | 0u;
  copyWord(e.kind, m["kind"]);
  copyWord(e.key, m["k"]);
  copyText(e.title, sizeof(e.title), m["title"], kTitleChars);
  return true;
}

bool readAck(JsonObjectConst m, Ack& a) {
  memset(&a, 0, sizeof(a));
  if (!m["n"].is<int64_t>()) return false;
  a.n = m["n"];
  a.ok = m["ok"] | false;
  copyText(a.say, sizeof(a.say), m["say"], kSayChars);
  return true;
}

bool readSay(JsonObjectConst m, Say& s) {
  memset(&s, 0, sizeof(s));
  JsonArrayConst boxes = m["boxes"];
  if (!m["id"].is<int64_t>() || !m["endMs"].is<int64_t>() || !boxes.size()) return false;
  for (JsonVariantConst b : boxes) {
    if (!b.is<const char*>()) return false;
    if (s.boxCount < kBoxes) copyShown(s.box[s.boxCount++], b, kBoxChars);
  }
  s.id = m["id"];
  s.holdMs = m["holdMs"] | 0;
  s.endMs = static_cast<int32_t>(std::max<int64_t>(0, std::min<int64_t>(m["endMs"].as<int64_t>(), INT32_MAX)));
  copyWord(s.mood, m["mood"]);
  copyWord(s.pri, m["pri"]);
  copyShown(s.name, m["name"], kNameChars);
  return true;
}

bool readSayEnd(JsonObjectConst m, int64_t& id) {
  if (!m["id"].is<int64_t>()) return false;
  id = m["id"];
  return true;
}

bool readTalk(JsonObjectConst m, Talk& t) {
  memset(&t, 0, sizeof(t));
  if (!m["n"].is<int64_t>() || !m["text"].is<const char*>() || !m["rows"].is<JsonArrayConst>()) return false;
  for (JsonVariantConst r : m["rows"].as<JsonArrayConst>()) {
    if (!r["t"].is<const char*>()) return false;
    if (t.rowCount == kTalkRows) continue;
    TalkRow& to = t.rows[t.rowCount++];
    copyShown(to.text, r["t"], kRowChars);
    to.main = r["main"] | false;
  }
  t.n = m["n"];
  copyWord(t.mood, m["mood"]);
  copyShown(t.name, m["name"], kNameChars);
  copyShown(t.text, m["text"], kBoxChars);
  t.lit = m["lit"] | -1;
  return true;
}

bool readOffer(JsonObjectConst m, Offer& f) {
  memset(&f, 0, sizeof(f));
  if (!m["n"].is<int64_t>() || !m["name"].is<const char*>() || !m["size"].is<uint32_t>()) return false;
  f.n = m["n"];
  f.size = m["size"];
  if (keyFits(m["name"], sizeof(f.name))) strlcpy(f.name, m["name"], sizeof(f.name));
  if (keyFits(m["fw"], sizeof(f.fw))) strlcpy(f.fw, m["fw"], sizeof(f.fw));
  if (keyFits(m["ui"], sizeof(f.ui))) strlcpy(f.ui, m["ui"], sizeof(f.ui));
  const char* hex = m["sha256"] | "";
  if (!f.size || strlen(hex) != 2 * sizeof(f.sha256)) return false;
  for (size_t i = 0; i < sizeof(f.sha256); i++) {
    const int high = hexDigit(hex[2 * i]), low = hexDigit(hex[2 * i + 1]);
    if (high < 0 || low < 0) return false;
    f.sha256[i] = static_cast<uint8_t>(high << 4 | low);
  }
  return true;
}

size_t writeStat(const Stat& s, char* out, size_t cap) {
  JsonDocument doc(psramAllocator());
  doc["t"] = "stat";
  doc["id"] = s.id;
  doc["fw"] = s.fw;
  doc["ui"] = s.ui;
  doc["proto"] = s.proto;
  doc["ip"] = s.ip;
  doc["free"] = s.freeBytes;
  JsonArray packs = doc["packs"].to<JsonArray>();
  for (size_t i = 0; i < s.packCount; i++) {
    JsonObject p = packs.add<JsonObject>();
    p["id"] = s.packs[i].id;
    p["src"] = s.packs[i].src;
  }
  doc["font"] = s.font;
  if (s.rssi > 0) doc["rssi"] = nullptr;
  else doc["rssi"] = s.rssi;
  if (s.battery < 0) doc["battery"] = nullptr;
  else doc["battery"] = s.battery;
  doc["heap"] = s.heap;
  doc["up"] = s.up;
  doc["wifi"] = s.wifi;
  return finish(doc, out, cap);
}

size_t writeAct(const Act& a, char* out, size_t cap) {
  JsonDocument doc(psramAllocator());
  doc["t"] = "act";
  doc["n"] = a.n;
  doc["verb"] = a.verb;
  if (a.key && *a.key) doc["key"] = a.key;
  if (a.arg && *a.arg) doc["arg"] = a.arg;
  return finish(doc, out, cap);
}

namespace {

size_t sealed(const uint8_t akey[32], const char* prefix, const char* label, const char* mid, const Entropy& e,
              const JsonDocument& doc, char* out, size_t cap) {
  char payload[512];
  const size_t n = finish(doc, payload, sizeof(payload));
  const size_t len = n ? sealAnswer(akey, prefix, label, mid, e.iv, reinterpret_cast<const uint8_t*>(payload), n,
                                    out, cap)
                       : 0;
  wipe(payload, sizeof(payload));
  return len;
}

}  // namespace

size_t answerPermit(const uint8_t akey[32], const PermitCard& card, bool allow, const Entropy& e, int64_t ts,
                    char* out, size_t cap) {
  char nonce[23];
  b64urlEncode(e.nonce, sizeof(e.nonce), nonce);
  JsonDocument doc(psramAllocator());
  doc["v"] = 1;
  doc["act"] = allow ? "permit" : "refuse";
  doc["text"] = "";
  doc["nonce"] = nonce;
  doc["ts"] = ts;
  if (allow) doc["h"] = card.h;
  return sealed(akey, "chatq1", "chatq-alert:", card.aid, e, doc, out, cap);
}

size_t answerAsk(const uint8_t akey[32], const AskCard& card, const uint8_t picks[kQuestions], const Entropy& e,
                 int64_t ts, char* out, size_t cap) {
  static const char kIdChars[] = "abcdefghijklmnopqrstuvwxyz234567";
  char mid[sizeof(e.mid) + 1], nonce[23];
  for (size_t i = 0; i < sizeof(e.mid); i++) mid[i] = kIdChars[e.mid[i] & 31];
  mid[sizeof(e.mid)] = 0;
  b64urlEncode(e.nonce, sizeof(e.nonce), nonce);
  JsonDocument doc(psramAllocator());
  doc["v"] = 3;
  doc["act"] = "answer";
  doc["h"] = "";
  doc["id"] = card.sid8;
  doc["rid"] = card.rid;
  doc["qh"] = card.qh;
  JsonArray a = doc["a"].to<JsonArray>();
  for (int q = 0; q < card.count; q++) {
    JsonArray chosen = a.add<JsonArray>();
    for (int i = 0; i < card.q[q].optionCount; i++) {
      if (picks[q] >> i & 1) chosen.add(i);
    }
  }
  JsonArray o = doc["o"].to<JsonArray>();
  for (int q = 0; q < card.count; q++) o.add("");
  doc["nonce"] = nonce;
  doc["ts"] = ts;
  return sealed(akey, "chatq3c", "chatq-phone:", mid, e, doc, out, cap);
}

size_t writeAns(const Ans& a, char* out, size_t cap) {
  JsonDocument doc(psramAllocator());
  doc["t"] = "ans";
  doc["n"] = a.n;
  doc["kind"] = a.kind;
  doc["rid"] = a.rid;
  if (a.job && *a.job) doc["job"] = a.job;
  if (a.act && *a.act) doc["act"] = a.act;
  doc["raw"] = a.raw;
  return finish(doc, out, cap);
}

size_t writeSaid(int64_t id, const char* how, char* out, size_t cap) {
  JsonDocument doc(psramAllocator());
  doc["t"] = "said";
  doc["id"] = id;
  doc["how"] = how;
  return finish(doc, out, cap);
}

size_t writeTalk(const char* what, int64_t n, int row, char* out, size_t cap) {
  JsonDocument doc(psramAllocator());
  doc["t"] = "talk";
  doc["do"] = what;
  if (n >= 0) doc["n"] = n;
  if (row >= 0) doc["row"] = row;
  return finish(doc, out, cap);
}

size_t writePong(char* out, size_t cap) {
  JsonDocument doc(psramAllocator());
  doc["t"] = "pong";
  return finish(doc, out, cap);
}

size_t writeFileGo(int64_t n, char* out, size_t cap) {
  JsonDocument doc(psramAllocator());
  doc["t"] = "file-go";
  doc["n"] = n;
  return finish(doc, out, cap);
}

size_t writeFileOk(int64_t n, const char* why, char* out, size_t cap) {
  JsonDocument doc(psramAllocator());
  doc["t"] = "file-ok";
  doc["n"] = n;
  doc["ok"] = !*why;
  if (*why) doc["why"] = why;
  return finish(doc, out, cap);
}

}  // namespace cqlink
