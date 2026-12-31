//! SQLite 存储层：多格式历史入库、去重、FTS5 检索、上限/过期清理。

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;

use clipboard_rs::RustImageData;
use clipboard_rs::common::RustImage;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// 粘贴时读取的完整内容。
pub struct Item {
    pub kind: String,
    pub text: String,
}

/// 卡片列表只携带短文本和文件路径，长文本在悬停预览时再取。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: i64,
    pub kind: String,
    pub text: Option<String>,
    pub preview: String,
    pub created_at: i64,
    pub pinned: bool,
}

const INLINE_BYTES: usize = 1024;

/// 新记录。
pub struct NewItem<'a> {
    pub hash: &'a str,
    pub kind: &'a str,
    pub text: Option<&'a str>,
    pub preview: &'a str,
    pub payload: Option<&'a [u8]>,
    pub formats_json: &'a str,
    pub source_app: Option<&'a str>,
    pub source_bundle: Option<&'a str>,
}

/// 采集设置。
pub struct CaptureSettings {
    pub max_items: u32,
    pub expire_days: u32,
    pub excluded_apps: Vec<String>,
}

#[derive(Default)]
struct Thumbnails {
    entries: VecDeque<((String, u32), String)>,
}

impl Thumbnails {
    fn get(&mut self, key: &(String, u32)) -> Option<String> {
        let index = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(index)?;
        let url = entry.1.clone();
        self.entries.push_back(entry);
        Some(url)
    }

    fn insert(&mut self, key: (String, u32), url: String) {
        const LIMIT: usize = 16 * 1024 * 1024;
        if url.len() > LIMIT {
            return;
        }
        self.entries.retain(|(k, _)| *k != key);
        let mut bytes = self.entries.iter().map(|(_, v)| v.len()).sum::<usize>() + url.len();
        while bytes > LIMIT || self.entries.len() >= 64 {
            bytes -= self.entries.pop_front().unwrap().1.len();
        }
        self.entries.push_back((key, url));
    }
}

pub struct Db {
    conn: Mutex<Connection>,
    thumbs: Mutex<Thumbnails>,
}

impl Db {
    /// 打开或创建数据库并执行 schema 迁移。
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| format!("创建数据目录失败: {err}"))?;
        }

        let conn = Connection::open(path).map_err(|err| format!("打开数据库失败: {err}"))?;
        conn.busy_timeout(std::time::Duration::from_secs(3))
            .map_err(|err| err.to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|err| err.to_string())?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|err| err.to_string())?;
        migrate(&conn).map_err(|err| format!("初始化表结构失败: {err}"))?;

        Ok(Self {
            conn: Mutex::new(conn),
            thumbs: Mutex::default(),
        })
    }

    /// 入库一条剪贴板内容；同内容只保留一条并刷新时间。
    pub fn insert(&self, item: NewItem<'_>) -> rusqlite::Result<i64> {
        let conn = self.conn.lock().unwrap();
        let hash = item.hash;
        let now = now_ms();

        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM items WHERE content_hash = ?1",
                params![hash],
                |row| row.get(0),
            )
            .optional()?;

        let id = match existing {
            Some(id) => {
                conn.execute(
                    "UPDATE items SET created_at = ?2,
                            source_app = COALESCE(?3, source_app),
                            source_bundle = COALESCE(?4, source_bundle)
                     WHERE id = ?1",
                    params![id, now, item.source_app, item.source_bundle],
                )?;
                id
            }
            None => {
                conn.execute(
                    "INSERT INTO items
                       (kind, content_hash, text, payload, formats_json, preview,
                        source_app, source_bundle, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        item.kind,
                        hash,
                        item.text,
                        item.payload,
                        item.formats_json,
                        item.preview,
                        item.source_app,
                        item.source_bundle,
                        now
                    ],
                )?;
                conn.last_insert_rowid()
            }
        };

        Ok(id)
    }

    /// 拉取卡片摘要，搜索时在命中位置截取上下文。
    pub fn list(&self, query: &str, limit: u32) -> rusqlite::Result<Vec<Card>> {
        let terms = search_terms(query);
        let mut sql = format!(
            "SELECT id, kind, preview, created_at, pinned,
                    CASE WHEN ?1 OR kind = 'files' OR octet_length(text) <= {INLINE_BYTES}
                         THEN text END
             FROM items"
        );
        let (filter, values) = search_filter(&terms);
        sql.push_str(&filter);
        sql.push_str(" ORDER BY pinned DESC, created_at DESC, id DESC LIMIT ?");
        let searching = !terms.is_empty();
        let limit = limit.clamp(1, 500);
        let mut args: Vec<&dyn rusqlite::ToSql> = vec![&searching];
        args.extend(values.iter().map(|v| v as &dyn rusqlite::ToSql));
        args.push(&limit);

        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare_cached(&sql)?;
        stmt.query_map(args.as_slice(), |row| {
            let kind: String = row.get(1)?;
            let mut preview = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            let text = row.get_ref(5)?.as_str().ok();
            if searching
                && kind != "files"
                && let Some(full) = text
            {
                preview = search_preview(full, &terms);
            }
            Ok(Card {
                id: row.get(0)?,
                text: text
                    .filter(|s| kind == "files" || s.len() <= INLINE_BYTES)
                    .map(str::to_owned),
                kind,
                preview,
                created_at: row.get(3)?,
                pinned: row.get::<_, i64>(4)? != 0,
            })
        })?
        .collect()
    }

    pub fn text(&self, id: i64) -> rusqlite::Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT text FROM items WHERE id = ?1 AND text IS NOT NULL",
            params![id],
            |row| row.get(0),
        )
        .optional()
    }

    /// 读取条目及其原始载荷。
    pub fn get_with_payload(&self, id: i64) -> rusqlite::Result<Option<(Item, Option<Vec<u8>>)>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT kind, text, payload FROM items WHERE id = ?1",
            params![id],
            |row| {
                let item = Item {
                    kind: row.get(0)?,
                    text: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                };
                Ok((item, row.get(2)?))
            },
        )
        .optional()
    }

    pub fn set_pinned(&self, id: i64, pinned: bool) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE items SET pinned = ?2 WHERE id = ?1",
            params![id, i64::from(pinned)],
        )?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM items WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// 记录一次粘贴使用，并把该条排到最前（固定项除外）。
    pub fn mark_used(&self, id: i64) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = now_ms();
        conn.execute(
            "UPDATE items
             SET last_used_at = ?2, use_count = use_count + 1, created_at = ?2
             WHERE id = ?1",
            params![id, now],
        )?;
        Ok(())
    }

    /// 读取图片条目的 data URL，按目标边长缩放并缓存。
    pub fn image_data_url(&self, id: i64, size: u32) -> Option<String> {
        // SQLite 会复用已删除的行号。以内容哈希为键，命中时不读取原图。
        let (key, payload) = {
            let conn = self.conn.lock().unwrap();
            let hash: String = conn
                .prepare_cached("SELECT content_hash FROM items WHERE id = ?1 AND kind = 'image'")
                .ok()?
                .query_row([id], |row| row.get(0))
                .ok()?;
            let key = (hash, size.clamp(32, 1024));
            if let Some(cached) = self.thumbs.lock().unwrap().get(&key) {
                return Some(cached);
            }
            let bytes: Vec<u8> = conn
                .query_row("SELECT payload FROM items WHERE id = ?1", [id], |row| {
                    row.get(0)
                })
                .ok()?;
            (key, bytes)
        };

        let image = RustImageData::from_bytes(&payload).ok()?;
        let thumb = image.thumbnail(key.1, key.1).ok()?;
        let png = thumb.to_png().ok()?;
        let url = format!("data:image/png;base64,{}", base64_encode(png.get_bytes()));

        self.thumbs.lock().unwrap().insert(key, url.clone());
        Some(url)
    }

    pub fn auto_update_checks(&self) -> bool {
        read_setting(&self.conn.lock().unwrap(), "auto_update_checks").as_deref() != Some("false")
    }

    pub fn set_auto_update_checks(&self, enabled: bool) -> rusqlite::Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO settings(key, value) VALUES ('auto_update_checks', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![enabled.to_string()],
        )?;
        Ok(())
    }

    /// 读取采集设置，未配置时用默认值。
    pub fn settings(&self) -> CaptureSettings {
        let conn = self.conn.lock().unwrap();
        let max_items = read_setting(&conn, "max_items")
            .and_then(|v| v.parse().ok())
            .unwrap_or(500);
        let expire_days = read_setting(&conn, "expire_days")
            .and_then(|v| v.parse().ok())
            .unwrap_or(90);
        let excluded_apps = read_setting(&conn, "excluded_apps")
            .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
            .unwrap_or_else(|| vec!["1Password".to_string(), "Keychain Access".to_string()]);

        CaptureSettings {
            max_items,
            expire_days,
            excluded_apps,
        }
    }

    /// 按上限与过期天数清理，固定项不清理。
    pub fn cleanup(&self, max_items: u32, expire_days: u32) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "DELETE FROM items WHERE pinned = 0 AND id NOT IN (
               SELECT id FROM items ORDER BY pinned DESC, created_at DESC LIMIT ?1
             )",
            params![max_items.clamp(1, 100_000)],
        )?;

        if expire_days > 0 {
            let cutoff = now_ms() - i64::from(expire_days) * 86_400_000;
            conn.execute(
                "DELETE FROM items WHERE pinned = 0 AND created_at < ?1",
                params![cutoff],
            )?;
        }

        Ok(())
    }
}

fn read_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![key],
        |row| row.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS items (
          id           INTEGER PRIMARY KEY,
          kind         TEXT NOT NULL,
          content_hash TEXT NOT NULL,
          text         TEXT,
          payload      BLOB,
          formats_json TEXT NOT NULL,
          preview      TEXT,
          source_app   TEXT,
          source_bundle TEXT,
          created_at   INTEGER NOT NULL,
          last_used_at INTEGER,
          use_count    INTEGER DEFAULT 0,
          pinned       INTEGER DEFAULT 0
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_items_hash ON items(content_hash);
        CREATE INDEX IF NOT EXISTS idx_items_created ON items(created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_items_pinned ON items(pinned DESC, created_at DESC);

        CREATE VIRTUAL TABLE IF NOT EXISTS items_fts USING fts5(
          text, content='items', content_rowid='id', tokenize='unicode61'
        );

        CREATE TRIGGER IF NOT EXISTS items_ai AFTER INSERT ON items BEGIN
          INSERT INTO items_fts(rowid, text) VALUES (new.id, new.text);
        END;
        CREATE TRIGGER IF NOT EXISTS items_ad AFTER DELETE ON items BEGIN
          INSERT INTO items_fts(items_fts, rowid, text) VALUES ('delete', old.id, old.text);
        END;
        DROP TRIGGER IF EXISTS items_au;
        CREATE TRIGGER IF NOT EXISTS items_text_au AFTER UPDATE OF text ON items
        WHEN old.text IS NOT new.text BEGIN
          INSERT INTO items_fts(items_fts, rowid, text) VALUES ('delete', old.id, old.text);
          INSERT INTO items_fts(rowid, text) VALUES (new.id, new.text);
        END;

        CREATE TABLE IF NOT EXISTS settings (
          key   TEXT PRIMARY KEY,
          value TEXT NOT NULL
        );
        "#,
    )
}

pub fn content_hash_item(kind: &str, payload: Option<&[u8]>, text: Option<&str>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(kind.as_bytes());
    hasher.update([0u8]);
    if let Some(bytes) = payload {
        hasher.update(bytes);
    }
    hasher.update([0u8]);
    if let Some(text) = text {
        hasher.update(text.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn make_preview(text: &str) -> String {
    let mut space = true;
    let mut preview: String = text
        .chars()
        .filter_map(|ch| {
            if ch.is_whitespace() {
                let repeated = space;
                space = true;
                (!repeated).then_some(' ')
            } else {
                space = false;
                Some(ch)
            }
        })
        .take(160)
        .collect();
    if preview.ends_with(' ') {
        preview.pop();
    }
    preview
}

/// 极简 base64 编码，仅用于把缩略图 PNG 包成 data URL，避免额外依赖。
pub(crate) fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn search_terms(query: &str) -> Vec<&str> {
    let terms: Vec<_> = query.split_whitespace().take(33).collect();
    if terms.len() > 32 {
        vec![query.trim()]
    } else {
        terms
    }
}

/// 英文单词使用 FTS5 前缀索引。连续中文、代码符号和路径按字面匹配。
fn search_filter(terms: &[&str]) -> (String, Vec<String>) {
    if terms.is_empty() {
        return (String::new(), vec![]);
    }
    let mut filters = Vec::new();
    let mut values = Vec::new();
    let mut prefixes = Vec::new();
    for &term in terms {
        if term.bytes().all(|c| c.is_ascii_alphanumeric()) {
            prefixes.push(format!("\"{term}\"*"));
        } else if term.bytes().any(|c| c.is_ascii_alphabetic()) {
            filters.push("instr(lower(text), lower(?)) > 0");
            values.push(term.to_owned());
        } else {
            filters.push("instr(CAST(text AS BLOB), CAST(? AS BLOB)) > 0");
            values.push(term.to_owned());
        }
    }
    if !prefixes.is_empty() {
        filters.push("id IN (SELECT rowid FROM items_fts WHERE items_fts MATCH ?)");
        values.push(prefixes.join(" "));
    }
    (format!(" WHERE {}", filters.join(" AND ")), values)
}

fn search_preview(text: &str, terms: &[&str]) -> String {
    let mut lower = None;
    for &term in terms {
        let hit = text.find(term).or_else(|| {
            if !term.bytes().any(|c| c.is_ascii_alphabetic()) {
                return None;
            }
            lower
                .get_or_insert_with(|| text.to_ascii_lowercase())
                .find(&term.to_ascii_lowercase())
        });
        if let Some(pos) = hit {
            if let Some((start, _)) = text[..pos].char_indices().rev().nth(5) {
                return format!("…{}", make_preview(&text[start..]));
            }
            break;
        }
    }
    make_preview(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Db {
        Db::open(Path::new(":memory:")).unwrap()
    }

    fn add(db: &Db, kind: &str, text: &str, payload: Option<&[u8]>) -> i64 {
        db.insert(NewItem {
            hash: &content_hash_item(kind, payload, Some(text)),
            kind,
            text: Some(text),
            preview: &make_preview(text),
            payload,
            formats_json: "[]",
            source_app: None,
            source_bundle: None,
        })
        .unwrap()
    }

    #[test]
    fn removing_one_clip_also_removes_its_search_hit_and_paste_payload() {
        let db = db();
        let remove = add(&db, "html", "sample removed", Some(b"<b>sample</b>"));
        let keep = add(&db, "text", "sample kept", None);
        db.set_pinned(remove, true).unwrap();
        db.delete(remove).unwrap();
        assert!(db.get_with_payload(remove).unwrap().is_none());
        assert!(db.list("removed", 10).unwrap().is_empty());
        let matches = db.list("sample", 10).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].id, keep);
    }

    #[test]
    fn thumbnail_cache_keeps_recent_entries_and_limits_bytes() {
        let mut cache = Thumbnails::default();
        let key = |n: u32| (n.to_string(), 512);
        for i in 0..64 {
            cache.insert(key(i), i.to_string());
        }
        assert_eq!(cache.get(&key(0)).as_deref(), Some("0"));
        cache.insert(key(64), "next".into());
        assert!(cache.get(&key(1)).is_none());
        assert!(cache.get(&key(0)).is_some());
        cache.insert(key(65), "x".repeat(16 * 1024 * 1024));
        assert_eq!(cache.entries.len(), 1);
        cache.insert(key(65), "replacement".into());
        assert_eq!(cache.entries.len(), 1);
    }

    #[test]
    fn update_check_preference_does_not_change_capture_settings() {
        let db = db();
        assert!(db.auto_update_checks());
        db.set_auto_update_checks(false).unwrap();
        assert!(!db.auto_update_checks());
        assert_eq!(db.settings().max_items, 500);
        db.set_auto_update_checks(true).unwrap();
        assert!(db.auto_update_checks());
    }

    #[test]
    fn compact_cards_keep_search_context_and_original_paste_formats() {
        let db = db();
        let text = format!("{}📎本周预算审批流程调整", "段落 \n".repeat(2500));
        let html = b"<b>original</b>";
        let id = add(&db, "html", &text, Some(html));
        let card = db.list("", 10).unwrap().pop().unwrap();
        assert!(card.text.is_none());
        assert!(serde_json::to_vec(&card).unwrap().len() < INLINE_BYTES);
        assert!(!card.preview.contains("审批流程"));
        let hit = db.list("审批流程", 10).unwrap().pop().unwrap();
        assert_eq!(hit.id, id);
        assert!(hit.preview.starts_with("…"));
        assert!(hit.preview.contains("审批流程"));
        assert_eq!(db.text(id).unwrap().unwrap(), text);
        let (paste, bytes) = db.get_with_payload(id).unwrap().unwrap();
        assert_eq!(paste.kind, "html");
        assert_eq!(paste.text, text);
        assert_eq!(bytes.unwrap(), html);
    }

    #[test]
    fn search_combines_prefixes_with_literal_cjk_symbols_and_paths() {
        let db = db();
        let a = add(&db, "text", "Cliparo 更新说明 20% C++ a_b \"alpha\"", None);
        let b = add(&db, "text", "Clipping update 209 C# axb", None);
        let path = r"C:\Documents\重要会议记录.PDF";
        let c = add(&db, "files", path, None);
        db.set_pinned(a, true).unwrap();
        for q in ["CLIP 说明", "20%", "C++", "a_b", "\"", "  新说   al "] {
            let hits = db.list(q, 10).unwrap();
            assert_eq!(hits.len(), 1, "{q}");
            assert_eq!(hits[0].id, a);
        }
        let files = db.list("会议记录.pdf", 10).unwrap();
        assert_eq!(files[0].text.as_deref(), Some(path));
        assert_eq!(files[0].id, c);
        assert_eq!(db.list("clip", 10).unwrap().len(), 2);
        assert_eq!(db.list("clip", 1).unwrap()[0].id, a);
        assert_eq!(db.list("clipp", 10).unwrap()[0].id, b);
        assert!(db.list("a%b", 10).unwrap().is_empty());
        assert_eq!(db.list("  ", 10).unwrap().len(), 3);
    }

    #[test]
    fn upgrade_replaces_metadata_trigger_without_reindexing_history() {
        let db = db();
        let id = add(&db, "text", "first", None);
        db.set_pinned(id, true).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute_batch(
                "DROP TRIGGER items_text_au;
                CREATE TRIGGER items_au AFTER UPDATE ON items BEGIN
                  INSERT INTO items_fts(items_fts, rowid, text) VALUES ('delete', old.id, old.text);
                  INSERT INTO items_fts(rowid, text) VALUES (new.id, new.text);
                END;",
            )
            .unwrap();
            migrate(&conn).unwrap();
            migrate(&conn).unwrap();
        }
        let before = db.conn.lock().unwrap().total_changes();
        db.mark_used(id).unwrap();
        assert_eq!(db.conn.lock().unwrap().total_changes(), before + 1);
        assert!(db.list("first", 10).unwrap()[0].pinned);
        db.conn
            .lock()
            .unwrap()
            .execute("UPDATE items SET text='second' WHERE id=?1", [id])
            .unwrap();
        assert!(db.list("first", 10).unwrap().is_empty());
        assert_eq!(db.list("sec", 10).unwrap()[0].id, id);
    }

    #[test]
    fn previews_fold_whitespace_and_stop_at_unicode_boundaries() {
        assert_eq!(
            make_preview("   中文\n \t 一二  \u{2002}三 "),
            "中文 一二 三"
        );
        assert_eq!(make_preview(&"测".repeat(50_000)), "测".repeat(160));
        assert!(make_preview("  \n \t").is_empty());
    }
}
