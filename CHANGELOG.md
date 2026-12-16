# Changelog

## 0.1.0

First version.

- Users with the roles chef and guest. The first start creates the first chef with a setup code from the log; chefs create users, reset passwords, change roles and deactivate users. `dished reset-password <user>` on the command line.
- Recipe library: title, servings, tags, description, photos with thumbnails (the first is the cover), ingredients with quantity, unit, shopping category and pantry flag, and steps. Drafts are visible to chefs only.
- Ingredients can be pasted as text ("200 g Mehl, gesiebt", "2 EL Olivenöl", "½ Bund Petersilie"); quantity, unit, name and note are recognised and the category is guessed.
- Servings scaler on the recipe page; search by title or tag, tag filter.
- Household settings: default servings and the pantry list.
- Installable web app (PWA), light/dark mode, English and German.
