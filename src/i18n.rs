#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    pub fn from_str_opt(s: Option<&str>) -> Self {
        // 1. 若命令行显式指定了 --lang 参数，优先按参数决定
        if let Some(val) = s {
            return match val.to_ascii_lowercase().as_str() {
                "zh" | "chinese" => Lang::Zh,
                "en" | "english" => Lang::En,
                _ => Lang::En,
            };
        }

        // 2. 未指定时，自动检测系统环境变量 LANG（如 zh_CN.UTF-8 -> 中文，否则 -> 英文）
        if let Ok(sys_lang) = std::env::var("LANG") {
            if sys_lang.to_ascii_lowercase().starts_with("zh") {
                return Lang::Zh;
            }
        }
        Lang::En
    }

    pub fn toggle(self) -> Self {
        match self {
            Lang::Zh => Lang::En,
            Lang::En => Lang::Zh,
        }
    }

    pub fn texts(self) -> &'static Texts {
        match self {
            Lang::Zh => &ZH,
            Lang::En => &EN,
        }
    }
}

/// 集中管理的界面双语文案表
pub struct Texts {
    // 面板与标题
    pub tables_title: &'static str,
    pub custom_sql_tag: &'static str,
    pub compact_tag: &'static str,
    pub total_rows_label: &'static str,
    pub rows_unit: &'static str,
    pub page_prefix: &'static str,
    pub page_suffix: &'static str,
    pub col_label: &'static str,
    pub hidden_cols_prefix: &'static str,

    // 底部输入框与状态栏
    pub prompt_filter: &'static str,
    pub prompt_sql: &'static str,
    pub hint_tables_left: &'static str,
    pub hint_data_left: &'static str,
    pub hint_global_right: &'static str,

    // 状态栏操作反馈消息
    pub msg_sql_ok: &'static str,
    pub msg_sql_err_prefix: &'static str,
    pub msg_query_err_prefix: &'static str,
    pub msg_keep_one_col: &'static str,
    pub msg_col_hidden_prefix: &'static str,
    pub msg_col_hidden_suffix: &'static str,
    pub msg_exit_sql: &'static str,
    pub msg_clear_where: &'static str,
    pub msg_clear_order: &'static str,
    pub msg_restore_cols: &'static str,
    pub msg_lang_switched: &'static str,

    // 行详情弹窗
    pub detail_title_prefix: &'static str,
    pub detail_title_suffix: &'static str,
    pub detail_right_hint: &'static str,
    pub empty_string_label: &'static str,

    // 列管理弹窗
    pub col_picker_title_prefix: &'static str,
    pub col_picker_title_suffix: &'static str,
    pub col_picker_bottom_hint: &'static str,

    // 表结构弹窗
    pub schema_title_prefix: &'static str,
    pub schema_right_hint: &'static str,
    pub schema_headers: [&'static str; 6],
    pub schema_yes: &'static str,
    pub schema_no: &'static str,
    pub schema_pk: &'static str,
    pub schema_info_title: &'static str,
    pub schema_sql_title: &'static str,
}

pub const ZH: Texts = Texts {
    tables_title: "数据表",
    custom_sql_tag: "[自定义 SQL]",
    compact_tag: " [紧凑]",
    total_rows_label: "总计",
    rows_unit: "行",
    page_prefix: "第",
    page_suffix: "页",
    col_label: "列",
    hidden_cols_prefix: "−",

    prompt_filter: " 过滤条件 WHERE (Tab 补全字段, ←/→ 移光标, 留空回车清除, Esc 取消) ",
    prompt_sql: " 自定义 SQL (Tab 补全字段, ←/→ 移光标, 回车执行, Esc 取消) ",
    hint_tables_left: " [j/k] 选表 | [Tab/Enter] 进右表 ",
    hint_data_left: " [j/k/h/l] 移动 | [n/p] 翻页 | [x/C] 隐/选列 | [c] 紧凑 | [Enter] 详情 ",
    hint_global_right: " [s] 结构 | [:] SQL | [L] EN | [q] 退出 ",

    msg_sql_ok: "自定义 SQL 执行成功",
    msg_sql_err_prefix: "SQL 错误: ",
    msg_query_err_prefix: "查询错误: ",
    msg_keep_one_col: "至少需要保留一列可见",
    msg_col_hidden_prefix: "已隐藏列 \"",
    msg_col_hidden_suffix: "\" (按 Shift+C 管理显示列)",
    msg_exit_sql: "已退出自定义 SQL 视图",
    msg_clear_where: "已清空 WHERE 过滤条件",
    msg_clear_order: "已清除 ORDER 排序",
    msg_restore_cols: "已恢复所有隐藏列",
    msg_lang_switched: "界面语言已切换为中文",

    detail_title_prefix: " 行详情 (第 ",
    detail_title_suffix: " 行) ",
    detail_right_hint: " [j/k] 滚动 | [Enter / Esc] 关闭 ",
    empty_string_label: "    (空字符串)",

    col_picker_title_prefix: " 显示列 (",
    col_picker_title_suffix: ") ",
    col_picker_bottom_hint: " [Space] 切换 | [a] 全选 | [Enter / Esc] 关闭 ",

    schema_title_prefix: " 表结构: ",
    schema_right_hint: " [j/k] 滚动 | [s / Esc] 关闭 ",
    schema_headers: ["CID", "字段名", "类型", "非空", "默认值", "主键"],
    schema_yes: "是",
    schema_no: "否",
    schema_pk: "主键",
    schema_info_title: " 字段详情 (PRAGMA table_info) ",
    schema_sql_title: " 建表语句 (SQL) ",
};

pub const EN: Texts = Texts {
    tables_title: "Tables",
    custom_sql_tag: "[Custom SQL]",
    compact_tag: " [Compact]",
    total_rows_label: "Total",
    rows_unit: "rows",
    page_prefix: "Page",
    page_suffix: "",
    col_label: "Col",
    hidden_cols_prefix: "−",

    prompt_filter: " Filter WHERE (Tab: col, ←/→: cursor, empty+Enter: clear, Esc: cancel) ",
    prompt_sql: " Custom SQL (Tab: col, ←/→: cursor, Enter: run, Esc: cancel) ",
    hint_tables_left: " [j/k] Table | [Tab/Enter] Data ",
    hint_data_left: " [j/k/h/l] Move | [n/p] Page | [x/C] Hide/Cols | [c] Compact | [Enter] Detail ",
    hint_global_right: " [s] Schema | [:] SQL | [L] 中文 | [q] Quit ",

    msg_sql_ok: "Custom SQL executed",
    msg_sql_err_prefix: "SQL Error: ",
    msg_query_err_prefix: "Query Error: ",
    msg_keep_one_col: "At least one column must remain visible",
    msg_col_hidden_prefix: "Hidden column \"",
    msg_col_hidden_suffix: "\" (press Shift+C to manage columns)",
    msg_exit_sql: "Exited Custom SQL view",
    msg_clear_where: "Cleared WHERE filter",
    msg_clear_order: "Cleared ORDER BY sort",
    msg_restore_cols: "Restored all hidden columns",
    msg_lang_switched: "Language switched to English",

    detail_title_prefix: " Row Detail (Row ",
    detail_title_suffix: ") ",
    detail_right_hint: " [j/k] Scroll | [Enter / Esc] Close ",
    empty_string_label: "    (empty string)",

    col_picker_title_prefix: " Columns (",
    col_picker_title_suffix: ") ",
    col_picker_bottom_hint: " [Space] Toggle | [a] All | [Enter / Esc] Close ",

    schema_title_prefix: " Schema: ",
    schema_right_hint: " [j/k] Scroll | [s / Esc] Close ",
    schema_headers: ["CID", "Name", "Type", "NotNull", "Default", "PK"],
    schema_yes: "YES",
    schema_no: "NO",
    schema_pk: "PK",
    schema_info_title: " Columns (PRAGMA table_info) ",
    schema_sql_title: " Create Statement (SQL) ",
};
