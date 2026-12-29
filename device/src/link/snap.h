// The link's JSON bodies (desk-device-spec 6.4, 8.1): what the PC sends, as
// plain structs with fixed limits, and what the device writes. The limits are
// those the PC cuts to (native/overlay/src/device/snap.rs); a text that is
// longer all the same is cut here on a character boundary. A field that is
// missing or of another type reads as empty, zero or false.
#pragma once

#include <ArduinoJson.h>
#include <stddef.h>
#include <stdint.h>

namespace cqlink {

ArduinoJson::Allocator* psramAllocator();

// A body as the link takes it: UTF-8, one JSON object with a text `t`. False
// ends the session.
bool parseBody(const uint8_t* body, size_t n, JsonDocument& doc);

// an unknown `t` is ignored
enum class Msg : uint8_t { Unknown, Snap, Time, Cfg, Ack, File, FileEnd, Rm, Card, Ev, Cards, Say, SayEnd, Talk, TalkEnd, CrashOk };
Msg msgType(JsonObjectConst msg);

constexpr int kRows = 128;  // the PC sends what a frame holds, which is about as many
constexpr int kProviders = 6;
constexpr int kWindows = 3;
constexpr int kAskTitles = 5;
constexpr int kReloads = 3;
constexpr int64_t kReloadMs = 30000;  // how long a reload stands, from `seen`
constexpr int kNotes = 3;
constexpr int kTodos = 12;
constexpr int kTurns = 60;  // 10, and 10 for each of the PC's 5 pages of earlier talk
constexpr int kSkins = 8;

// limits in characters; a text of n characters needs textSize(n) bytes
constexpr size_t textSize(size_t chars) { return chars * 4 + 1; }
constexpr size_t kTitleChars = 64;     // a row's and an event's
constexpr size_t kAskTitleChars = 40;
constexpr size_t kAskSayChars = 120;
constexpr size_t kProjectChars = 24;
constexpr size_t kDetailChars = 80;
constexpr size_t kReloadChars = 120;
constexpr size_t kWindowChars = 40;
constexpr size_t kNoteChars = 60;
constexpr size_t kLabelChars = 12;
constexpr size_t kSayChars = 80;
constexpr size_t kHostChars = 64;
constexpr size_t kTodoChars = 60;
constexpr size_t kTurnChars = 400;
constexpr size_t kToolChars = 16;
constexpr size_t kWhatChars = 40;
constexpr size_t kSkinChars = 16;
constexpr size_t kWordSize = 17;  // an enumeration's word, 16 ASCII characters
constexpr size_t kKeySize = 401;  // a row's key: 400 ASCII characters at most
constexpr size_t kReloadKeySize = 129;

// `Row::acts`
constexpr uint8_t kActContinue = 1;
constexpr uint8_t kActDont = 2;
constexpr uint8_t kActRead = 4;
constexpr uint8_t kActUnread = 8;
constexpr uint8_t kActSnooze = 16;
constexpr uint8_t kActOpen = 32;
constexpr uint8_t kActArchive = 64;
constexpr uint8_t kActDelete = 128;

struct Counts {
  int32_t waiting, busy, idle, running, queued, needsInput, cutOff, unread;
};

struct UsageWindow {
  char label[textSize(kLabelChars)];
  int32_t pct;
  int64_t reset;  // epoch ms, 0 when not known
  char sev[kWordSize];
  bool limited;
};

struct Usage {
  char provider[kWordSize];
  bool old;
  int64_t asof;      // when the figures were read, 0 when not known
  int64_t expReset;  // the EXP line's end; 0: no line to light
  int64_t expLen;    // ms, the whole line; above 0 whenever expReset is
  int back;          // of `windows`, the one whose reset is said; -1: none, or not sent
  int windowCount;
  UsageWindow windows[kWindows];
};

struct Row {
  char key[kKeySize];
  char kind[kWordSize];
  char status[kWordSize];
  char title[textSize(kTitleChars)];
  char project[textSize(kProjectChars)];
  char detail[textSize(kDetailChars)];
  int64_t since;  // 0 when not known
  char sign[kWordSize];  // need, unread, work, done, cut or queue; never "": from status and unread when not sent
  char mark[kWordSize];  // panel, term, run; "" is no icon
  // The row's clock: it counts down to clockTo while that is ahead, else up
  // from clockFrom; with neither there is no clock.
  int64_t clockFrom, clockTo;  // 0 when there is none
  bool unread;
  bool quiet;  // at work and silent: the work sign takes a '?'
  uint8_t acts;
};

// the ask's keys are not kept: `ask-go` carries none, the PC has them
struct Ask {
  uint32_t id;  // from its keys, never 0: another ask has another
  int32_t count;
  int titleCount;
  char titles[kAskTitles][textSize(kAskTitleChars)];
  char say[textSize(kAskSayChars)];  // the PC's sentence, "" when not sent
  int64_t deadline;  // 0 when not known
};

struct Reload {
  char key[kReloadKeySize];
  char text[textSize(kReloadChars)];
  char state[kWordSize];
  char window[textSize(kWindowChars)];
  int64_t seen;  // epoch ms, 0 when not sent
};

struct Note {
  char word[kWordSize];  // MEMORY, LEAK, STATUS, WATCHER or ERROR
  char text[textSize(kNoteChars)];
  char tone[kWordSize];  // error: its icon is red
  char fig[8];           // over its box: 92%, LEAK or ""
  uint8_t lit;           // the share of its box that is lit, 0 to 100
  bool red;              // its box and figure are red
};

// about 160 KB: psAlloc it, never a stack
struct Snapshot {
  int64_t at;
  bool stale;
  Counts counts;
  char mood[kWordSize];
  int usageCount;
  Usage usage[kProviders];
  int rowCount;
  Row rows[kRows];
  int32_t more;
  bool hasAsk;
  Ask ask;
  int reloadCount;
  Reload reloads[kReloads];
  int noteCount;
  Note notes[kNotes];
  char watcher[kWordSize];
};

struct Time {
  int64_t utc;  // ms
  int32_t tz;   // minutes east
};

struct SkinName {
  char id[33];
  char name[textSize(kSkinChars)];
};

// The PC's theme, each colour 0xAARRGGBB by look.rs's name for it: Panel view's own colours.
// One 32-bit number after another, so that two are compared and kept as bytes.
struct Look {
  uint32_t text, dim, faint, accent, frame, edge, track, ghost, input, inputEdge;
  uint32_t waiting, warning, warn, busy, running, idle, queued, cutoff;
  uint32_t washNeed, washWork;  // how strong a tile's state lies on it, of 255
};
constexpr int kLookColours = 18;

struct Cfg {
  int32_t rest;  // minutes, 0 is never; 10 when not given
  char skin[33];
  char host[textSize(kHostChars)];
  int skinCount;  // 0: the skin row is not drawn
  SkinName skins[kSkins];
  bool hasMute;  // false: the mute row is not drawn
  bool mute;
  bool hasLook;  // false: a PC that sends none, and what is worn stays
  Look look;
};

struct Todo {
  char state[kWordSize];  // done, doing or todo
  char text[textSize(kTodoChars)];
};

struct Turn {
  char who[kWordSize];           // me, ai, tool or note
  char at[textSize(kLabelChars)];  // as the PC's card words it ("10:53"), "" when not known
  char text[textSize(kTurnChars)];
};

constexpr int kQuestions = 4;  // the tool's own limits: a card past them is not answered here
constexpr int kOptions = 4;

struct Option {
  char label[textSize(120)];
  char about[textSize(300)];
};

struct Question {
  char head[textSize(60)];
  char text[textSize(600)];
  bool multi;
  int optionCount;  // 0: only the PC can answer it
  Option o[kOptions];
};

// The question a chat waits on that only the PC can answer, on its card: shown,
// never answered here. Count 0 for none.
struct ShownAsk {
  int count;
  Question q[kQuestions];
  char why[textSize(200)];  // why it cannot be answered from here, "" when not said
  int64_t at;               // when it was asked, epoch ms, 0 when not said
};

// One chat's hover card, the answer to the verb `card`. About 150 KB: psAlloc it.
struct Card {
  char key[kKeySize];
  int todoCount;
  Todo todos[kTodos];
  int turnCount;
  Turn turns[kTurns];            // oldest first
  char old[kWordSize];           // before them: more, start, full or failed; "" when the PC cannot say
  int pages;                     // of earlier talk that are in turns
  char label[textSize(kLabelChars)];  // NOW, RUNNING, WAITS, CUT OFF, QUEUED, STOPPED or FINISHED
  char tone[kWordSize];          // busy, wait, idle, queued or cut
  char tool[textSize(kToolChars)];
  char what[textSize(kWhatChars)];
  int64_t from;                  // epoch ms, 0 when not known
  ShownAsk ask;
};

// something that just happened; never sent again after a reconnect
struct Ev {
  uint32_t id;
  char kind[kWordSize];  // new, done, failed or finished
  char key[kKeySize];
  char title[textSize(kTitleChars)];
};

struct Ack {
  int64_t n;
  bool ok;
  char say[textSize(kSayChars)];
};

// The open permits and questions (spec 8.3), with the device's own caps.
constexpr int kPermits = 3;
constexpr int kAsks = 5;
constexpr size_t kIdSize = 33;  // a rid, an alert's id
constexpr size_t kJobSize = 41;
constexpr size_t kHashSize = 65;  // a digest, sent back whole

struct PermitCard {
  char rid[kIdSize], job[kJobSize], aid[kIdSize], h[kHashSize];
  char tool[textSize(64)];  // a tool's own limit
  char what[textSize(600)];
  char about[textSize(160)];
  char risk[8];  // why it is risky, a letter each; "" says nothing
  char folder[textSize(kProjectChars)];
  char chat[textSize(kTitleChars)];
  int32_t n;
  int64_t until;
  bool part;  // the PC's, or what was cut here
  bool btn;
};

struct AskCard {
  char rid[kIdSize], qh[kHashSize], sid8[9];
  char key[kKeySize];  // the row of its chat, "" when none is listed
  int64_t at;          // when it was asked, epoch ms, 0 when not said
  int64_t until;
  bool btn;
  char chat[textSize(kTitleChars)];
  char why[textSize(200)];  // why the last answer was not taken
  int count;
  Question q[kQuestions];
};

// about 200 KB: psAlloc it. Nearest `until` first; never written to flash or
// the log.
struct Cards {
  int permitCount, askCount;
  int more;  // cards past the caps
  PermitCard permit[kPermits];
  AskCard ask[kAsks];
};

// A line of the character's (spec 9.5) and the question menu's box (9.6).
constexpr int kBoxes = 12;
constexpr int kTalkRows = 9;
constexpr size_t kBoxChars = 240;  // and the menu's words
constexpr size_t kNameChars = 24;
constexpr size_t kRowChars = 60;

// about 12 KB: psAlloc it
struct Say {
  int64_t id;
  int32_t holdMs, endMs;  // endMs: how long the whole line shows
  char mood[kWordSize];
  char pri[kWordSize];
  char name[textSize(kNameChars)];
  int boxCount;  // 1 at least
  char box[kBoxes][textSize(kBoxChars)];
};

struct TalkRow {
  char text[textSize(kRowChars)];
  bool main;
};

// about 3 KB: psAlloc it
struct Talk {
  int64_t n;
  char mood[kWordSize];
  char name[textSize(kNameChars)];
  char text[textSize(kBoxChars)];  // "": a blank box
  int rowCount;
  TalkRow rows[kTalkRows];
  int lit;  // the picked row, -1: none
};

// a `file` offer (spec 6.4). Its bytes come as kind 2 frames.
struct Offer {
  int64_t n;
  char name[43];  // "skins/<32>.cqs" at the longest; "" for a longer one
  uint32_t size;
  uint8_t sha256[32];
  char fw[16];  // of `firmware` only; "" for a longer one
  char ui[12];  // the same: cable::kUi of the one offered, "" from a PC before 0.5.0
};

void readSnap(JsonObjectConst msg, Snapshot& out);
// One project's chats side by side, as Character view's quests stand: the
// projects in the order of their first chat, the PC's order within one.
void groupRows(Snapshot& s);
bool readTime(JsonObjectConst msg, Time& out);  // false: no `utc`
void readCfg(JsonObjectConst msg, Cfg& out);
bool readAck(JsonObjectConst msg, Ack& out);  // false: no integer `n`
bool readCard(JsonObjectConst msg, Card& out);  // false: no key that fits
bool readEv(JsonObjectConst msg, Ev& out);      // false: no kind, or no key that fits
// False, and `out` untouched: `permit` or `ask` is no list. A card that is
// malformed is left out whole.
bool readCards(JsonObjectConst msg, Cards& out);
// False, and `out` in no particular state: the message is malformed and is
// refused whole. `say`: an integer `id` and `endMs`, `boxes` a list of texts,
// not empty. `say-end`: an integer `id`. `talk`: an integer `n`, a text
// `text`, `rows` a list whose every row has a text `t`.
bool readSay(JsonObjectConst msg, Say& out);
bool readSayEnd(JsonObjectConst msg, int64_t& id);
bool readTalk(JsonObjectConst msg, Talk& out);
// false: no integer `n`, no `name`, a `size` that is no count of bytes, or a
// `sha256` that is not 64 hex digits
bool readOffer(JsonObjectConst msg, Offer& out);

struct Pack {
  const char* id;
  const char* src;
};

struct Stat {
  const char* id;
  const char* fw;
  const char* ui;  // which of the two firmwares: cable::kUi
  int32_t proto;
  const char* ip;
  uint32_t freeBytes;
  const Pack* packs;
  size_t packCount;
  const char* font;  // "" when there is none
  int32_t rssi;      // above 0: not known, sent as null
  int32_t battery;   // below 0: none, sent as null
  uint32_t heap;
  uint32_t up;  // seconds
  const char* wifi;
};

struct Act {
  uint32_t n;
  const char* verb;
  const char* key;  // left out when null or empty, as `arg` is
  const char* arg;
};

// The device's own random draws for one answer (spec 8.5).
struct Entropy {
  uint8_t mid[10];  // an ask's message id; a permit's is the card's `aid`
  uint8_t iv[16];
  uint8_t nonce[16];
};

// The sealed `raw` of an answer under the answer key, in the shape and key
// order of the phone's. `picks` is one bit a chosen option, per question. The
// length, or 0 if it does not fit `cap`.
constexpr size_t kRawSize = 1024;
size_t answerPermit(const uint8_t akey[32], const PermitCard& card, bool allow, const Entropy& e, int64_t ts,
                    char* out, size_t cap);
size_t answerAsk(const uint8_t akey[32], const AskCard& card, const uint8_t picks[kQuestions], const Entropy& e,
                 int64_t ts, char* out, size_t cap);

struct Ans {
  uint32_t n;
  const char* kind;  // permit or ask
  const char* rid;
  const char* job;  // left out when null or empty, as `act` is
  const char* act;
  const char* raw;
};

// The length written (a NUL follows it), or 0 if it does not fit `cap`.
size_t writeStat(const Stat& s, char* out, size_t cap);
size_t writeAct(const Act& a, char* out, size_t cap);
size_t writeAns(const Ans& a, char* out, size_t cap);
size_t writeSaid(int64_t id, const char* how, char* out, size_t cap);
// `n` and `row` below 0 are left out
size_t writeTalk(const char* what, int64_t n, int row, char* out, size_t cap);
size_t writePong(char* out, size_t cap);
size_t writeFileGo(int64_t n, char* out, size_t cap);
size_t writeFileOk(int64_t n, const char* why, char* out, size_t cap);  // "": stored

}  // namespace cqlink
