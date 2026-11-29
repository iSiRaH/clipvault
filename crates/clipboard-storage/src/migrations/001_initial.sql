-- Initial SQLite schema for ClipVault clipboard history storage.

CREATE TABLE IF NOT EXISTS clipboard_items (
    id              TEXT PRIMARY KEY,
    content_type    TEXT NOT NULL CHECK (content_type IN ('text', 'html', 'image', 'files')),
    content_hash    TEXT NOT NULL,
    preview         TEXT NOT NULL,
    text_content    TEXT,
    image_mime_type TEXT,
    image_data      BLOB,
    image_width     INTEGER,
    image_height    INTEGER,
    files_json      TEXT,
    file_count      INTEGER,
    byte_size       INTEGER NOT NULL DEFAULT 0,
    char_count      INTEGER,
    title           TEXT,
    source_app      TEXT,
    is_pinned       INTEGER NOT NULL DEFAULT 0 CHECK (is_pinned IN (0, 1)),
    copy_count      INTEGER NOT NULL DEFAULT 1,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_clipboard_items_pinned_updated
    ON clipboard_items (is_pinned DESC, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_clipboard_items_updated_at
    ON clipboard_items (updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_clipboard_items_content_hash
    ON clipboard_items (content_hash);

CREATE INDEX IF NOT EXISTS idx_clipboard_items_type_updated
    ON clipboard_items (content_type, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_clipboard_items_created_at
    ON clipboard_items (created_at);

CREATE TABLE IF NOT EXISTS tags (
    id   INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE IF NOT EXISTS clipboard_item_tags (
    item_id TEXT NOT NULL REFERENCES clipboard_items(id) ON DELETE CASCADE,
    tag_id  INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (item_id, tag_id)
);

CREATE INDEX IF NOT EXISTS idx_clipboard_item_tags_tag_id
    ON clipboard_item_tags (tag_id);

-- Full-text search index over textual fields.
CREATE VIRTUAL TABLE IF NOT EXISTS clipboard_items_fts USING fts5(
    preview,
    text_content,
    title,
    source_app,
    content='clipboard_items',
    content_rowid='rowid'
);

CREATE TRIGGER IF NOT EXISTS clipboard_items_ai
AFTER INSERT ON clipboard_items BEGIN
    INSERT INTO clipboard_items_fts (rowid, preview, text_content, title, source_app)
    VALUES (new.rowid, new.preview, new.text_content, new.title, new.source_app);
END;

CREATE TRIGGER IF NOT EXISTS clipboard_items_ad
AFTER DELETE ON clipboard_items BEGIN
    INSERT INTO clipboard_items_fts (clipboard_items_fts, rowid, preview, text_content, title, source_app)
    VALUES ('delete', old.rowid, old.preview, old.text_content, old.title, old.source_app);
END;

CREATE TRIGGER IF NOT EXISTS clipboard_items_au
AFTER UPDATE ON clipboard_items BEGIN
    INSERT INTO clipboard_items_fts (clipboard_items_fts, rowid, preview, text_content, title, source_app)
    VALUES ('delete', old.rowid, old.preview, old.text_content, old.title, old.source_app);
    INSERT INTO clipboard_items_fts (rowid, preview, text_content, title, source_app)
    VALUES (new.rowid, new.preview, new.text_content, new.title, new.source_app);
END;

