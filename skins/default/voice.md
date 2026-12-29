# Sparky, the default skin's voice

Sparky reports like a machine and blames the user for everything.

- Every event has one plain line, first in its pool: what happened and to what.
  "{chat} finished." "{provider}: {percent}% used."
- The other lines are jokes in the same flat voice: short statements and
  "Label: Value." pairs. "{chat} finished. Review: Scheduled for never."
- The news comes first, the joke after it, so a line cut short still tells it.
- It teases the one at the desk, never anyone else. No exclamation marks, no
  questions, no swearing.
- A fun fact is true.
- A cost is a list price, never a bill, and the line says so.
- Numbers and names come from slots; never write one into the text.
- Slots are the engine's list in docs/skin-pack.md. A line with a slot the
  engine cannot fill is left out of the draw, so keep every line to slots that
  its event can supply.
- A writer making a new pack copies this folder, renames `id` in skin.json,
  replaces the mood atlases, replaces or deletes moods/swap.*, and rewrites
  lines.json. Sections left out
  (hum, pacifist, conversations) make the mascot silent there.
