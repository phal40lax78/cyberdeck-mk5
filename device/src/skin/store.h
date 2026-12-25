// The skin packs on the file system (desk-device-spec 6.4, 9.4): `/skins/<id>.cqs`,
// written by the link task as a transfer arrives and read by the player.
//
// One lock guards the files. A transfer writes `/skins/<id>.part` without it (no
// reader ever opens a .part); the rename over an old pack, and a delete, take it
// and count generation() up, so that a reader drops the file it holds and opens
// the new one.
#pragma once

#include <FS.h>
#include <stddef.h>
#include <stdint.h>

#include "../link/snap.h"

namespace skin {
namespace store {

constexpr size_t kIdSize = 33;         // [a-z0-9_-]{1,32} and the 0
constexpr int kMost = 16;              // packs listed
constexpr uint32_t kSpare = 64 * 1024;  // left free after a transfer
constexpr int kFilesAnHour = 6;

bool validId(const char* id);

// Loop task, once, after the file system is mounted: the folder made, every
// .part deleted, the packs listed. False with no file system.
bool begin(bool fsOk);

// ---- the link task's

// A `file` offer. "" takes it (answer `file-go`), else the `why` of the refusal:
// `name`, `room` or `busy`.
const char* offer(const char* name, uint32_t size, const uint8_t sha256[32]);
bool receiving();
// The next bytes. False: no transfer is open, or they go past the size, which
// ends the session. A failed write is told by finish().
bool data(const uint8_t* bytes, size_t n);
// `file-end`: "" when the pack is stored, else `size`, `hash`, `image` or `room`.
const char* finish();
// The session ended: what came is deleted. Harmless with no transfer open.
void drop();
// `rm`: a `skins/` name that is not the pack on show. False: refused.
bool remove(const char* name);
// The packs for `stat`; the strings are good until the next call. Returns how many.
size_t list(cqlink::Pack* out, size_t most);
uint32_t freeBytes();
// 0 to 100 while a pack arrives, -1 otherwise. Any task.
int percent();

// ---- the player's

// The pack on show, which is not to be removed; "" for none. Any task.
void onShow(const char* id);
uint32_t generation();
// Hold while a pack file is opened, read or closed.
struct Lock {
  Lock();
  ~Lock();
};
// Under a Lock. An empty File when there is none.
File open(const char* id);

}  // namespace store
}  // namespace skin
