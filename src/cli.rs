use clap::Parser;
use std::path::PathBuf;

/// 一个轻量的终端 SQLite 数据库浏览器
#[derive(Parser, Debug)]
#[command(version, about, long_about = None, arg_required_else_help = true)]
pub struct Args {
    /// 通过 -f / --file 指定数据库文件路径
    #[arg(
        short = 'f',
        long = "file",
        value_name = "PATH",
        required_unless_present = "positional_file"
    )]
    pub file: Option<PathBuf>,

    /// 支持直接把文件路径作为位置参数传入（例如: lazysqlite app.db）
    #[arg(
        value_name = "DB_PATH",
        conflicts_with = "file",
        required_unless_present = "file"
    )]
    pub positional_file: Option<PathBuf>,

    /// 每次查询预览的最大行数（不指定则自动根据终端窗口高度计算）
    #[arg(short = 'l', long = "limit")]
    pub limit: Option<usize>,

    /// 指定默认打开的表名（不指定则默认打开第一张表）
    #[arg(short = 't', long = "table")]
    pub table: Option<String>,

    /// 界面语言（zh 或 en，默认跟随系统 LANG 环境变量）
    #[arg(long = "lang", value_name = "LANG")]
    pub lang: Option<String>,
}

impl Args {
    /// 提取数据库路径（由 clap 保证至少存在其一）
    pub fn db_path(&self) -> PathBuf {
        self.file
            .clone()
            .or_else(|| self.positional_file.clone())
            .expect("missing db path")
    }
}
