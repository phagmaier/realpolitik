# Realpolitik

Original offline historical strategy game for Linux. One person plays against local computer rivals. The central decision is whether to depend on a shared route or invest in independence.

## Picking up work

- For implementation read [Pickup](docs/TASKS.md#pickup) first. Take the next unblocked outcome and read its linked rules, not the whole backlog. [Campaign contract](docs/SPEC.md#campaign-contract) separates owner decisions from delegated design. Only changes to the owner contract need design approval.
- Use the [glossary](docs/GLOSSARY.md) for terms and [architecture record](docs/adr/0001-headless-rust.md) for boundaries. [Reference research](docs/research/strategy-games.md) is background, not a feature checklist or source of assets, data, text or code.
- Keep rule changes, observable examples and affected tasks together. Record why a delegated rule changed and what evidence supports it. Use the task ID in the implementation commit and update Pickup in that commit. Do not create scaffolding for later tasks.

## Protect the campaign

- Put legality and outcomes in the simulation. The desktop and lab drive the same session. Rival code receives only its own observation and memory. Do not leak hidden facts via previews, refusals, path costs or timing-dependent decisions.
- Preserve a minimal failing seed, rules identity and order sequence for simulation defects. Compare the first divergent decision, not just the final score. A player-visible failure needs a player-visible check.
- Run the narrowest relevant package or scenario check. For presentation, also exercise a real Linux window and measure the capture. Separate small regression cases from hardware sign-off. The [pass fixture](docs/rules/passage.md) is not a playable release.
- Use the workspace manifests as the authority for tools. Add verified launch and check commands here as their targets land; planned commands in the queue are not evidence of a working build.
