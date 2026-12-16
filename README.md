# dished

Self-hosted meal planner for a household: a recipe library (seeded from an
Instagram export, with photos), a weekly dinner plan, wishes and a shopping
list generated from the plan.

A small Rust web app (axum, askama, htmx, SQLite) in one static binary and a
`FROM scratch` image, built like its siblings
[oxwire](https://github.com/phischmi/oxwire),
[easy-rustic](https://github.com/phischmi/easy-rustic) and
[dial-in](https://github.com/phischmi/dial-in). It runs well on a NAS and
installs on the phone as a web app. The UI speaks English and German.

## Users and roles

- **Chef** – does everything: recipes, plan, shopping list, users, settings.
- **Guest** – browses recipes, sees the plan, adds and withdraws their own
  wishes, uses the shopping list.

The first start creates the first chef (with a setup code from the log).
Chefs add further users under *Users*, reset their passwords, change their
role or deactivate them. The last active chef cannot be demoted or
deactivated.

## Recipes

A recipe has a title, servings, tags, a description, photos (the first is the
cover), ingredients and steps. Ingredients have a quantity, a unit, a name, a
note and a shopping category; *pantry* ingredients (salt, oil …, configurable
under *Settings*) stay off the shopping list. Pasting lines such as
`200 g Mehl, gesiebt` or `2 EL Olivenöl` into *Add ingredients as text* fills
in quantity, unit and name. On the recipe page, the servings scaler rescales
all quantities.

New recipes can be saved as *draft*; drafts are visible to chefs only.

## Run it

```bash
cp .env.example .env   # set DISHED_HOST
docker compose up -d
docker compose logs dished | grep -i setup
```

Open `https://<DISHED_HOST>/setup`, enter the setup code from the log and
create the first chef account.

On the phone, open the page and choose *Add to Home Screen* (iOS) or
*Install app* (Android).

All settings are environment variables, see [`.env.example`](.env.example).
Data (SQLite database and photos) lives in `/data`; back up that volume.

Forgot a password (prints a new random one):

```bash
docker compose exec dished /dished reset-password <username>
```

## Development

```bash
DISHED_DATA_DIR=./data DISHED_LOG_FORMAT=pretty cargo run
```

Before every push: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
`cargo test`. See [CLAUDE.md](CLAUDE.md) for the conventions shared with the
sibling projects.

## License

AGPL-3.0-or-later.
