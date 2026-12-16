-- OAuth 2.1 for the MCP endpoint (as in oxwire). Codes and tokens remember
-- the chef who granted access: they stop working when that user is
-- deactivated or no longer a chef.

CREATE TABLE oauth_clients (
    client_id          TEXT    PRIMARY KEY,
    client_name        TEXT,
    redirect_uris      TEXT    NOT NULL,          -- JSON array
    kind               TEXT    NOT NULL,          -- 'dcr' | 'cimd'
    client_secret_hash TEXT,
    created_at         INTEGER NOT NULL
);

CREATE TABLE oauth_codes (
    code_hash      TEXT    PRIMARY KEY,
    client_id      TEXT    NOT NULL,
    user_id        INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    redirect_uri   TEXT    NOT NULL,
    code_challenge TEXT    NOT NULL,
    scope          TEXT,
    expires_at     INTEGER NOT NULL
);

CREATE TABLE oauth_tokens (
    token_hash   TEXT    PRIMARY KEY,
    kind         TEXT    NOT NULL CHECK (kind IN ('access', 'refresh')),
    client_id    TEXT    NOT NULL,
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    scope        TEXT,
    created_at   INTEGER NOT NULL,
    expires_at   INTEGER NOT NULL,
    last_used_at INTEGER,
    rotated_at   INTEGER,
    revoked_at   INTEGER
);
CREATE INDEX idx_oauth_tokens_client ON oauth_tokens (client_id);

-- Posts from an Instagram export. `source_key` identifies a post across
-- repeated imports (hash of its timestamp and media paths).
CREATE TABLE import_posts (
    id          INTEGER PRIMARY KEY,
    source_key  TEXT    NOT NULL UNIQUE,
    caption     TEXT    NOT NULL DEFAULT '',
    posted_at   INTEGER,
    videos      INTEGER NOT NULL DEFAULT 0,
    status      TEXT    NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'drafted', 'not_recipe', 'approved', 'skipped', 'merged')),
    recipe_id   INTEGER REFERENCES recipes (id) ON DELETE SET NULL,
    note        TEXT    NOT NULL DEFAULT '',
    imported_at INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX idx_import_posts_status ON import_posts (status, posted_at, id);

-- Photos of a post until it becomes a recipe (then they move to recipe_images).
CREATE TABLE import_post_images (
    id       INTEGER PRIMARY KEY,
    post_id  INTEGER NOT NULL REFERENCES import_posts (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    file     TEXT    NOT NULL,
    thumb    TEXT    NOT NULL
);
CREATE INDEX idx_import_post_images_post ON import_post_images (post_id, position);

-- A batch of pending posts handed to the assistant. While it is open, every
-- get_pending_posts returns the same batch; submitting closes it and stores
-- the outcome, so a repeated submit returns the same answer.
CREATE TABLE import_batches (
    id           TEXT    PRIMARY KEY,
    created_at   INTEGER NOT NULL,
    submitted_at INTEGER,
    outcome      TEXT
);

CREATE TABLE import_batch_posts (
    batch_id TEXT    NOT NULL REFERENCES import_batches (id) ON DELETE CASCADE,
    post_id  INTEGER NOT NULL REFERENCES import_posts (id) ON DELETE CASCADE,
    PRIMARY KEY (batch_id, post_id)
) WITHOUT ROWID;
