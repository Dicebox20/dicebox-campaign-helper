# Existing module features in Regionwright

Observed on 2026-10-23, Foundry 14.367 / dnd5e 5.3.3 / module 0.1.15.
This is an inventory of existing implementations, not the full planned product.

| Feature | Current availability |
| --- | --- |
| Scene/map setup | Installed and verified. Token Controls → DiceBox: Set up a scene or map. |
| Runtime profile, module diagnostics, readiness reports | Available through the existing DiceBox diagnostic controls. |
| Tram Rush Hour | Local six-piece puzzle dialog works without world document creation. API: `game.diceboxTramRushHour.open()`. Not connected to player Regions or persistent campaign state. |
| Ascendancy installer | Runtime preflight passes, but installs specific campaign content; it is not a generic feature installer. Not applied. |
| Signal/Rune partial-install preview | Available read-only, but requires the named campaign scenes, which are absent. |
| Signal/Rune furnishing preview | Requires `dbx-test-world` and specific campaign scenes. No apply operation exists. |
| Tram calibration | Hard-coded to `dbx-test-world`; blocked in Regionwright. |
| Tram routing rehearsal | Fixed package targets `dbx-test-world`; blocked in Regionwright. |
| Tram access fixture | Status API is present; campaign/Region-dependent, not a general setup feature. |
| Program Scene vertical slice and inverse/update drills | Hard-coded to `dbx-test-world`; development fixture, blocked in Regionwright. |
| Local/remote bridge connectors | Optional transports. Not required for independent Foundry use; enabling them alone does not add authoring features. |
| Generic journals, actors/items, arbitrary puzzles or automatic walls | Not implemented as standalone module setup workflows. |

The current fixed MCP tools are read-only. Existing local utility-harness scripting
works; the cached Codex MCP process may still report `TARGET_NOT_CONFIGURED`.

Adapting fixture tools for Regionwright is implementation work, rather than
configuration of an already-supported generic feature. Existing fixture world
guards have not been removed and campaign content has not been installed.

Evidence: `outputs/existing-module-features-20261023.json`.
