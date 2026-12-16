-- Weekly dinner plan. "Last cooked" is derived from entries on past days.
CREATE TABLE plan_entries (
    id         INTEGER PRIMARY KEY,
    day        TEXT    NOT NULL,                  -- YYYY-MM-DD
    slot       TEXT    NOT NULL DEFAULT 'dinner' CHECK (slot IN ('dinner')),
    position   INTEGER NOT NULL DEFAULT 0,
    recipe_id  INTEGER NOT NULL REFERENCES recipes (id) ON DELETE CASCADE,
    servings   INTEGER,                           -- override; else household default
    note       TEXT    NOT NULL DEFAULT '',
    created_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_plan_entries_day ON plan_entries (day, slot, position);
CREATE INDEX idx_plan_entries_recipe ON plan_entries (recipe_id, day);

-- Wishes: someone would like to eat a recipe soon. They become 'planned'
-- when the recipe lands in the plan.
CREATE TABLE wishes (
    id         INTEGER PRIMARY KEY,
    recipe_id  INTEGER NOT NULL REFERENCES recipes (id) ON DELETE CASCADE,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    note       TEXT    NOT NULL DEFAULT '',
    status     TEXT    NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'planned')),
    plan_day   TEXT,
    created_at INTEGER NOT NULL,
    planned_at INTEGER
);
CREATE UNIQUE INDEX idx_wishes_open ON wishes (recipe_id, user_id) WHERE status = 'open';

-- A week plan proposed by the assistant; a chef accepts or rejects it.
CREATE TABLE plan_proposals (
    id         INTEGER PRIMARY KEY,
    week       TEXT    NOT NULL,                  -- Monday, YYYY-MM-DD
    status     TEXT    NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'accepted', 'rejected')),
    note       TEXT    NOT NULL DEFAULT '',
    entries    TEXT    NOT NULL,                  -- JSON [{day, recipe_id, servings, reason}]
    created_at INTEGER NOT NULL,
    decided_at INTEGER,
    decided_by INTEGER REFERENCES users (id) ON DELETE SET NULL
);
CREATE INDEX idx_plan_proposals_week ON plan_proposals (week, status);

-- The shopping list. Generated lines carry `gen_key` (name + unit family)
-- so a regeneration keeps their checked state; manual lines have none.
CREATE TABLE shopping_items (
    id         INTEGER PRIMARY KEY,
    gen_key    TEXT,
    name       TEXT    NOT NULL,
    quantity   REAL,
    unit       TEXT    NOT NULL DEFAULT 'none',
    category   TEXT    NOT NULL DEFAULT 'other',
    is_staple  INTEGER NOT NULL DEFAULT 0,
    sources    TEXT    NOT NULL DEFAULT '',       -- recipe titles, " · "-separated
    note       TEXT    NOT NULL DEFAULT '',
    checked    INTEGER NOT NULL DEFAULT 0,
    created_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX idx_shopping_gen ON shopping_items (gen_key) WHERE gen_key IS NOT NULL;
