mod app;
mod cli;
mod i18n;
mod sqlite;
mod theme;
mod ui;

use clap::Parser;
use cli::Args;
use i18n::Lang;
use sqlite::Database;
use std::process;

fn main() {
    let args = Args::parse();
    let db_path = args.db_path();

    // 1. 以只读模式打开数据库，拦截底层报错并给出友好提示
    let db = match Database::open_readonly(&db_path) {
        Ok(d) => d,
        Err(e) => {
            if !db_path.exists() {
                eprintln!("错误: 找不到数据库文件 '{}'", db_path.display());
            } else {
                eprintln!("错误: 无法打开数据库 '{}' ({})", db_path.display(), e);
            }
            process::exit(1);
        }
    };

    // 2. 查询所有用户表名
    let tables = match db.get_table_names() {
        Ok(t) => t,
        Err(e) => {
            eprintln!(
                "错误: 无法读取数据库表结构，请确认 '{}' 是有效的 SQLite3 文件 ({})",
                db_path.display(),
                e
            );
            process::exit(1);
        }
    };

    if tables.is_empty() {
        eprintln!("提示: 数据库 '{}' 中没有任何用户表。", db_path.display());
        return;
    }

    // 3. 定位默认选中的表索引
    let initial_index = match &args.table {
        Some(t) => match tables.iter().position(|name| name == t) {
            Some(idx) => idx,
            None => {
                eprintln!("错误: 表 '{}' 不存在。可用表: {:?}", t, tables);
                process::exit(1);
            }
        },
        None => 0,
    };

    // 4. 启动 TUI 界面
    let lang = Lang::from_str_opt(args.lang.as_deref());
    if let Err(e) = ui::run(db, tables, initial_index, args.limit, lang) {
        eprintln!("运行异常: {}", e);
        process::exit(1);
    }
}
