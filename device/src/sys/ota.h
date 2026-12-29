// A new firmware over the link (spec 10.6): offered by the PC, asked about on
// the screen, written to the other slot as it arrives and checked before that
// slot is made the one to start from. The link task drives it; the loop task
// asks and answers.
#pragma once

#include <stddef.h>
#include <stdint.h>

#include "../link/snap.h"

namespace ota {

// ---- the link task's

// A `file` named `firmware`. "" puts the question on the screen, else the `why`
// of the refusal: `busy`, `room`, `old` or `image`.
const char* offer(const cqlink::Offer& o);
// Once a pass. True when the question is over: `why` "" is Install, and the slot
// is ready for the bytes (answer `file-go`); else `declined`, `timeout` or `room`.
bool answered(const char*& why);
int64_t number();  // the offer's `n`
bool open();       // from the offer until it is refused, installed or dropped
bool receiving();
// As skin::store's: false ends the session.
bool data(const uint8_t* bytes, size_t n);
// `file-end`: "" when the new firmware is the one to start from, else `size`,
// `hash`, `image` or `room`.
const char* finish();
// The PC has been told: the loop task may restart.
void told();
// The session ended. An installed one stays.
void drop();

// ---- any task's

int percent();  // 0 to 100 while it arrives, -1 otherwise

// ---- the loop task's

// What the question is about, as "Panel firmware 0.5.0"; false when there is none.
bool asking(char (&what)[40]);
void answer(bool install);
bool restartDue();

}  // namespace ota
