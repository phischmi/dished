# Changelog

## 0.2.0

Instagram import with Claude.

- *Import*: upload an Instagram export (ZIP, streamed to disk, limit `DISHED_IMPORT_MAX_MB`) or import a ZIP or unpacked folder from `/data/import`. Posts and reels are found wherever the export keeps them; photos are stored with thumbnails, videos skipped, and Instagram's broken encoding of umlauts and emojis is repaired. Importing again adds only new posts.
- MCP server at `/mcp` with OAuth 2.1 (as in oxwire; only chefs can allow access, and the access ends with their chef role) and an optional static token (`DISHED_MCP_TOKEN`).
- MCP tools `get_import_instructions`, `get_pending_posts` (the same batch until it is submitted) and `submit_recipe_drafts` (validated as a whole, idempotent, returns counts and `remaining_after_batch`).
- *Review drafts*: approve, edit, discard, or merge a draft into a similar recipe; similar titles are suggested.
- *Settings* show the MCP address and the connected clients, which can be disconnected.

## 0.1.0

First version.

- Users with the roles chef and guest. The first start creates the first chef with a setup code from the log; chefs create users, reset passwords, change roles and deactivate users. `dished reset-password <user>` on the command line.
- Recipe library: title, servings, tags, description, photos with thumbnails (the first is the cover), ingredients with quantity, unit, shopping category and pantry flag, and steps. Drafts are visible to chefs only.
- Ingredients can be pasted as text ("200 g Mehl, gesiebt", "2 EL Olivenöl", "½ Bund Petersilie"); quantity, unit, name and note are recognised and the category is guessed.
- Servings scaler on the recipe page; search by title or tag, tag filter.
- Household settings: default servings and the pantry list.
- Installable web app (PWA), light/dark mode, English and German.
