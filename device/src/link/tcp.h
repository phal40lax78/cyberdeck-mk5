// The WiFi carrier (spec 6.1, 6.3): the listener on 47216, one proven session
// and a waiting room of two, on the "link" task. That task also runs WiFi, the
// mDNS name, and Bluetooth (ble.h) when WiFi does not reach the PC. Nothing here touches LVGL or Wire: the loop task reads what
// the session said with view().
#pragma once

#include <Arduino.h>

#include "snap.h"

namespace cqlink {
namespace tcp {

constexpr uint16_t kPort = 47216;

// what the loop task shows, copied out under a mutex
struct View {
  bool up;        // a proven session
  bool ble;       // the last one was over Bluetooth
  bool haveSnap;  // of this session
  bool stale;     // the overlay is not running
  Counts counts;
  char host[textSize(kHostChars)];  // from the last `cfg`, "" before one
  bool haveTime;                    // kept when the session ends: the clock runs on
  int64_t utcMs;                    // what the last `time` said
  int64_t atUs;                     // esp_timer then
  int32_t tz;                       // minutes east
  uint32_t forgets;                 // `bye` `forgotten` heard
  int32_t rest;                     // minutes, from `cfg`; 10 before one, 0 is never
  char skin[33];                    // the pack to wear, from the last `cfg`, "" before one
  bool hasLook;                     // a `cfg` of any session has brought the PC's theme
  Look look;
  int receiving;                    // a pack or a firmware arriving, 0 to 100; -1 otherwise
  uint32_t snaps;                   // snapshots taken, all sessions: the last one's number
  uint32_t refusals;                // acts refused so far
  char refusal[textSize(kSayChars)];  // what the last one's `ack` said
  bool timed;                       // a `time` has come in this session
  uint32_t cards;                   // moves with each `cards`, and when a session drops them
  uint32_t says;                    // moves with each `say` and `say-end`, and when a session drops the line
  uint32_t sayMs;                   // millis() when the last `say` came
  uint32_t talks;                   // the same for `talk` and `talk-end`
  // the `ack` of the last answer sent; ackN is 0 before one
  uint32_t ackN;
  bool ackOk;
  char ackSay[textSize(kSayChars)];
};

// Start the task. It reads store:: and takes over wlan::, and writes packs
// through skin::store::, which is begun first.
void begin(uint32_t fsFree);

void view(View& out);
// The last snapshot, whole; false (and `out` untouched) when there is none of
// this session. `seq` is its number, View::snaps then.
bool snapshot(Snapshot& out, uint32_t& seq);
// The last `cfg`, whole; false (and `out` untouched) before one of this session.
bool config(Cfg& out);
// The last `card`; false (and `out` untouched) when none came in this session.
// It may be of a chat asked for earlier: compare `key`. `seq` moves with each.
bool card(Card& out, uint32_t& seq);
// The open permits and questions; false (and `out` untouched) when none came
// in this session. `seq` is View::cards then.
bool cards(Cards& out, uint32_t& seq);
// The line the PC has on (spec 9.5); false (and `out` untouched) when it has
// none. The question menu's box (9.6) the same way.
bool line(Say& out);
bool menu(Talk& out);
// Queue a `said` or a `talk`; they go in the order queued. False with no
// session or a full queue. `what` is a literal; `n` and `row` below 0 are left out.
bool said(int64_t id, const char* how);
bool talk(const char* what, int64_t n = -1, int row = -1);
// Queue a sealed answer (spec 8.5). Its `n`, or 0 with no session or one still
// waiting to go. One not sent when the session ends is dropped.
uint32_t answer(const char* kind, const char* rid, const char* job, const char* act, const char* raw);
// The oldest `ev` not taken yet; false with none. Four are kept, the newest
// ones; a session's end drops them.
bool takeEv(Ev& out);
// Queue a verb (spec 8.4) for the link task; a null or empty key or arg is left
// out. False with no session or a full queue. An act not yet sent when the
// session ends is dropped.
bool act(const char* verb, const char* key, const char* arg);
// The loop task saved a pairing or a network: drop every connection, read
// again. view() says down, with no host, from the moment this returns.
void changed();
// The choice of WiFi, Bluetooth or both was saved (store::Num::Carrier): go by it.
void carrier();
// The dev build's `wifi 0`: as with no network set, until `wifi 1` or a restart.
void noWifi(bool on);
// A new WiFi from a phone (sys/hotspot.h): while on, there is no link. Off, the
// settings are read again.
void hotspot(bool on);
// for `stat`: the loop task owns the power chip and the file system
void setBattery(int percent);  // below 0: none
void setFsFree(uint32_t bytes);

// for the `net` command
struct Info {
  bool listening;
  bool proven;
  const char* ble;  // ble::word()
  int waiting;
  const char* lastEnd;  // why the last connection ended
  uint32_t stackFree;
};
Info info();

}  // namespace tcp
}  // namespace cqlink
