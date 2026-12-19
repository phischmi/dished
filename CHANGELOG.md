# Changelog

## 0.6.0

- *Trash*: deleted recipes (single, selected, or from the queue of forms) go to the trash first, hidden everywhere else. From there they can be restored – with their photos, plan days and Instagram post – or deleted for good, one by one or all at once. After the trash period they are deleted for good automatically. The trash period is set in days under *Settings* and defaults to 30. Deleting no longer asks for confirmation, because it can be undone.
- Select mode: the actions sit in a panel at the bottom with more room. On a phone, *Edit one by one* has its own row, and the actions are greyed out until a recipe is ticked.
- Photos on the recipe cards and on the recipe page grow slightly under the mouse (not with "reduce motion"). Card titles are no longer underlined on hover.

## 0.5.0

- Drafts are quicker to work through: a chef opens a draft straight in the form, and *Publish* saves and publishes it in one tap (the status drop-down is gone; *Save as draft* keeps it a draft).
- *Work through drafts (N)* on the recipe list, and *Edit one by one* on the review page, open all drafts one after another: saving, publishing or deleting jumps to the next one, with *Skip* and *Stop* and a progress bar.
- *Select* on the recipe list: tick several recipes (or *Select all*) and edit them one by one, publish them or delete them together.
- Deleting an imported recipe takes its Instagram post out of the import counts.
- iOS: the home screen icon is served at the root URLs iOS also asks for (`/apple-touch-icon.png`), and the installed app is named "dished". Remove the app from the home screen and add it again to get the icon.
- Android: the plate fills more of the app icon; the iOS icon too.

## 0.4.1

- Recipes and posts without a photo show the current app icon as placeholder; browsers kept showing the old one from their cache. The placeholder now follows the app's theme like the logo in the top bar.
- The icons of the installed app update with a new version (the manifest names them with the version, so no stale cached icons).

## 0.4.0

- *Skipped posts* (under *Import*): posts the assistant did not take for a recipe and discarded drafts can be turned into a draft afterwards – title from the caption, caption as description, the post's photos – or deleted for good, so a later import of the same export does not bring them back.
- Skipped posts keep their photos now (before, they were removed). Importing the same export again restores the photos of posts skipped by earlier versions.

## 0.3.6

- App icon: the plate gets a celadon glaze (soft grey-green) instead of cream porcelain, a quiet link to the app's green.

## 0.3.5

- New app icon: a cream porcelain plate with a spaghetti nest, tomato sauce and basil, instead of the green plate with leaf and tomato. Same fine style and shadow as the sibling apps, light and dark.

## 0.3.4

- Login page: the app name sits next to the logo, in the font of the top bar name, as in easy-rustic.
- README shows the app logo at the top.

## 0.3.3

- The login page looks like easy-rustic's: no top bar, the card centred on the page with the app logo above the title.

## 0.3.2

- Finer app icon: soft light-to-shade gradients on every surface and fading highlights, same shapes, colours and shadow. Light and dark themes as before.

## 0.3.1

- New app icon in the style of easy-rustic: the plate with leaf and tomato, redrawn with highlight, shadow and light and dark versions.
- The logo in the top bar follows the app's theme switch, not only the system theme.

## 0.3.0

Week plan, wishes and the shopping list.

- *Plan*: the week Monday to Sunday is the new start page. Chefs add meals per day with servings, from rule-based suggestions (wishes, days since last cooked, variety, each with its reason), a search or the recipe page, and remove them.
- *Wishes*: everyone can wish a recipe and withdraw their wish; wishes show on the plan and the recipe page and count as fulfilled once the recipe is planned.
- The recipe page shows when it was last cooked and when it is planned next.
- *Shopping list* made from a week of the plan: amounts add up (g/kg, ml/l), units that do not convert stay separate, grouped by shop section with the recipes that need them, pantry items in a folded *Check your pantry* section. Items added by hand and ticks survive making the list again. Big tap targets, live updates for everyone (server-sent events).
- MCP tools `get_planning_context` and `propose_week_plan`. A proposal is stored and changes nothing until a chef accepts it under *Plan*.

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
