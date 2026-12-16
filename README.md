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

## Instagram import

dished fills its library from the cook's Instagram posts. It has no AI of its
own: dished imports the posts, Claude reads the captions over MCP and turns
them into recipe drafts, and a chef reviews them.

1. **Export from Instagram.** In the Instagram app: *Accounts Center → Your
   information and permissions → Download your information → Download or
   transfer information*, choose the account, *Some of your information →
   Posts* (add *Reels* if recipes are there too), *Download to device*,
   format **JSON** (not HTML), media quality *High*. Instagram e-mails a link
   to the ZIP file after a while.
2. **Import it** under *Import*: upload the ZIP (up to `DISHED_IMPORT_MAX_MB`),
   or put the ZIP – or the unpacked folder – into `/data/import` and press
   *Import* next to it. Every post is stored with its photos and thumbnails;
   videos are skipped. Instagram's broken encoding of umlauts and emojis is
   repaired. Posts imported before are recognised (by their time and media
   paths), so a newer export can simply be imported again.
3. **Let Claude read the posts** (see [Claude connection](#claude-connection-mcp)):
   ask e.g. *“Read the new Instagram posts in dished”*. Claude calls
   `get_import_instructions`, then `get_pending_posts` (a batch of posts; the
   same batch until it is submitted) and `submit_recipe_drafts` with one result
   per post. The submission is checked as a whole – units and categories from
   fixed lists, every post of the batch exactly once – and rejected with a
   list of all problems if anything is off. Repeating it is harmless.
4. **Review** under *Import → Review drafts*: approve a draft, edit it first,
   discard it, or merge it into a similar existing recipe (dished suggests
   recipes with similar titles; the draft's photos are added to it).

## Claude connection (MCP)

dished is an MCP server at `https://<DISHED_HOST>/mcp` (Streamable HTTP). In
claude.ai: *Settings → Connectors → Add custom connector*, enter that URL.
Claude registers itself (OAuth 2.1 with PKCE, as in oxwire), dished's consent
page opens, and a **chef** signs in and allows the access. The connection is
tied to that chef: it stops working when the user is deactivated or no longer
a chef. Chefs see and disconnect clients under *Settings*.

Other clients can use a static bearer token instead (`DISHED_MCP_TOKEN`).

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
Data (SQLite database, photos and the import folder `/data/import`) lives in
`/data`; back up that volume.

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
