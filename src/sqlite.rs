use rusqlite::{types::ValueRef, Connection, OpenFlags, Result};
use std::path::Path;

pub struct TableData {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total_rows: usize,
    pub total_rows_exact: bool,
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
    db_path: std::path::PathBuf,
}

impl Database {
    pub fn open_readonly(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Self {
            conn,
            db_path: path.to_path_buf(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.db_path
    }

    /// 供后台线程独立打开只读连接执行精确 COUNT(*) 统计
    pub fn count_exact_on_path(
        path: &Path,
        table_name: &str,
        where_clause: Option<&str>,
    ) -> Result<usize> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let filter = where_clause
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!(" WHERE {}", s))
            .unwrap_or_default();
        let sql = format!("SELECT COUNT(*) FROM {}{}", quote_ident(table_name), filter);
        let count: i64 = conn.query_row(&sql, [], |row| row.get(0))?;
        Ok(count.max(0) as usize)
    }

    fn get_master_names(&self, obj_type: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT name FROM sqlite_master WHERE type = ?1 AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )?;
        let rows = stmt.query_map([obj_type], |row| row.get::<_, String>(0))?;
        let mut names = Vec::new();
        for name in rows {
            names.push(name?);
        }
        Ok(names)
    }

    pub fn get_table_names(&self) -> Result<Vec<String>> {
        self.get_master_names("table")
    }

    pub fn get_view_names(&self) -> Result<Vec<String>> {
        self.get_master_names("view")
    }

    pub fn get_index_names(&self) -> Result<Vec<String>> {
        self.get_master_names("index")
    }

    /// 获取索引定义与组成列（构造为 TableData 以便复用右侧数据表展示）
    pub fn get_index_info_table(&self, index_name: &str) -> Result<TableData> {
        let (tbl_name, create_sql): (String, String) = self
            .conn
            .query_row(
                "SELECT tbl_name, COALESCE(sql, '-- 自动创建的唯一/主键约束索引 (无显式 CREATE INDEX SQL)') FROM sqlite_master WHERE type='index' AND name = ?1",
                [index_name],

                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap_or_else(|_| (String::new(), String::from("-- 未找到索引定义")));

        let pragma_sql = format!("PRAGMA index_info({})", quote_ident(index_name));
        let mut stmt = self.conn.prepare(&pragma_sql)?;
        let iter = stmt.query_map([], |row| {
            let seqno: i64 = row.get(0)?;
            let cid: i64 = row.get(1)?;
            let col_name: Option<String> = row.get(2)?;
            Ok(vec![
                seqno.to_string(),
                tbl_name.clone(),
                col_name.unwrap_or_else(|| String::from("<expr>")),
                cid.to_string(),
                create_sql.clone(),
            ])
        })?;

        let mut rows = Vec::new();
        for r in iter {
            rows.push(r?);
        }
        if rows.is_empty() {
            rows.push(vec![
                "0".into(),
                tbl_name,
                "-".into(),
                "-".into(),
                create_sql,
            ]);
        }
        let total = rows.len();
        Ok(TableData {
            columns: vec![
                "seqno".into(),
                "table".into(),
                "column".into(),
                "cid".into(),
                "create_sql".into(),
            ],
            rows,
            total_rows: total,
            total_rows_exact: true,
        })
    }

    /// 导出当前表/视图在指定 WHERE 与 ORDER BY 下的全量匹配数据（上限 100,000 行）
    pub fn query_all_for_export(
        &self,
        table_name: &str,
        where_clause: Option<&str>,
        order_by: Option<(&str, bool)>,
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

        let sql = format!(
            "SELECT * FROM {}{}{} LIMIT 100000",
            quote_ident(table_name),
            filter,
            order_sql
        );
        self.execute_select_sql(&sql, None, true)
    }

    /// 纯 SQL 快速探测行数：上限 10000 条内直接给出精确总数，超出则立即截断转入惰性分页
    fn probe_row_count(&self, quoted_table: &str, filter: &str) -> Result<Option<usize>> {
        const PROBE_CAP: usize = 10_000;
        let probe_sql = format!(
            "SELECT COUNT(*) FROM (SELECT 1 FROM {}{} LIMIT {})",
            quoted_table,
            filter,
            PROBE_CAP + 1
        );
        let count: i64 = self.conn.query_row(&probe_sql, [], |row| row.get(0))?;
        let count = count.max(0) as usize;
        if count <= PROBE_CAP {
            Ok(Some(count))
        } else {
            Ok(None)
        }
    }

    /// 支持可选 WHERE 过滤条件与 ORDER BY 排序的分页查询（超过 10,000 行自动转入惰性分页）
    pub fn query_table_page(
        &self,
        table_name: &str,
        where_clause: Option<&str>,
        order_by: Option<(&str, bool)>,
        limit: usize,
        offset: usize,
        cached_total: Option<(usize, bool)>,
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
        let (known_total, is_exact) = match cached_total {
            Some((total, true)) => (Some(total), true),
            Some((known_min, false)) => (Some(known_min), false),
            None => {
                match self.probe_row_count(&quoted_table, &filter)? {
                    Some(exact) => (Some(exact), true),
                    None => (None, false),
                }
            }
        };

        // 惰性模式下多查 1 条以探测是否还有下一页
        let fetch_limit = if is_exact { limit } else { limit + 1 };
        let data_sql = format!(
            "SELECT * FROM {}{}{} LIMIT {} OFFSET {}",
            quoted_table, filter, order_sql, fetch_limit, offset
        );
        let mut data = self.execute_select_sql(&data_sql, known_total, is_exact)?;

        if !is_exact {
            let has_more = data.rows.len() > limit;
            if has_more {
                data.rows.truncate(limit);
            }
            if !data.rows.is_empty() {
                let min_seen = offset + data.rows.len() + usize::from(has_more);
                data.total_rows = data.total_rows.max(min_seen);
                data.total_rows_exact = !has_more;
            }
        }

        Ok(data)
    }

    /// 执行用户输入的自定义 SQL 语句（校验只读查询前缀 + 只读数据库连接双重保护）
    pub fn execute_custom_sql(&self, raw_sql: &str) -> Result<TableData> {
        if !is_readonly_query(raw_sql) {
            return Err(rusqlite::Error::InvalidQuery);
        }
        self.execute_select_sql(raw_sql, None, true)
    }

    /// 通用查询执行器，提取动态列与字符串行数据
    fn execute_select_sql(
        &self,
        sql: &str,
        known_total: Option<usize>,
        total_rows_exact: bool,
    ) -> Result<TableData> {
        let mut stmt = self.conn.prepare(sql)?;

        let columns: Vec<String> = stmt
            .column_names()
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
            total_rows_exact,
        })
    }

    pub fn get_table_schema(&self, table_name: &str) -> Result<TableSchema> {
        let create_sql: String = self
            .conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type IN ('table', 'view') AND name = ?1",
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
