// The device's own log (spec 10.3): each line goes to the serial port and into a
// ring in RTC memory, which a crash or a restart leaves as it was. The loop task
// moves the ring to `/log/log.txt` now and then, so what a crash cut off is
// written at the next start. Two files of 128 KB at most, the older one
// `/log/old.txt`. Never a key, a password or a `CQ1 ` line.
#pragma once

#include <stddef.h>

namespace dlog {

// First thing after the serial port: takes over the ring of the last run, and
// the core's own error lines from now on.
void begin();
// Any task, not an interrupt. No newline needed; one line, cut at 200 bytes.
void line(const char* fmt, ...) __attribute__((format(printf, 1, 2)));
// Loop task. The file system is there, or about to go (false before an unmount).
void mounted(bool ok);
// Loop task, once a loop: writes what is due, but not while the board is in `use`,
// since both cores stand still for a tenth of a second and more.
void tick(bool use);
// Loop task: all that is not written yet, before a restart on purpose.
void flush();
// The ring's last bytes as printable text. Before the first line of this run
// they are the last run's.
void tail(char* out, size_t cap);
// Both files and the ring to the serial port, for the `log` command.
void print();

}  // namespace dlog
