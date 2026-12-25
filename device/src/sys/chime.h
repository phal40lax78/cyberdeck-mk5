// Two notes from the ES8311 when something asks for the user (spec 8.2, Settings).
#pragma once

namespace chime {

// Returns at once. One that comes while another sounds is dropped, unless it is
// to be louder or softer: then it follows. `percent`: store::Num::Chime, 0 for none.
void play(int percent);

}  // namespace chime
