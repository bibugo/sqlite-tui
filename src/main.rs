mod app;
mod clipboard;
mod i18n;
mod sqlite;
mod theme;
mod ui;

use clap::Parser;
use i18n::Lang;
use sqlite::Database;
use std::path::PathBuf;
use std::process;

/// lzsql - 轻量级只读终端 SQLite 数据库浏览器
#[derive(Parser, Debug)]
#[command(name = "lzsql", version, about)]
struct Args {
    /// SQLite 数据库文件路径（直接传入位置参数）
    #[arg(value_name = "DB_PATH")]
    db_path: Option<PathBuf>,

    /// 使用 -f / --file 指定 SQLite 数据库文件路径
    #[arg(short = 'f', long = "file", value_name = "PATH")]
    file: Option<PathBuf>,

    /// 固定每页显示的行数（不指定则随终端窗口高度动态计算）
    #[arg(short = 'l', long = "limit")]
    limit: Option<usize>,

    /// 指定默认打开的表名（不指定则默认打开第一张表）
    #[arg(short = 't', long = "table")]
    table: Option<String>,

    /// 界面语言（zh 或 en，默认自动跟随系统 LANG 环境变量）
    #[arg(long = "lang", value_name = "LANG")]
    lang: Option<String>,
}

impl Args {
    fn resolve_db_path(&self) -> Option<&PathBuf> {
        self.file.as_ref().or(self.db_path.as_ref())
    }
}

fn main() {
    let args = Args::parse();

    // 1. 解析数据库文件路径
    let Some(db_path) = args.resolve_db_path() else {
        eprintln!("错误: 请提供 SQLite 数据库文件路径。示例: lzsql app.db");
        process::exit(1);
    };

    if !db_path.exists() {
        eprintln!("错误: 数据库文件不存在 -> {}", db_path.display());
        process::exit(1);
    }

    // 2. 以只读模式打开数据库并获取所有表名
    let db = match Database::open_readonly(db_path) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("错误: 无法打开数据库 ({}): {}", db_path.display(), e);
            process::exit(1);
        }
    };

    let tables = match db.get_table_names() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("错误: 读取数据表列表失败: {}", e);
            process::exit(1);
        }
    };

    if tables.is_empty() {
        eprintln!("提示: 该数据库中没有任何用户数据表。");
        process::exit(0);
    }

    // 3. 定位启动时默认选中的表索引
    let initial_index = match &args.table {
        Some(target) => match tables.iter().position(|t| t == target) {
            Some(idx) => idx,
            None => {
                eprintln!(
                    "错误: 找不到指定的数据表 \"{}\"。可用表: {}",
                    target,
                    tables.join(", ")
                );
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
