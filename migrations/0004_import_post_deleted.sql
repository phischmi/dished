-- A post a chef deleted for good keeps its row (without caption and photos)
-- so that importing the same export again does not bring it back.
ALTER TABLE import_posts ADD COLUMN deleted_at INTEGER;
