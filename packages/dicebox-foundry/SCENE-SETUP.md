# Scene and map setup inside Foundry

In **Regionwright Puzzle Test** at `http://127.0.0.1:30000`, log in as
**Gamemaster** with a blank password. The module works without the companion
desktop application, Dicebox Bridge, or Desktop Commander.

1. In Token Controls, click **DiceBox: Set up a scene or map** (map icon).
2. Enter a new scene name, dimensions and grid settings.
3. Optionally choose a PNG, JPEG, WebP or AVIF image already uploaded to Foundry
   using **Browse maps**, or paste its relative path. Leave it blank for a blank scene.
4. Click **Preview scene**, review the dimensions and image details, then
   **Create scene**.
5. Open the new scene from the Scenes sidebar. Creation does not activate it
   for players or change an existing scene.

The initial implementation supports gridless and square grids, explicit sizes,
and a map on Foundry 14's initial Level. It does not infer walls, doors, regions,
or map geometry. Different image and scene dimensions produce a stretch warning.

Current supported stack: Foundry **14.367**, dnd5e **5.3.3**, module **0.1.15**,
scene setup component **1.0.0**, Regionwright world only, current active GM.
These restrictions do not repurpose the older campaign fixture installers.

The optional installed Chrome for Testing Dev Utility Harness can automate this
same module workflow and read `game.diceboxSceneSetup` previews and receipts.
Its fixed eight-command MCP interface remains read-only. A Codex MCP process
started before the browser may retain `TARGET_NOT_CONFIGURED`; the working
local harness script connection does not require that process to reconnect.

If creation reports an unknown outcome, inspect the operation receipt and
`game.diceboxSceneSetup.reread(operationId)` before doing anything else. Do not
retry an old preview. Existing scenes are never overwritten or removed.
