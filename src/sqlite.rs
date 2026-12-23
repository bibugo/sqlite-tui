use rusqlite::{types::ValueRef, Connection, OpenFlags, Result};
use std::path::Path;

pub struct TableData {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total_rows: usize,
}

pub struct TableSchema {
    pub columns: Vec<ColumnInfo>,
    pub create_sql: String,
}

pub struct ColumnInfo {
    pub cid: i64,
    pub name: String,
    pub col_type: String,
    pub notnull: bool,
    pub dflt_value: String,
    pub pk: bool,
}

/// 对 SQLite 标识符（表名/列名）进行安全双引号转义：内部 " 替换为 ""
pub fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// 剥离 SQL 前导空白与注释，校验是否为纯只读查询语句
fn is_readonly_query(sql: &str) -> bool {
    let mut s = sql.trim_start();
    loop {
        if let Some(rest) = s.strip_prefix("--") {
            s = rest
                .split_once('\n')
                .map(|(_, after)| after)
                .unwrap_or("")
                .trim_start();
        } else if let Some(rest) = s.strip_prefix("/*") {
            let Some((_, after)) = rest.split_once("*/") else {
                return false;
            };
            s = after.trim_start();
        } else {
            break;
        }
    }
    // 禁止包含分号的多语句堆叠（允许末尾单个分号）
    let without_trailing_semi = s.trim_end().trim_end_matches(';');
    if without_trailing_semi.contains(';') {
        return false;
    }

    let first_word = without_trailing_semi
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();

    match first_word.as_str() {
        "SELECT" | "WITH" | "EXPLAIN" => true,
        // PRAGMA 仅放行只读查询形式，拦截带 '=' 的赋值修改语句
        "PRAGMA" => !without_trailing_semi.contains('='),
        _ => false,
    }
}

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open_readonly(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Self { conn })
    }

    pub fn get_table_names(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )?;

        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;

        let mut tables = Vec::new();
        for name in rows {
            tables.push(name?);
        }
        Ok(tables)
    }

    /// 支持可选 WHERE 过滤条件与 ORDER BY 排序的分页查询（传入 cached_total 时跳过重复 COUNT(*)）
    pub fn query_table_page(
        &self,
        table_name: &str,
        where_clause: Option<&str>,
        order_by: Option<(&str, bool)>,
        limit: usize,
        offset: usize,
        cached_total: Option<usize>,
    ) -> Result<TableData> {
        let filter = where_clause
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!(" WHERE {}", s))
            .unwrap_or_default();

        let order_sql = match order_by {
            Some((col, is_asc)) => {
                let dir = if is_asc { "ASC" } else { "DESC" };
                format!(" ORDER BY {} {}", quote_ident(col), dir)
            }
            None => String::new(),
        };

        let quoted_table = quote_ident(table_name);
        let total_rows = match cached_total {
            Some(total) => total,
            None => {
                let count_sql = format!("SELECT COUNT(*) FROM {}{}", quoted_table, filter);
                let count: i64 = self.conn.query_row(&count_sql, [], |row| row.get(0))?;
                count.max(0) as usize
            }
        };

        let data_sql = format!(
            "SELECT * FROM {}{}{} LIMIT {} OFFSET {}",
            quoted_table, filter, order_sql, limit, offset
        );
        self.execute_select_sql(&data_sql, Some(total_rows))
    }

    /// 执行用户输入的自定义 SQL 语句（校验只读查询前缀 + 只读数据库连接双重保护）
    pub fn execute_custom_sql(&self, raw_sql: &str) -> Result<TableData> {
        if !is_readonly_query(raw_sql) {
            return Err(rusqlite::Error::InvalidQuery);
        }
        self.execute_select_sql(raw_sql, None)
    }

    /// 通用查询执行器，提取动态列与字符串行数据
    fn execute_select_sql(&self, sql: &str, known_total: Option<usize>) -> Result<TableData> {
        let mut stmt = self.conn.prepare(sql)?;

        let columns: Vec<String> = stmt
            .column_names()
            .into_iter()
            .map(|s| s.to_string())
            .collect();
        let col_count = columns.len();

        let mut rows_iter = stmt.query([])?;
        let mut rows = Vec::new();

        while let Some(row) = rows_iter.next()? {
            let mut current_row = Vec::with_capacity(col_count);
            for i in 0..col_count {
                let val_str = match row.get_ref(i)? {
                    ValueRef::Null => String::from("NULL"),
                    ValueRef::Integer(v) => v.to_string(),
                    ValueRef::Real(v) => v.to_string(),
                    ValueRef::Text(v) => String::from_utf8_lossy(v).into_owned(),
                    ValueRef::Blob(v) => format!("<BLOB {} bytes>", v.len()),
                };
                current_row.push(val_str);
            }
            rows.push(current_row);
        }

        let total_rows = known_total.unwrap_or(rows.len());
        Ok(TableData {
            columns,
            rows,
            total_rows,
        })
    }

    pub fn get_table_schema(&self, table_name: &str) -> Result<TableSchema> {
        let create_sql: String = self
            .conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name = ?1",
                [table_name],

                |row| row.get::<_, Option<String>>(0),
            )?
            .unwrap_or_else(|| String::from("-- 无建表 SQL 记录"));

        let pragma_sql = format!("PRAGMA table_info({})", quote_ident(table_name));
        let mut stmt = self.conn.prepare(&pragma_sql)?;

        let col_iter = stmt.query_map([], |row| {
            let dflt: Option<String> = row.get(4)?;
            Ok(ColumnInfo {
                cid: row.get(0)?,
                name: row.get(1)?,
                col_type: row.get(2)?,
                notnull: row.get::<_, i64>(3)? != 0,
                dflt_value: dflt.unwrap_or_else(|| String::from("NULL")),
                pk: row.get::<_, i64>(5)? != 0,
            })
        })?;

        let mut columns = Vec::new();
        for col in col_iter {
            columns.push(col?);
        }

        Ok(TableSchema {
            columns,
            create_sql,
        })
    }
}
