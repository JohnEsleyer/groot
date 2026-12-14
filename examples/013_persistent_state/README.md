# Example 13 — Persistent Session State

This example demonstrates the difference between state that lives across frames and scratch data that lives only for one frame.

`SessionState` is created before the game loop, so `score` and `best` remain available on later frames. Frame rendering happens inside `arena { ... }`; its temporary allocations are reclaimed when the block ends. Press **Space** to add a point, **R** to reset the current score, and **Escape** to exit.

This is in-memory session state, not save-to-disk persistence. The public Groot packages do not currently expose a save-file API to Ube games.

The project is self-contained: `main.ube`, `groot.toml`, and `ube.mod` show the app lifecycle, input edge checks, and long-lived game state together.
