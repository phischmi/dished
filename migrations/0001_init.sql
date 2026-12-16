-- Key/value store: household settings and internal values (meta:*).
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- People who sign in. role 'chef' may do everything, 'guest' browses,
-- wishes and shops. Deactivated users cannot sign in.
CREATE TABLE users (
    id            INTEGER PRIMARY KEY,
    username      TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    display_name  TEXT    NOT NULL,
    password_hash TEXT    NOT NULL,
    role          TEXT    NOT NULL CHECK (role IN ('chef', 'guest')),
    active        INTEGER NOT NULL DEFAULT 1,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);

-- Browser sessions of the web UI (only SHA-256 hashes of the cookies).
CREATE TABLE ui_sessions (
    token_hash   TEXT    PRIMARY KEY,
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at   INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    user_agent   TEXT
);
CREATE INDEX idx_ui_sessions_user ON ui_sessions (user_id);

CREATE TABLE recipes (
    id             INTEGER PRIMARY KEY,
    title          TEXT    NOT NULL,
    description    TEXT    NOT NULL DEFAULT '',
    servings       INTEGER NOT NULL DEFAULT 2,
    status         TEXT    NOT NULL DEFAULT 'published' CHECK (status IN ('draft', 'published')),
    source         TEXT    NOT NULL DEFAULT 'manual' CHECK (source IN ('instagram', 'manual')),
    source_post_id TEXT,
    source_url     TEXT,
    posted_at      INTEGER,
    -- Lower-cased title and tags for search (SQLite only folds ASCII).
    search         TEXT    NOT NULL DEFAULT '',
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL
);
CREATE INDEX idx_recipes_status ON recipes (status, title);
CREATE UNIQUE INDEX idx_recipes_post ON recipes (source_post_id) WHERE source_post_id IS NOT NULL;

-- Tags in lower case, e.g. 'pasta', 'vegetarisch'.
CREATE TABLE recipe_tags (
    recipe_id INTEGER NOT NULL REFERENCES recipes(id) ON DELETE CASCADE,
    tag       TEXT    NOT NULL,
    PRIMARY KEY (recipe_id, tag)
) WITHOUT ROWID;
CREATE INDEX idx_recipe_tags_tag ON recipe_tags (tag);

-- Photos in <data>/images, thumbnails in <data>/images/thumbs.
CREATE TABLE recipe_images (
    id        INTEGER PRIMARY KEY,
    recipe_id INTEGER NOT NULL REFERENCES recipes(id) ON DELETE CASCADE,
    position  INTEGER NOT NULL,
    file      TEXT    NOT NULL,
    thumb     TEXT    NOT NULL
);
CREATE INDEX idx_recipe_images_recipe ON recipe_images (recipe_id, position);

CREATE TABLE ingredients (
    id        INTEGER PRIMARY KEY,
    recipe_id INTEGER NOT NULL REFERENCES recipes(id) ON DELETE CASCADE,
    position  INTEGER NOT NULL,
    quantity  REAL,
    unit      TEXT    NOT NULL DEFAULT 'none',
    name      TEXT    NOT NULL,
    note      TEXT    NOT NULL DEFAULT '',
    category  TEXT    NOT NULL DEFAULT 'other',
    is_staple INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_ingredients_recipe ON ingredients (recipe_id, position);

CREATE TABLE steps (
    id        INTEGER PRIMARY KEY,
    recipe_id INTEGER NOT NULL REFERENCES recipes(id) ON DELETE CASCADE,
    position  INTEGER NOT NULL,
    text      TEXT    NOT NULL
);
CREATE INDEX idx_steps_recipe ON steps (recipe_id, position);
