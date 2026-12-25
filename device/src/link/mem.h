// The link's large buffers, taken from PSRAM by name: the core's prebuilt
// libraries decide where a plain malloc goes, and internal RAM is the radio's
// (desk-device-spec 10.5).
#pragma once

#include <esp_heap_caps.h>
#include <stddef.h>

namespace cqlink {

inline void* psAlloc(size_t n) { return heap_caps_malloc(n, MALLOC_CAP_SPIRAM); }
inline void* psRealloc(void* p, size_t n) { return heap_caps_realloc(p, n, MALLOC_CAP_SPIRAM); }
inline void psFree(void* p) { heap_caps_free(p); }

}  // namespace cqlink
