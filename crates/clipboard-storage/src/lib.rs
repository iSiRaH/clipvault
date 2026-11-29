mod migrations;

use std::{
    path::Path,
    sync::Mutex,
};

use chrono::{DateTime, Duration, Utc};
use clipboard_core::{ClipboardContent, ClipboardItem};
use rusqlite::{Connection, OptionalExtension, Row, params, types::Value};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

const DEFAULT_PREVIEW_CHARS: usize = 240;

/// Aggregate statistics returned to the dashboard UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardStats {
    /// Total number of stored clipboard items (pinned + unpinned).
    pub total_count: usize,
    /// Number of pinned items.
    pub pinned_count: usize,
    /// Sum of `byte_size` across all stored items (raw payload bytes).
    pub total_bytes: u64,
    /// Per-day copy counts for the last 7 days, oldest first (index 0 = 6 days ago, index 6 = today).
    pub daily_counts: Vec<i64>,
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Invalid UUID in database: {0}")]
    InvalidUuid(#[from] uuid::Error),

    #[error("Invalid timestamp in database: {0}")]
    InvalidTimestamp(i64),

    #[error("Corrupt database record: {0}")]
    CorruptRecord(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Controls how duplicate clipboard items (matching `content_hash`) are handled on insert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DuplicatePolicy {
    /// Update `updated_at` and increment `copy_count` on the existing entry.
    #[default]
    Bump,
    /// Keep the existing entry untouched and skip inserting.
    Ignore,
    /// Insert a new entry even if an identical `content_hash` already exists.
    Allow,
}

/// Outcome of inserting a [`ClipboardItem`] into storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    Inserted(Uuid),
    Bumped(Uuid),
    Ignored(Uuid),
}

impl InsertOutcome {
    pub fn id(self) -> Uuid {
        match self {
            Self::Inserted(id) | Self::Bumped(id) | Self::Ignored(id) => id,
        }
    }
}

/// A persisted clipboard item with its database metadata and tags.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredItem {
    pub item: ClipboardItem,
    pub title: Option<String>,
    pub preview: String,
    pub byte_size: usize,
    pub char_count: Option<usize>,
    pub file_count: Option<usize>,
    pub copy_count: u64,
    pub tags: Vec<String>,
}

/// Query parameters for listing stored clipboard items.
#[derive(Debug, Clone)]
pub struct ItemFilter {
    pub content_type: Option<String>,
    pub pinned_only: bool,
    pub tag: Option<String>,
    pub limit: usize,
    pub offset: usize,
}

impl Default for ItemFilter {
    fn default() -> Self {
        Self {
            content_type: None,
            pinned_only: false,
            tag: None,
            limit: 100,
            offset: 0,
        }
    }
}

/// SQLite-backed storage engine for clipboard history.
pub struct ClipboardStorage {
    conn: Mutex<Connection>,
}

impl ClipboardStorage {
    /// Opens (or creates) a SQLite database at `path` and runs pending migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }

        let mut conn = Connection::open(path)?;
        configure_connection(&mut conn, true)?;
        migrations::run_migrations(&mut conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Opens an in-memory SQLite database and runs all migrations (useful for tests).
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let mut conn = Connection::open_in_memory()?;
        configure_connection(&mut conn, false)?;
        migrations::run_migrations(&mut conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Inserts a [`ClipboardItem`] according to the specified [`DuplicatePolicy`].
    pub fn insert_item(
        &self,
        item: &ClipboardItem,
        policy: DuplicatePolicy,
    ) -> Result<InsertOutcome, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");

        if policy != DuplicatePolicy::Allow {
            let existing_id: Option<String> = conn
                .query_row(
                    "SELECT id FROM clipboard_items WHERE content_hash = ?1 ORDER BY updated_at DESC LIMIT 1",
                    [&item.content_hash],
                    |row| row.get(0),
                )
                .optional()?;

            if let Some(id_str) = existing_id {
                let existing_uuid = Uuid::parse_str(&id_str)?;
                return match policy {
                    DuplicatePolicy::Bump => {
                        conn.execute(
                            "UPDATE clipboard_items
                             SET updated_at = ?1, copy_count = copy_count + 1
                             WHERE id = ?2",
                            params![item.updated_at.timestamp_millis(), id_str],
                        )?;
                        Ok(InsertOutcome::Bumped(existing_uuid))
                    }
                    DuplicatePolicy::Ignore => Ok(InsertOutcome::Ignored(existing_uuid)),
                    DuplicatePolicy::Allow => unreachable!(),
                };
            }
        }

        let decomposed = decompose_content(&item.content)?;
        conn.execute(
            "INSERT INTO clipboard_items (
                id, content_type, content_hash, preview,
                text_content, image_mime_type, image_data, image_width, image_height,
                files_json, file_count, byte_size, char_count,
                title, source_app, is_pinned, copy_count, created_at, updated_at
            ) VALUES (
                ?1, ?2, ?3, ?4,
                ?5, ?6, ?7, ?8, ?9,
                ?10, ?11, ?12, ?13,
                NULL, ?14, ?15, 1, ?16, ?17
            )",
            params![
                item.id.to_string(),
                item.content_type,
                item.content_hash,
                decomposed.preview,
                decomposed.text_content,
                decomposed.image_mime_type,
                decomposed.image_data,
                decomposed.image_width.map(i64::from),
                decomposed.image_height.map(i64::from),
                decomposed.files_json,
                decomposed.file_count.map(|n| n as i64),
                decomposed.byte_size as i64,
                decomposed.char_count.map(|n| n as i64),
                item.source_app,
                i64::from(item.is_pinned),
                item.created_at.timestamp_millis(),
                item.updated_at.timestamp_millis(),
            ],
        )?;

        Ok(InsertOutcome::Inserted(item.id))
    }

    /// Fetches a single item by its UUID, including its tags.
    pub fn get_item(&self, id: Uuid) -> Result<Option<StoredItem>, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");
        let id_str = id.to_string();

        let item = conn
            .query_row(
                "SELECT id, content_type, content_hash, preview,
                        text_content, image_mime_type, image_data, image_width, image_height,
                        files_json, file_count, byte_size, char_count,
                        title, source_app, is_pinned, copy_count, created_at, updated_at
                 FROM clipboard_items
                 WHERE id = ?1",
                [&id_str],
                row_to_stored_item,
            )
            .optional()?;

        match item {
            Some(mut stored) => {
                stored.tags = load_tags(&conn, &id_str)?;
                Ok(Some(stored))
            }
            None => Ok(None),
        }
    }

    /// Lists items matching `filter`, ordered with pinned items first, then most recently updated.
    pub fn list_items(&self, filter: &ItemFilter) -> Result<Vec<StoredItem>, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");

        let mut sql = String::from(
            "SELECT c.id, c.content_type, c.content_hash, c.preview,
                    c.text_content, c.image_mime_type, c.image_data, c.image_width, c.image_height,
                    c.files_json, c.file_count, c.byte_size, c.char_count,
                    c.title, c.source_app, c.is_pinned, c.copy_count, c.created_at, c.updated_at
             FROM clipboard_items c",
        );

        let mut conditions = Vec::new();
        let mut bind_values: Vec<Value> = Vec::new();

        if let Some(tag) = &filter.tag {
            sql.push_str(
                " INNER JOIN clipboard_item_tags cit ON cit.item_id = c.id
                  INNER JOIN tags t ON t.id = cit.tag_id",
            );
            conditions.push("t.name = ?".to_string());
            bind_values.push(Value::Text(tag.clone()));
        }

        if let Some(content_type) = &filter.content_type {
            conditions.push("c.content_type = ?".to_string());
            bind_values.push(Value::Text(content_type.clone()));
        }

        if filter.pinned_only {
            conditions.push("c.is_pinned = 1".to_string());
        }

        if !conditions.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conditions.join(" AND "));
        }

        sql.push_str(" ORDER BY c.is_pinned DESC, c.updated_at DESC LIMIT ? OFFSET ?");
        bind_values.push(Value::Integer(filter.limit as i64));
        bind_values.push(Value::Integer(filter.offset as i64));

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind_values), row_to_stored_item)?;
        collect_with_tags(&conn, rows)
    }

    /// Performs a full-text search across preview, text content, title, and source app.
    pub fn search_items(&self, query: &str, limit: usize) -> Result<Vec<StoredItem>, StorageError> {
        let Some(fts_query) = sanitize_fts_query(query) else {
            return Ok(Vec::new());
        };

        let conn = self.conn.lock().expect("storage mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT c.id, c.content_type, c.content_hash, c.preview,
                    c.text_content, c.image_mime_type, c.image_data, c.image_width, c.image_height,
                    c.files_json, c.file_count, c.byte_size, c.char_count,
                    c.title, c.source_app, c.is_pinned, c.copy_count, c.created_at, c.updated_at
             FROM clipboard_items_fts f
             INNER JOIN clipboard_items c ON c.rowid = f.rowid
             WHERE clipboard_items_fts MATCH ?1
             ORDER BY c.is_pinned DESC, bm25(clipboard_items_fts), c.updated_at DESC
             LIMIT ?2",
        )?;

        let rows = stmt.query_map(params![fts_query, limit as i64], row_to_stored_item)?;
        collect_with_tags(&conn, rows)
    }

    /// Updates the pinned state of an item. Returns `true` if the item existed.
    pub fn set_pinned(&self, id: Uuid, pinned: bool) -> Result<bool, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");
        let affected = conn.execute(
            "UPDATE clipboard_items SET is_pinned = ?1, updated_at = ?2 WHERE id = ?3",
            params![i64::from(pinned), Utc::now().timestamp_millis(), id.to_string()],
        )?;
        Ok(affected > 0)
    }

    /// Updates the optional user-facing title of an item. Returns `true` if the item existed.
    pub fn set_title(&self, id: Uuid, title: Option<&str>) -> Result<bool, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");
        let affected = conn.execute(
            "UPDATE clipboard_items SET title = ?1, updated_at = ?2 WHERE id = ?3",
            params![title, Utc::now().timestamp_millis(), id.to_string()],
        )?;
        Ok(affected > 0)
    }

    /// Deletes a single item by UUID. Returns `true` if the item existed.
    pub fn delete_item(&self, id: Uuid) -> Result<bool, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");
        let affected = conn.execute(
            "DELETE FROM clipboard_items WHERE id = ?1",
            [id.to_string()],
        )?;
        Ok(affected > 0)
    }

    /// Deletes all unpinned items from history, returning the number of removed items.
    pub fn clear_unpinned(&self) -> Result<usize, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");
        let affected = conn.execute("DELETE FROM clipboard_items WHERE is_pinned = 0", [])?;
        Ok(affected)
    }

    /// Keeps at most `max_items` unpinned entries, evicting the oldest ones first.
    /// Pinned items are never evicted.
    pub fn enforce_max_history(&self, max_items: usize) -> Result<usize, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");
        let affected = conn.execute(
            "DELETE FROM clipboard_items
             WHERE id IN (
                 SELECT id FROM clipboard_items
                 WHERE is_pinned = 0
                 ORDER BY updated_at DESC
                 LIMIT -1 OFFSET ?1
             )",
            [max_items as i64],
        )?;
        Ok(affected)
    }

    /// Deletes unpinned items created more than `max_age_days` days ago.
    pub fn prune_older_than(&self, max_age_days: u32) -> Result<usize, StorageError> {
        let cutoff = Utc::now() - Duration::days(i64::from(max_age_days));
        let conn = self.conn.lock().expect("storage mutex poisoned");
        let affected = conn.execute(
            "DELETE FROM clipboard_items WHERE is_pinned = 0 AND created_at < ?1",
            [cutoff.timestamp_millis()],
        )?;
        Ok(affected)
    }

    /// Attaches a tag to an existing clipboard item (creating the tag if needed).
    pub fn add_tag(&self, item_id: Uuid, tag: &str) -> Result<(), StorageError> {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return Ok(());
        }

        let mut conn = self.conn.lock().expect("storage mutex poisoned");
        let tx = conn.transaction()?;

        tx.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [trimmed])?;
        let tag_id: i64 = tx.query_row(
            "SELECT id FROM tags WHERE name = ?1",
            [trimmed],
            |row| row.get(0),
        )?;

        tx.execute(
            "INSERT OR IGNORE INTO clipboard_item_tags (item_id, tag_id) VALUES (?1, ?2)",
            params![item_id.to_string(), tag_id],
        )?;

        tx.commit()?;
        Ok(())
    }

    /// Removes a tag from a clipboard item. Returns `true` if the association existed.
    pub fn remove_tag(&self, item_id: Uuid, tag: &str) -> Result<bool, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");
        let affected = conn.execute(
            "DELETE FROM clipboard_item_tags
             WHERE item_id = ?1
               AND tag_id = (SELECT id FROM tags WHERE name = ?2)",
            params![item_id.to_string(), tag.trim()],
        )?;
        Ok(affected > 0)
    }

    /// Returns the total number of stored clipboard items.
    pub fn count_items(&self) -> Result<usize, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM clipboard_items", [], |row| row.get(0))?;
        Ok(count as usize)
    }

    /// Returns aggregate dashboard statistics.
    pub fn get_dashboard_stats(&self) -> Result<DashboardStats, StorageError> {
        let conn = self.conn.lock().expect("storage mutex poisoned");

        let total_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM clipboard_items", [], |row| row.get(0))?;

        let pinned_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM clipboard_items WHERE is_pinned = 1",
            [],
            |row| row.get(0),
        )?;

        let total_bytes: i64 = conn.query_row(
            "SELECT COALESCE(SUM(byte_size), 0) FROM clipboard_items",
            [],
            |row| row.get(0),
        )?;

        // Per-day counts for the last 7 calendar days (UTC).
        // Returns rows of (day_offset INTEGER, count INTEGER) where 0 = today,
        // 1 = yesterday, ... 6 = 6 days ago.
        let now_ms = Utc::now().timestamp_millis();
        let ms_per_day: i64 = 86_400_000;
        // Align to start-of-today UTC
        let start_of_today_ms = now_ms - (now_ms % ms_per_day);
        let cutoff_ms = start_of_today_ms - 6 * ms_per_day;

        let mut stmt = conn.prepare(
            "SELECT ((?1 - updated_at) / ?2) AS day_offset, COUNT(*) AS cnt
             FROM clipboard_items
             WHERE updated_at >= ?3
             GROUP BY day_offset
             ORDER BY day_offset ASC",
        )?;
        let rows = stmt.query_map(
            params![start_of_today_ms, ms_per_day, cutoff_ms],
            |row| {
                let offset: i64 = row.get(0)?;
                let count: i64 = row.get(1)?;
                Ok((offset, count))
            },
        )?;

        let mut daily_counts: Vec<i64> = vec![0i64; 7];
        for row in rows {
            let (offset, count) = row?;
            if offset >= 0 && offset < 7 {
                daily_counts[offset as usize] = count;
            }
        }
        // Reverse so index 0 = oldest day, index 6 = today
        daily_counts.reverse();

        Ok(DashboardStats {
            total_count: total_count as usize,
            pinned_count: pinned_count as usize,
            total_bytes: total_bytes as u64,
            daily_counts,
        })
    }
}

struct DecomposedContent {
    preview: String,
    text_content: Option<String>,
    image_mime_type: Option<String>,
    image_data: Option<Vec<u8>>,
    image_width: Option<u32>,
    image_height: Option<u32>,
    files_json: Option<String>,
    file_count: Option<usize>,
    byte_size: usize,
    char_count: Option<usize>,
}

fn configure_connection(conn: &mut Connection, enable_wal: bool) -> Result<(), StorageError> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
    if enable_wal {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
    }
    Ok(())
}

fn decompose_content(content: &ClipboardContent) -> Result<DecomposedContent, StorageError> {
    let preview = truncate_preview(&content.preview(), DEFAULT_PREVIEW_CHARS);

    match content {
        ClipboardContent::Text(text) | ClipboardContent::Html(text) => Ok(DecomposedContent {
            preview,
            text_content: Some(text.clone()),
            image_mime_type: None,
            image_data: None,
            image_width: None,
            image_height: None,
            files_json: None,
            file_count: None,
            byte_size: text.len(),
            char_count: Some(text.chars().count()),
        }),
        ClipboardContent::Image {
            mime_type,
            data,
            width,
            height,
        } => Ok(DecomposedContent {
            preview,
            text_content: None,
            image_mime_type: Some(mime_type.clone()),
            image_data: Some(data.clone()),
            image_width: *width,
            image_height: *height,
            files_json: None,
            file_count: None,
            byte_size: data.len(),
            char_count: None,
        }),
        ClipboardContent::Files(paths) => {
            let files_json = serde_json::to_string(paths)?;
            let byte_size = paths.iter().map(String::len).sum();
            Ok(DecomposedContent {
                preview,
                text_content: None,
                image_mime_type: None,
                image_data: None,
                image_width: None,
                image_height: None,
                files_json: Some(files_json),
                file_count: Some(paths.len()),
                byte_size,
                char_count: None,
            })
        }
    }
}

fn truncate_preview(input: &str, max_chars: usize) -> String {
    let mut chars = input.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

fn row_to_stored_item(row: &Row<'_>) -> rusqlite::Result<StoredItem> {
    let id_str: String = row.get(0)?;
    let content_type: String = row.get(1)?;
    let content_hash: String = row.get(2)?;
    let preview: String = row.get(3)?;
    let text_content: Option<String> = row.get(4)?;
    let image_mime_type: Option<String> = row.get(5)?;
    let image_data: Option<Vec<u8>> = row.get(6)?;
    let image_width: Option<i64> = row.get(7)?;
    let image_height: Option<i64> = row.get(8)?;
    let files_json: Option<String> = row.get(9)?;
    let file_count: Option<i64> = row.get(10)?;
    let byte_size: i64 = row.get(11)?;
    let char_count: Option<i64> = row.get(12)?;
    let title: Option<String> = row.get(13)?;
    let source_app: Option<String> = row.get(14)?;
    let is_pinned: i64 = row.get(15)?;
    let copy_count: i64 = row.get(16)?;
    let created_at_ms: i64 = row.get(17)?;
    let updated_at_ms: i64 = row.get(18)?;

    let id = Uuid::parse_str(&id_str)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))?;

    let created_at = DateTime::from_timestamp_millis(created_at_ms).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            17,
            rusqlite::types::Type::Integer,
            Box::new(StorageError::InvalidTimestamp(created_at_ms)),
        )
    })?;
    let updated_at = DateTime::from_timestamp_millis(updated_at_ms).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            18,
            rusqlite::types::Type::Integer,
            Box::new(StorageError::InvalidTimestamp(updated_at_ms)),
        )
    })?;

    let content = match content_type.as_str() {
        "text" => ClipboardContent::Text(text_content.ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                4,
                rusqlite::types::Type::Null,
                Box::new(StorageError::CorruptRecord("missing text_content".into())),
            )
        })?),
        "html" => ClipboardContent::Html(text_content.ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                4,
                rusqlite::types::Type::Null,
                Box::new(StorageError::CorruptRecord("missing html text_content".into())),
            )
        })?),
        "image" => ClipboardContent::Image {
            mime_type: image_mime_type.ok_or_else(|| {
                rusqlite::Error::FromSqlConversionFailure(
                    5,
                    rusqlite::types::Type::Null,
                    Box::new(StorageError::CorruptRecord("missing image_mime_type".into())),
                )
            })?,
            data: image_data.ok_or_else(|| {
                rusqlite::Error::FromSqlConversionFailure(
                    6,
                    rusqlite::types::Type::Null,
                    Box::new(StorageError::CorruptRecord("missing image_data".into())),
                )
            })?,
            width: image_width.map(|w| w as u32),
            height: image_height.map(|h| h as u32),
        },
        "files" => {
            let json = files_json.ok_or_else(|| {
                rusqlite::Error::FromSqlConversionFailure(
                    9,
                    rusqlite::types::Type::Null,
                    Box::new(StorageError::CorruptRecord("missing files_json".into())),
                )
            })?;
            let paths: Vec<String> = serde_json::from_str(&json).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(9, rusqlite::types::Type::Text, Box::new(e))
            })?;
            ClipboardContent::Files(paths)
        }
        other => {
            return Err(rusqlite::Error::FromSqlConversionFailure(
                1,
                rusqlite::types::Type::Text,
                Box::new(StorageError::CorruptRecord(format!(
                    "unknown content_type: {other}"
                ))),
            ));
        }
    };

    Ok(StoredItem {
        item: ClipboardItem {
            id,
            content,
            content_hash,
            content_type,
            created_at,
            updated_at,
            is_pinned: is_pinned != 0,
            source_app,
        },
        title,
        preview,
        byte_size: byte_size.max(0) as usize,
        char_count: char_count.map(|c| c.max(0) as usize),
        file_count: file_count.map(|c| c.max(0) as usize),
        copy_count: copy_count.max(1) as u64,
        tags: Vec::new(),
    })
}

fn load_tags(conn: &Connection, item_id: &str) -> Result<Vec<String>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT t.name
         FROM tags t
         INNER JOIN clipboard_item_tags cit ON cit.tag_id = t.id
         WHERE cit.item_id = ?1
         ORDER BY t.name ASC",
    )?;
    let rows = stmt.query_map([item_id], |row| row.get(0))?;
    Ok(rows.collect::<Result<Vec<String>, _>>()?)
}

fn collect_with_tags<F>(
    conn: &Connection,
    rows: rusqlite::MappedRows<'_, F>,
) -> Result<Vec<StoredItem>, StorageError>
where
    F: FnMut(&Row<'_>) -> rusqlite::Result<StoredItem>,
{
    let mut items = Vec::new();
    for row in rows {
        let mut stored = row?;
        stored.tags = load_tags(conn, &stored.item.id.to_string())?;
        items.push(stored);
    }
    Ok(items)
}

/// Converts arbitrary user input into a safe FTS5 prefix query.
fn sanitize_fts_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .filter(|t| !t.is_empty())
        .map(|token| {
            let escaped = token.replace('"', "\"\"");
            format!("\"{escaped}\"*")
        })
        .collect();

    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_all_content_variants() {
        let storage = ClipboardStorage::open_in_memory().unwrap();

        let text = ClipboardItem::new(ClipboardContent::Text("Hello SQLite".into()))
            .with_source_app("Alacritty");
        let html = ClipboardItem::new(ClipboardContent::Html("<b>Bold</b>".into()));
        let image = ClipboardItem::new(ClipboardContent::Image {
            mime_type: "image/png".into(),
            data: vec![137, 80, 78, 71],
            width: Some(640),
            height: Some(480),
        });
        let files = ClipboardItem::new(ClipboardContent::Files(vec![
            "/tmp/a.txt".into(),
            "/tmp/b.png".into(),
        ]));

        for item in [&text, &html, &image, &files] {
            assert_eq!(
                storage.insert_item(item, DuplicatePolicy::Bump).unwrap(),
                InsertOutcome::Inserted(item.id)
            );
        }

        assert_eq!(storage.count_items().unwrap(), 4);

        let fetched_text = storage.get_item(text.id).unwrap().unwrap();
        assert_eq!(fetched_text.item.content, text.content);
        assert_eq!(fetched_text.item.source_app.as_deref(), Some("Alacritty"));
        assert_eq!(fetched_text.char_count, Some(12));

        let fetched_img = storage.get_item(image.id).unwrap().unwrap();
        assert_eq!(fetched_img.item.content, image.content);
        assert_eq!(fetched_img.byte_size, 4);

        let fetched_files = storage.get_item(files.id).unwrap().unwrap();
        assert_eq!(fetched_files.item.content, files.content);
        assert_eq!(fetched_files.file_count, Some(2));
    }

    #[test]
    fn handles_duplicate_policies() {
        let storage = ClipboardStorage::open_in_memory().unwrap();

        let first = ClipboardItem::new(ClipboardContent::Text("same".into()));
        let second = ClipboardItem::new(ClipboardContent::Text("same".into()));
        let third = ClipboardItem::new(ClipboardContent::Text("same".into()));

        assert_eq!(
            storage.insert_item(&first, DuplicatePolicy::Bump).unwrap(),
            InsertOutcome::Inserted(first.id)
        );
        assert_eq!(
            storage.insert_item(&second, DuplicatePolicy::Bump).unwrap(),
            InsertOutcome::Bumped(first.id)
        );
        assert_eq!(
            storage.insert_item(&second, DuplicatePolicy::Ignore).unwrap(),
            InsertOutcome::Ignored(first.id)
        );
        assert_eq!(storage.get_item(first.id).unwrap().unwrap().copy_count, 2);

        assert_eq!(
            storage.insert_item(&third, DuplicatePolicy::Allow).unwrap(),
            InsertOutcome::Inserted(third.id)
        );
        assert_eq!(storage.count_items().unwrap(), 2);
    }

    #[test]
    fn pins_and_enforces_history_limit() {
        let storage = ClipboardStorage::open_in_memory().unwrap();

        let mut pinned = ClipboardItem::new(ClipboardContent::Text("keep me".into()));
        pinned.created_at = Utc::now() - Duration::hours(5);
        pinned.updated_at = pinned.created_at;
        storage.insert_item(&pinned, DuplicatePolicy::Bump).unwrap();
        storage.set_pinned(pinned.id, true).unwrap();

        for i in 0..4 {
            let mut item = ClipboardItem::new(ClipboardContent::Text(format!("item {i}")));
            item.updated_at = Utc::now() + Duration::seconds(i);
            storage.insert_item(&item, DuplicatePolicy::Bump).unwrap();
        }

        let evicted = storage.enforce_max_history(2).unwrap();
        assert_eq!(evicted, 2);
        assert_eq!(storage.count_items().unwrap(), 3); // 1 pinned + 2 unpinned
        assert!(storage.get_item(pinned.id).unwrap().is_some());
    }

    #[test]
    fn searches_with_fts5_and_filters_by_tag() {
        let storage = ClipboardStorage::open_in_memory().unwrap();

        let rust_item = ClipboardItem::new(ClipboardContent::Text(
            "cargo test --workspace".into(),
        ))
        .with_source_app("Kitty");
        let other_item = ClipboardItem::new(ClipboardContent::Text("grocery list".into()));

        storage.insert_item(&rust_item, DuplicatePolicy::Bump).unwrap();
        storage.insert_item(&other_item, DuplicatePolicy::Bump).unwrap();
        storage.set_title(rust_item.id, Some("Workspace tests")).unwrap();
        storage.add_tag(rust_item.id, "dev").unwrap();
        storage.add_tag(rust_item.id, "rust").unwrap();

        let hits = storage.search_items("cargo work", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].item.id, rust_item.id);
        assert_eq!(hits[0].tags, vec!["dev", "rust"]);

        // Special characters should not cause an FTS5 syntax error.
        let special = storage.search_items("--workspace", 10).unwrap();
        assert_eq!(special.len(), 1);

        let tagged = storage
            .list_items(&ItemFilter {
                tag: Some("rust".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(tagged.len(), 1);
        assert_eq!(tagged[0].item.id, rust_item.id);
    }

    #[test]
    fn opens_file_database_and_runs_idempotent_migrations() {
        let dir = std::env::temp_dir().join(format!("clipvault-test-{}", Uuid::new_v4()));
        let db_path = dir.join("history.sqlite");

        {
            let storage = ClipboardStorage::open(&db_path).unwrap();
            let item = ClipboardItem::new(ClipboardContent::Text("persisted".into()));
            storage.insert_item(&item, DuplicatePolicy::Bump).unwrap();
        }

        // Re-opening should be idempotent and preserve data.
        let reopened = ClipboardStorage::open(&db_path).unwrap();
        assert_eq!(reopened.count_items().unwrap(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
