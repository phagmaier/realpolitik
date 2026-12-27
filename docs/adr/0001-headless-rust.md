# 0001 — One offline simulation, two ways to drive it

Accepted as a delegated engineering decision. Scope: [the Linux campaign](../SPEC.md#campaign-contract). Optimize for agents reproducing a decision in seconds, then for turn latency, modest graphics and a maintainable player interface. This is a stack selection, not a claim that any build or benchmark has passed.

## Decision

Use stable Rust in a [Cargo workspace](https://doc.rust-lang.org/cargo/reference/workspaces.html). One language, one lockfile, separately [testable packages](https://doc.rust-lang.org/cargo/commands/cargo-test.html#package-selection). Pin the selected toolchain with mise, use a locked Nix development shell for native Linux prerequisites and keep graphics dependencies out of headless targets. Resolve exact versions when each dependency first enters the lockfile, not in the game rules. Prefer standard library facilities and typed, versioned JSON via Serde for editable rules, scenarios, saves and diagnostic interchange.

| Owner | Boundary |
| --- | --- |
| `crates/sim` | Owns rules, world transitions, content validation, actor observations, order validation and events. No file access, clock, window, policy decisions for computer players or network. |
| `crates/rivals` | Consumes observations and produces orders plus optional reasoning traces. Its persistent memory is explicit. No privileged world reference. |
| `crates/worldgen` | Makes a map and the starting places from a seed, and checks the [start rules](../rules/world.md#starts). Uses only the simulation's public types. No seats, orders or file access. |
| `crates/session` | Seats a new campaign on a generated world, advances actors, owns the simulation, rival memories, the player's [standing orders](../SPEC.md#standing-orders) and [event log](../SPEC.md#interface), checks save/replay versions and orchestrates persistence. The desktop words the events. |
| `crates/lab` | Command-line scenario runner for agents. Reads small fixtures, later runs campaigns, resumes saves and reports divergences. No alternate rules engine. |
| `crates/desktop` | Native Linux window, 2D map, controls, audio if needed and local file selection. Renders player observations. Uses the same session as the lab. |
| `content/` and `scenarios/` | Original playable definitions versus deliberately small cases with expected outcomes. All rules content uses the [effects system](0002-content-effects.md). Keep stable identifiers independent of display names, list order and asset filenames. `scenarios/rules/first-cities.json` is a frozen copy of the rules M1 was tested with: tune `content/rules.json`, not the copy. |

Start only the packages needed by the next task. Before a session exists the lab can call the simulation directly. Once sessions exist, neither frontend owns turn advancement. Never pass a whole hidden world to the rival and tell it which fields to ignore. Give it a restricted input type. Compute previews and explanations from the same rules as execution; distinguish public facts from private diagnostics.

## Replay is a debugging tool, not multiplayer infrastructure

- One owner mutates the world. Give the UI a view of the last committed state while a worker advances play. Serialize commands, not frames or pointer positions. No server, networking protocol, rollback netcode or online model in the game loop.
- Use integer quantities or specified fixed-point units for rules, stable tie breaks and explicit iteration order. Seed and version random streams by purpose. A changed animation or extra log call cannot consume game randomness. Put deterministic limits on candidate counts or expanded positions, never wall-time cutoffs that alter decisions.
- A save includes content identity, format and rules versions, seed and stream positions, active turn, pending commitments, observations, rival memory and stable entity IDs. Leave out caches. A replay includes its initial conditions and ordered inputs. Compare canonical outcomes at order and round boundaries; report the first differing actor, action and state field. Replaying recorded orders tests simulation; regenerating rival orders tests AI determinism separately.
- Track changes to links, control and rights. Reuse reachability and yields while inputs are unchanged. Keep a simple uncached oracle for small scenario comparisons if caching is introduced. Measure where time goes before adding parallel work; the [first measurement](../evidence/rp-016.md) names path searches. Independent campaigns can run separately without making one campaign concurrent.

## Native presentation

Use egui with eframe's **Glow** backend, an original cartographic theme and a custom, culled map layer. The [eframe 0.38.1 backend options](https://docs.rs/eframe/0.38.1/eframe/enum.Renderer.html) and [feature list](https://docs.rs/crate/eframe/0.38.1/features) distinguish Glow from the default wgpu setup and expose Wayland and X11 integration. Select the backend explicitly. [Painter](https://docs.rs/egui/latest/egui/struct.Painter.html) supports clipped shapes and text. [egui_kittest](https://docs.rs/egui_kittest/latest/egui_kittest/) can exercise named controls without manual clicks; a custom hex map still needs coordinate, keyboard and actual rendered-frame checks. These are research references, not version pins.

The [interface](../SPEC.md#interface) needs about fifteen data-heavy screens as well as the map, which suits an immediate-mode toolkit. Build shared pieces for ledgers, lists and tables first so that each screen is mostly data.

Draw only visible terrain, reuse stable terrain geometry and redraw on change. Keep interactive overlays separate from terrain. First prove readable labels and correct picking on the reference laptop. OpenGL support is required for play; the lab must work with neither a display nor a graphics driver.

## Trade-offs

[Godot's Compatibility renderer](https://docs.godotengine.org/en/4.7/about/system_requirements.html#exported-godot-project) is also viable on integrated graphics and offers a mature scene editor. An editor workflow and a second application lifecycle buy less here than they would for animated 3D scenes. A custom map in egui instead costs us more layout, map interaction and visual design work. Reconsider the presentation choice if the real map misses [the hardware gate](../SPEC.md#hardware-and-performance) after profiling. Do not rewrite the simulation to change the renderer.
