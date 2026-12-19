-- Deleted recipes go to the trash first: hidden everywhere, removed for good
-- after the household's trash period.
ALTER TABLE recipes ADD COLUMN deleted_at INTEGER;
CREATE INDEX idx_recipes_deleted ON recipes (deleted_at) WHERE deleted_at IS NOT NULL;
