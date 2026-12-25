// What the device does about its own crashes (spec 10.3, 10.6): after an update
// the new firmware is on probation, and the 4th fault reset before it has run
// 60 s goes back to the other slot; and each crash leaves a report, held in NVS
// until the PC has taken it. A fault is a panic, a watchdog, a brownout or a
// lock-up; a restart on purpose is none.
#pragma once

#include <stddef.h>

namespace guard {

// Once, right after dlog::begin(): the later it runs, the more of a bad
// firmware's start it cannot judge. It may restart into the other slot.
void begin();
// Loop task, once a loop.
void tick();
// What the device is doing, for a crash report; a literal. "" when nothing special.
void stage(const char* what);

// Before the other slot is made the one to start from, and undone if it is not.
bool arm();
void disarm();
// Whether `fw`, as "1.2.3", is no older than the newest that has proved itself here.
bool allowed(const char* fw);

// Link task: the report as a sealed body for the PC, "" for none, and the PC's
// word that it has it.
const char* report();
void reported();

}  // namespace guard
