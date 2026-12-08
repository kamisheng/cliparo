//! SQLite 存储层：多格式历史入库、去重、FTS5 检索、上限/过期清理。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use clipboard_rs::common::RustImage;
use clipboard_rs::RustImageData;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// 单条历史记录（序列化给前端）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: i64,
    pub kind: String,
    pub text: String,
    pub preview: String,
    pub source_app: Option<String>,
    pub source_bundle: Option<String>,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
    pub use_count: i64,
    pub pinned: bool,
}

/// 新记录（由剪贴板监听层填充）。
pub struct NewItem<'a> {
    pub kind: &'a str,
    pub text: Option<&'a str>,
    pub preview: &'a str,
    pub payload: Option<&'a [u8]>,
    pub formats_json: &'a str,
    pub source_app: Option<&'a str>,
    pub source_bundle: Option<&'a str>,
}

/// 采集设置（M2 先给默认值，后续接设置界面）。
pub struct CaptureSettings {
    pub max_items: u32,
    pub expire_days: u32,
    pub excluded_apps: Vec<String>,
}

pub struct Db {
    conn: Mutex<Connection>,
    /// 图片缩略图缓存：key = (条目 id, 目标边长)，value = data URL
    thumbs: Mutex<HashMap<(i64, u32), String>>,
}

impl Db {
    /// 打开（必要时创建）数据库并执行 schema 迁移。
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("创建数据目录失败: {err}"))?;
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
            thumbs: Mutex::new(HashMap::new()),
        })
    }

    /// 入库一条剪贴板内容；同内容只保留一条并刷新时间。
    pub fn insert(&self, item: NewItem<'_>) -> rusqlite::Result<Item> {
        let conn = self.conn.lock().unwrap();
        let hash = content_hash_item(item.kind, item.payload, item.text);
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

        get_locked(&conn, id)
    }

    /// 列出历史；query 非空时走 FTS5 前缀匹配。
    pub fn list(&self, query: &str, limit: u32) -> rusqlite::Result<Vec<Item>> {
        let conn = self.conn.lock().unwrap();
        let limit = limit.clamp(1, 500) as i64;
        let fts = fts_query(query);

        let mut items = Vec::new();

        if fts.is_empty() {
            let mut stmt = conn.prepare(
                "SELECT id, kind, text, preview, source_app, source_bundle,
                        created_at, last_used_at, use_count, pinned
                 FROM items ORDER BY pinned DESC, created_at DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit], row_to_item)?;
            for row in rows {
                items.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT i.id, i.kind, i.text, i.preview, i.source_app, i.source_bundle,
                        i.created_at, i.last_used_at, i.use_count, i.pinned
                 FROM items i JOIN items_fts f ON f.rowid = i.id
                 WHERE items_fts MATCH ?1
                 ORDER BY i.pinned DESC, i.created_at DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![fts, limit], row_to_item)?;
            for row in rows {
                items.push(row?);
            }
        }

        Ok(items)
    }

    /// 读取条目及其原始载荷（粘贴时还原格式用）。
    pub fn get_with_payload(
        &self,
        id: i64,
    ) -> rusqlite::Result<Option<(Item, Option<Vec<u8>>)>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT id, kind, text, preview, source_app, source_bundle,
                    created_at, last_used_at, use_count, pinned, payload
             FROM items WHERE id = ?1",
            params![id],
            |row| {
                let item = row_to_item(row)?;
                let payload: Option<Vec<u8>> = row.get(10)?;
                Ok((item, payload))
            },
        )
        .optional()
    }

    /// 固定/取消固定。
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

    /// 记录一次粘贴使用。
    /// 同时把 created_at 刷新为当前时间，让这一条排到最前（固定项除外），
    /// 其余条目相对顺序保持不变，实现「选完自动变成第一个」。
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

    /// 读取图片条目的 data URL（按目标边长缩放，带内存缓存）。
    /// 非图片条目或解码失败时返回 None。
    pub fn image_data_url(&self, id: i64, size: u32) -> Option<String> {
        let key = (id, size.clamp(32, 1024));
        if let Some(cached) = self.thumbs.lock().unwrap().get(&key) {
            return Some(cached.clone());
        }

        let payload: Vec<u8> = {
            let conn = self.conn.lock().unwrap();
            let found: Option<Option<Vec<u8>>> = conn
                .query_row(
                    "SELECT payload FROM items WHERE id = ?1 AND kind = 'image'",
                    params![id],
                    |row| row.get::<_, Option<Vec<u8>>>(0),
                )
                .optional()
                .ok()
                .flatten();
            found.flatten()
        }?;

        let image = RustImageData::from_bytes(&payload).ok()?;
        let thumb = image.thumbnail(key.1, key.1).ok()?;
        let png = thumb.to_png().ok()?;
        let url = format!("data:image/png;base64,{}", base64_encode(png.get_bytes()));

        self.thumbs.lock().unwrap().insert(key, url.clone());
        Some(url)
    }

    /// 读取采集设置（未配置时用默认值）。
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
            .unwrap_or_else(|| {
                vec!["1Password".to_string(), "Keychain Access".to_string()]
            });

        CaptureSettings {
            max_items,
            expire_days,
            excluded_apps,
        }
    }

    /// 按上限与过期天数清理（固定项不清理）。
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
        CREATE TRIGGER IF NOT EXISTS items_au AFTER UPDATE ON items BEGIN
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

fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        id: row.get(0)?,
        kind: row.get(1)?,
        text: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
        preview: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
        source_app: row.get(4)?,
        source_bundle: row.get(5)?,
        created_at: row.get(6)?,
        last_used_at: row.get(7)?,
        use_count: row.get(8)?,
        pinned: row.get::<_, i64>(9)? != 0,
    })
}

fn get_locked(conn: &Connection, id: i64) -> rusqlite::Result<Item> {
    conn.query_row(
        "SELECT id, kind, text, preview, source_app, source_bundle,
                created_at, last_used_at, use_count, pinned
         FROM items WHERE id = ?1",
        params![id],
        row_to_item,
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
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(160).collect()
}

/// 极简 base64 编码（只用于把缩略图 PNG 包成 data URL，避免额外依赖）。
pub(crate) fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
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

/// 把用户输入转成安全的 FTS5 前缀查询：每个 token 用双引号包裹并加 `*`。
fn fts_query(query: &str) -> String {
    query
        .split_whitespace()
        .map(|token| token.replace('"', ""))
        .filter(|token| !token.is_empty())
        .map(|token| format!("\"{token}\"*"))
        .collect::<Vec<_>>()
        .join(" ")
}