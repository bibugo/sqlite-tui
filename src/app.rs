use crate::i18n::{Lang, Texts};
use crate::sqlite::{quote_ident, Database, TableData, TableSchema};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};
use ratatui::widgets::{ListState, TableState};
use std::collections::HashSet;

#[derive(PartialEq)]
pub enum Focus {
    Tables,
    Data,
}

#[derive(PartialEq, Clone, Copy)]
pub enum InputMode {
    Normal,
    Filter,
    CustomSql,
}

pub struct App {
    db: Database,
    fixed_limit: Option<usize>,
    effective_limit: usize,

    // 左侧表列表状态
    pub tables: Vec<String>,
    pub table_list_state: ListState,

    // 右侧数据表状态
    pub current_data: TableData,
    pub data_table_state: TableState,
    pub current_schema: Option<TableSchema>,
    pub page: usize,
    pub col_offset: usize,
    pub visible_cols_count: usize,
    pub selected_col: usize,
    pub compact_mode: bool,
    pub hidden_cols: HashSet<String>,

    // 查询、排序与过滤状态
    pub sort_state: Option<(String, bool)>,
    pub active_filter: String,
    pub cached_total_rows: Option<usize>, // 缓存当前 (表, WHERE) 下的总行数，翻页/排序时复用
    pub custom_sql_active: bool,

    // 弹窗与焦点状态
    pub focus: Focus,
    pub show_schema: bool,
    pub schema_table_state: TableState,
    pub show_col_picker: bool,
    pub col_picker_state: ListState,
    pub show_row_detail: bool,
    pub detail_state: TableState, // 属性表格选中行状态（自带滚动与防越界）

    // 底部输入框与状态栏
    pub input_mode: InputMode,
    pub input_buffer: String,
    pub input_cursor: usize,
    pub input_pristine: bool, // 输入框刚打开且未编辑过时为 true，首按退格全清
    pub tab_comp_idx: usize,  // Tab 字段补全轮询索引
    pub tab_comp_last_len: usize,
    pub lang: Lang,
    pub status_message: Option<String>,
    pub status_expires_at: Option<Instant>,
    pub status_is_error: bool,
    pub should_quit: bool,
}

pub fn calc_dynamic_limit(term_height: u16) -> usize {
    term_height.saturating_sub(6).max(5) as usize
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

impl App {
    pub fn new(
        db: Database,
        tables: Vec<String>,
        initial_index: usize,
        fixed_limit: Option<usize>,
        initial_height: u16,
        lang: Lang,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let effective_limit = fixed_limit.unwrap_or_else(|| calc_dynamic_limit(initial_height));

        let mut table_list_state = ListState::default();
        table_list_state.select(Some(initial_index));

        let current_data =
            db.query_table_page(&tables[initial_index], None, None, effective_limit, 0, None)?;
        let initial_total = Some(current_data.total_rows);
        let current_schema = db.get_table_schema(&tables[initial_index]).ok();

        let mut data_table_state = TableState::default();
        if !current_data.rows.is_empty() {
            data_table_state.select(Some(0));
        }

        Ok(Self {
            db,
            fixed_limit,
            effective_limit,
            tables,
            table_list_state,
            current_data,
            data_table_state,
            current_schema,
            page: 0,
            col_offset: 0,
            visible_cols_count: 1,
            selected_col: 0,
            compact_mode: false,
            hidden_cols: HashSet::new(),
            sort_state: None,
            active_filter: String::new(),
            cached_total_rows: initial_total,
            custom_sql_active: false,
            focus: Focus::Tables,
            show_schema: false,
            schema_table_state: TableState::default(),
            show_col_picker: false,
            col_picker_state: ListState::default(),
            show_row_detail: false,
            detail_state: TableState::default(),
            input_mode: InputMode::Normal,
            input_buffer: String::new(),
            input_cursor: 0,
            input_pristine: false,
            tab_comp_idx: 0,
            tab_comp_last_len: 0,
            lang,
            status_message: None,
            status_expires_at: None,
            status_is_error: false,
            should_quit: false,
        })
    }

    pub fn t(&self) -> &'static Texts {
        self.lang.texts()
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_message = Some(msg.into());
        self.status_is_error = is_error;
        // 普通提示 2.5 秒后自动消失，错误提示保留 5 秒方便看清报错原因
        let ttl = if is_error {
            Duration::from_secs(5)
        } else {
            Duration::from_millis(2500)
        };
        self.status_expires_at = Some(Instant::now() + ttl);
    }

    pub fn clear_expired_status(&mut self) {
        if let Some(expires_at) = self.status_expires_at {
            if Instant::now() >= expires_at {
                self.status_message = None;
                self.status_expires_at = None;
            }
        }
    }

    // ==================== 输入框与光标编辑 ====================

    fn open_input(&mut self, mode: InputMode, initial_text: String) {
        let end_pos = initial_text.chars().count();
        self.open_input_with_cursor(mode, initial_text, end_pos);
    }

    fn open_input_with_cursor(&mut self, mode: InputMode, initial_text: String, cursor_pos: usize) {
        self.input_mode = mode;
        let max_len = initial_text.chars().count();
        self.input_cursor = cursor_pos.min(max_len);
        self.input_pristine = !initial_text.is_empty();
        self.tab_comp_idx = 0;
        self.tab_comp_last_len = 0;
        self.input_buffer = initial_text;
    }

    /// 输入框内按 Tab 键：在光标处循环插入/替换经过安全引号转义的当前表字段名
    fn autocomplete_column(&mut self) {
        let cols: Vec<String> = if let Some(schema) = &self.current_schema {
            schema.columns.iter().map(|c| c.name.clone()).collect()
        } else {
            self.current_data.columns.clone()
        };
        if cols.is_empty() {
            return;
        }

        if self.input_pristine {
            self.input_buffer.clear();
            self.input_cursor = 0;
            self.input_pristine = false;
        }

        if self.tab_comp_last_len > 0 && self.input_cursor >= self.tab_comp_last_len {
            let start_char = self.input_cursor - self.tab_comp_last_len;
            let start_byte = char_to_byte_idx(&self.input_buffer, start_char);
            let end_byte = char_to_byte_idx(&self.input_buffer, self.input_cursor);
            self.input_buffer.replace_range(start_byte..end_byte, "");
            self.input_cursor = start_char;
        }

        let col_name = &cols[self.tab_comp_idx % cols.len()];
        let inserted = quote_ident(col_name);
        let inserted_char_len = inserted.chars().count();

        let byte_idx = char_to_byte_idx(&self.input_buffer, self.input_cursor);
        self.input_buffer.insert_str(byte_idx, &inserted);
        self.input_cursor += inserted_char_len;

        self.tab_comp_last_len = inserted_char_len;
        self.tab_comp_idx = (self.tab_comp_idx + 1) % cols.len();
    }

    fn input_insert(&mut self, c: char) {
        self.input_pristine = false;
        let byte_idx = char_to_byte_idx(&self.input_buffer, self.input_cursor);
        self.input_buffer.insert(byte_idx, c);
        self.input_cursor += 1;
    }

    fn input_backspace(&mut self) {
        if self.input_pristine {
            self.input_buffer.clear();
            self.input_cursor = 0;
            self.input_pristine = false;
            return;
        }
        if self.input_cursor > 0 {
            self.input_cursor -= 1;
            let byte_idx = char_to_byte_idx(&self.input_buffer, self.input_cursor);
            self.input_buffer.remove(byte_idx);
        }
    }

    fn input_delete(&mut self) {
        if self.input_pristine {
            self.input_buffer.clear();
            self.input_cursor = 0;
            self.input_pristine = false;
            return;
        }
        let len = self.input_buffer.chars().count();
        if self.input_cursor < len {
            let byte_idx = char_to_byte_idx(&self.input_buffer, self.input_cursor);
            self.input_buffer.remove(byte_idx);
        }
    }

    // ==================== 查询、过滤与排序 ====================

    fn select_table(&mut self, index: usize) {
        self.table_list_state.select(Some(index));
        self.page = 0;
        self.col_offset = 0;
        self.selected_col = 0;
        self.sort_state = None;
        self.hidden_cols.clear();
        self.active_filter.clear();
        self.cached_total_rows = None;
        self.custom_sql_active = false;
        self.status_message = None;
        self.load_current_page();
        self.current_schema = self.db.get_table_schema(&self.tables[index]).ok();
    }

    /// 动态生成右侧当前视图对应的完整 SQL 语句
    fn current_query_sql(&self) -> String {
        let tbl = self
            .table_list_state
            .selected()
            .map(|i| self.tables[i].as_str())
            .unwrap_or("table");

        let filter = if self.active_filter.trim().is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", self.active_filter.trim())
        };

        let order = match &self.sort_state {
            Some((col, is_asc)) => {
                let dir = if *is_asc { "ASC" } else { "DESC" };
                format!(" ORDER BY {} {}", quote_ident(col), dir)
            }
            None => String::new(),
        };

        let quoted_tbl = quote_ident(tbl);
        let offset = self.page * self.effective_limit;
        if offset > 0 {
            format!(
                "SELECT * FROM {}{}{} LIMIT {} OFFSET {}",
                quoted_tbl, filter, order, self.effective_limit, offset
            )
        } else {
            format!(
                "SELECT * FROM {}{}{} LIMIT {}",
                quoted_tbl, filter, order, self.effective_limit
            )
        }
    }

    fn load_current_page(&mut self) {
        if let Some(index) = self.table_list_state.selected() {
            let offset = self.page * self.effective_limit;
            let filter_opt = if self.active_filter.is_empty() {
                None
            } else {
                Some(self.active_filter.as_str())
            };
            let order_opt = self
                .sort_state
                .as_ref()
                .map(|(col, asc)| (col.as_str(), *asc));

            match self.db.query_table_page(
                &self.tables[index],
                filter_opt,
                order_opt,
                self.effective_limit,
                offset,
                self.cached_total_rows,
            ) {
                Ok(data) => {
                    self.cached_total_rows = Some(data.total_rows);
                    self.data_table_state = TableState::default();
                    if !data.rows.is_empty() {
                        self.data_table_state.select(Some(0));
                    }
                    self.current_data = data;
                    self.clamp_col_cursor();
                    self.status_message = None;
                }
                Err(e) => {
                    self.set_status(format!("{}{}", self.t().msg_query_err_prefix, e), true);
                }
            }
        }
    }

    pub fn on_resize(&mut self, new_height: u16) {
        if self.fixed_limit.is_none() && !self.custom_sql_active {
            let new_limit = calc_dynamic_limit(new_height);
            if new_limit != self.effective_limit {
                self.effective_limit = new_limit;
                self.page = 0;
                self.load_current_page();
            }
        }
    }

    fn submit_input(&mut self) {
        let query = self.input_buffer.trim().to_string();
        match self.input_mode {
            InputMode::Filter => {
                self.active_filter = query;
                self.cached_total_rows = None;
                self.custom_sql_active = false;
                self.page = 0;
                self.col_offset = 0;
                self.selected_col = 0;
                self.load_current_page();
            }
            InputMode::CustomSql => {
                if query.is_empty() {
                    self.custom_sql_active = false;
                    self.cached_total_rows = None;
                    self.load_current_page();
                } else {
                    match self.db.execute_custom_sql(&query) {
                        Ok(data) => {
                            self.data_table_state = TableState::default();
                            if !data.rows.is_empty() {
                                self.data_table_state.select(Some(0));
                            }
                            self.current_data = data;
                            self.custom_sql_active = true;
                            self.sort_state = None;
                            self.hidden_cols.clear();
                            self.col_offset = 0;
                            self.selected_col = 0;
                            self.set_status(self.t().msg_sql_ok, false);
                        }
                        Err(e) => {
                            self.set_status(format!("{}{}", self.t().msg_sql_err_prefix, e), true);
                        }
                    }
                }
            }
            InputMode::Normal => {}
        }
        self.input_mode = InputMode::Normal;
    }

    /// 按小写 f：若有旧过滤则回填；若无过滤且在右表，自动预填 `"当前列名" LIKE '%%'` 并把光标放在 %% 中间
    fn open_smart_filter(&mut self) {
        if !self.active_filter.is_empty() {
            let init = self.active_filter.clone();
            self.open_input(InputMode::Filter, init);
            return;
        }

        if let Some((_, col_name)) = self.visible_columns().get(self.selected_col) {
            let template = format!("{} LIKE '%%'", quote_ident(col_name));
            let cursor_pos = template.chars().count().saturating_sub(2);
            self.open_input_with_cursor(InputMode::Filter, template, cursor_pos);
            return;
        }

        self.open_input(InputMode::Filter, String::new());
    }

    /// 按大写 F：按当前选中单元格值一键精确过滤（已有过滤时自动用 AND 叠加，已存在相同条件则忽略）
    fn filter_by_selected_cell(&mut self) {
        let Some(row_idx) = self.data_table_state.selected() else {
            return;
        };
        let Some(&(raw_col_idx, col_name)) = self.visible_columns().get(self.selected_col) else {
            return;
        };
        let col_name = col_name.to_string();

        let Some(cell_val) = self
            .current_data
            .rows
            .get(row_idx)
            .and_then(|r| r.get(raw_col_idx))
            .cloned()
        else {
            return;
        };

        let q_col = quote_ident(&col_name);
        let single_cond = if cell_val == "NULL" {
            format!("{} IS NULL", q_col)
        } else {
            let escaped = cell_val.replace('\'', "''");
            format!("{} = '{}'", q_col, escaped)
        };

        let trimmed = self.active_filter.trim();
        if trimmed.is_empty() {
            self.active_filter = single_cond;
        } else {
            if trimmed.contains(&single_cond) {
                return;
            }
            if trimmed.to_ascii_uppercase().contains(" OR ") {
                self.active_filter = format!("({}) AND {}", trimmed, single_cond);
            } else {
                self.active_filter = format!("{} AND {}", trimmed, single_cond);
            }
        }

        self.cached_total_rows = None;
        self.custom_sql_active = false;
        self.page = 0;
        self.col_offset = 0;
        self.load_current_page();
    }

    fn toggle_sort(&mut self) {
        if self.custom_sql_active {
            return;
        }
        let col_name = {
            let visible = self.visible_columns();
            let Some(&(_, name)) = visible.get(self.selected_col) else {
                return;
            };
            name.to_string()
        };

        self.sort_state = match &self.sort_state {
            Some((curr_col, true)) if curr_col == &col_name => Some((col_name, false)),
            Some((curr_col, false)) if curr_col == &col_name => None,
            _ => Some((col_name, true)),
        };

        self.page = 0;
        self.load_current_page();
    }

    // ==================== 列可见性管理 ====================

    /// 返回所有未被隐藏的列：(原始数据列索引, 列名)，供 app.rs 与 ui.rs 共同复用
    pub fn visible_columns(&self) -> Vec<(usize, &str)> {
        self.current_data
            .columns
            .iter()
            .enumerate()
            .filter(|(_, name)| !self.hidden_cols.contains(*name))
            .map(|(idx, name)| (idx, name.as_str()))
            .collect()
    }

    /// 隐藏或恢复列后，修正当前选中的列索引与滚动偏移防止越界
    fn clamp_col_cursor(&mut self) {
        let len = self.visible_columns().len();
        if self.selected_col >= len {
            self.selected_col = len.saturating_sub(1);
        }
        if self.col_offset > self.selected_col {
            self.col_offset = self.selected_col;
        }
    }

    fn hide_selected_col(&mut self) {
        let visible = self.visible_columns();
        if visible.len() <= 1 {
            self.set_status(self.t().msg_keep_one_col, true);
            return;
        }
        if let Some(&(_, col_name)) = visible.get(self.selected_col) {
            let name = col_name.to_string();
            self.hidden_cols.insert(name.clone());
            self.clamp_col_cursor();
            let msg = format!(
                "{}{}{}",
                self.t().msg_col_hidden_prefix,
                name,
                self.t().msg_col_hidden_suffix
            );
            self.set_status(msg, false);
        }
    }

    fn open_col_picker(&mut self) {
        if self.current_data.columns.is_empty() {
            return;
        }
        self.show_col_picker = true;
        self.col_picker_state.select(Some(0));
    }

    fn toggle_col_visibility_in_picker(&mut self) {
        let Some(idx) = self.col_picker_state.selected() else {
            return;
        };
        let Some(col_name) = self.current_data.columns.get(idx).cloned() else {
            return;
        };

        if self.hidden_cols.contains(&col_name) {
            self.hidden_cols.remove(&col_name);
        } else {
            let visible_count = self
                .current_data
                .columns
                .len()
                .saturating_sub(self.hidden_cols.len());
            if visible_count <= 1 {
                return;
            }
            self.hidden_cols.insert(col_name);
        }
        self.clamp_col_cursor();
    }

    // ==================== 翻页与光标导航 ====================

    pub fn total_pages(&self) -> usize {
        if self.custom_sql_active || self.current_data.total_rows == 0 {
            1
        } else {
            self.current_data.total_rows.div_ceil(self.effective_limit)
        }
    }

    fn next_page(&mut self) {
        if !self.custom_sql_active && self.page + 1 < self.total_pages() {
            self.page += 1;
            self.load_current_page();
        }
    }

    fn prev_page(&mut self) {
        if !self.custom_sql_active && self.page > 0 {
            self.page -= 1;
            self.load_current_page();
        }
    }

    fn scroll_col_right(&mut self) {
        let total = self.visible_columns().len();
        if self.selected_col + 1 < total {
            self.selected_col += 1;
            let visible = self.visible_cols_count.max(1);
            if self.selected_col >= self.col_offset + visible {
                self.col_offset = self.selected_col + 1 - visible;
            }
        }
    }

    fn scroll_col_left(&mut self) {
        if self.selected_col > 0 {
            self.selected_col -= 1;
            if self.selected_col < self.col_offset {
                self.col_offset = self.selected_col;
            }
        }
    }

    fn move_up(&mut self) {
        match self.focus {
            Focus::Tables => {
                if let Some(selected) = self.table_list_state.selected() {
                    if selected > 0 {
                        self.select_table(selected - 1);
                    }
                }
            }
            Focus::Data => {
                let len = self.current_data.rows.len();
                if len == 0 {
                    return;
                }
                let selected = self.data_table_state.selected().unwrap_or(0);
                if selected > 0 {
                    self.data_table_state.select(Some(selected - 1));
                } else if !self.custom_sql_active && self.page > 0 {
                    self.page -= 1;
                    self.load_current_page();
                    let new_len = self.current_data.rows.len();
                    if new_len > 0 {
                        self.data_table_state.select(Some(new_len - 1));
                    }
                }
            }
        }
    }

    fn move_down(&mut self) {
        match self.focus {
            Focus::Tables => {
                if let Some(selected) = self.table_list_state.selected() {
                    if selected + 1 < self.tables.len() {
                        self.select_table(selected + 1);
                    }
                }
            }
            Focus::Data => {
                let len = self.current_data.rows.len();
                if len == 0 {
                    return;
                }
                let selected = self.data_table_state.selected().unwrap_or(0);
                if selected + 1 < len {
                    self.data_table_state.select(Some(selected + 1));
                } else if !self.custom_sql_active && self.page + 1 < self.total_pages() {
                    self.page += 1;
                    self.load_current_page();
                }
            }
        }
    }

    // ==================== 统一键盘事件分发 ====================

    pub fn handle_key(&mut self, key: KeyEvent) {
        self.status_message = None;
        self.status_expires_at = None;

        // 1. 底部输入框模式
        if self.input_mode != InputMode::Normal {
            if key.code != KeyCode::Tab {
                self.tab_comp_last_len = 0;
            }
            match key.code {
                KeyCode::Enter => self.submit_input(),
                KeyCode::Esc => self.input_mode = InputMode::Normal,
                KeyCode::Tab => self.autocomplete_column(),
                KeyCode::Left => {
                    self.input_pristine = false;
                    self.input_cursor = self.input_cursor.saturating_sub(1);
                }
                KeyCode::Right => {
                    self.input_pristine = false;
                    let max_len = self.input_buffer.chars().count();
                    if self.input_cursor < max_len {
                        self.input_cursor += 1;
                    }
                }
                KeyCode::Home => {
                    self.input_pristine = false;
                    self.input_cursor = 0;
                }
                KeyCode::End => {
                    self.input_pristine = false;
                    self.input_cursor = self.input_buffer.chars().count();
                }
                KeyCode::Backspace => self.input_backspace(),
                KeyCode::Delete => self.input_delete(),
                KeyCode::Char(c) => self.input_insert(c),
                _ => {}
            }
            return;
        }

        // 2. 行详情查看器浮窗（Property 属性表格逐字段上下移动）
        if self.show_row_detail {
            let total = self.current_data.columns.len();
            match key.code {
                KeyCode::Esc | KeyCode::Enter => self.show_row_detail = false,
                KeyCode::Down | KeyCode::Char('j') if total > 0 => {
                    let cur = self.detail_state.selected().unwrap_or(0);
                    if cur + 1 < total {
                        self.detail_state.select(Some(cur + 1));
                    }
                }
                KeyCode::Up | KeyCode::Char('k') if total > 0 => {
                    let cur = self.detail_state.selected().unwrap_or(0);
                    if cur > 0 {
                        self.detail_state.select(Some(cur - 1));
                    }
                }
                _ => {}
            }
            return;
        }

        // 3. 列显示管理器浮窗
        if self.show_col_picker {
            let total = self.current_data.columns.len();
            match key.code {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('C') => {
                    self.show_col_picker = false;
                }
                KeyCode::Up | KeyCode::Char('k') if total > 0 => {
                    let cur = self.col_picker_state.selected().unwrap_or(0);
                    if cur > 0 {
                        self.col_picker_state.select(Some(cur - 1));
                    }
                }
                KeyCode::Down | KeyCode::Char('j') if total > 0 => {
                    let cur = self.col_picker_state.selected().unwrap_or(0);
                    if cur + 1 < total {
                        self.col_picker_state.select(Some(cur + 1));
                    }
                }
                KeyCode::Char(' ') => self.toggle_col_visibility_in_picker(),
                KeyCode::Char('a') => self.hidden_cols.clear(),
                _ => {}
            }
            return;
        }

        // 4. Schema 表结构浮窗（支持 j/k 上下滚动字段列表）
        if self.show_schema {
            let total = self
                .current_schema
                .as_ref()
                .map(|s| s.columns.len())
                .unwrap_or(0);
            match key.code {
                KeyCode::Char('s') | KeyCode::Esc => self.show_schema = false,
                KeyCode::Up | KeyCode::Char('k') if total > 0 => {
                    let cur = self.schema_table_state.selected().unwrap_or(0);
                    if cur > 0 {
                        self.schema_table_state.select(Some(cur - 1));
                    }
                }
                KeyCode::Down | KeyCode::Char('j') if total > 0 => {
                    let cur = self.schema_table_state.selected().unwrap_or(0);
                    if cur + 1 < total {
                        self.schema_table_state.select(Some(cur + 1));
                    }
                }
                _ => {}
            }
            return;
        }

        // 5. 常规浏览模式（按全局 -> 左侧面板 -> 右侧面板路由）
        match key.code {
            // --- 全局快捷键 ---
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('L') => {
                self.lang = self.lang.toggle();
                self.set_status(self.t().msg_lang_switched, false);
            }
            KeyCode::Char('s') => {
                self.show_schema = true;
                let has_cols = self
                    .current_schema
                    .as_ref()
                    .map(|s| !s.columns.is_empty())
                    .unwrap_or(false);
                self.schema_table_state.select(if has_cols { Some(0) } else { None });
            }
            KeyCode::Tab => {
                self.focus = match self.focus {
                    Focus::Tables => Focus::Data,
                    Focus::Data => Focus::Tables,
                };
            }
            KeyCode::Char(':') | KeyCode::Char('/') => {
                let init = if self.custom_sql_active {
                    self.input_buffer.clone()
                } else {
                    self.current_query_sql()
                };
                self.open_input(InputMode::CustomSql, init);
            }

            // --- 左侧表名列表专属操作 ---
            _ if self.focus == Focus::Tables => match key.code {
                KeyCode::Up | KeyCode::Char('k') => self.move_up(),
                KeyCode::Down | KeyCode::Char('j') => self.move_down(),
                KeyCode::Enter => self.focus = Focus::Data,
                _ => {}
            },

            // --- 右侧数据表格专属操作 ---
            _ if self.focus == Focus::Data => match key.code {
                KeyCode::Up | KeyCode::Char('k') => self.move_up(),
                KeyCode::Down | KeyCode::Char('j') => self.move_down(),
                KeyCode::Left | KeyCode::Char('h') => self.scroll_col_left(),
                KeyCode::Right | KeyCode::Char('l') => self.scroll_col_right(),
                KeyCode::Char('n') | KeyCode::PageDown => self.next_page(),
                KeyCode::Char('p') | KeyCode::PageUp => self.prev_page(),
                KeyCode::Char('o') => self.toggle_sort(),
                KeyCode::Char('c') => self.compact_mode = !self.compact_mode,
                KeyCode::Char('x') => self.hide_selected_col(),
                KeyCode::Char('C') => self.open_col_picker(),
                KeyCode::Char('f') => self.open_smart_filter(),
                KeyCode::Char('F') => self.filter_by_selected_cell(),
                KeyCode::Esc => {
                    if self.custom_sql_active {
                        self.custom_sql_active = false;
                        self.cached_total_rows = None;
                        self.page = 0;
                        self.col_offset = 0;
                        self.load_current_page();
                        self.set_status(self.t().msg_exit_sql, false);
                    } else if !self.active_filter.is_empty() {
                        self.active_filter.clear();
                        self.cached_total_rows = None;
                        self.page = 0;
                        self.col_offset = 0;
                        self.load_current_page();
                        self.set_status(self.t().msg_clear_where, false);
                    } else if self.sort_state.is_some() {
                        self.sort_state = None;
                        self.page = 0;
                        self.load_current_page();
                        self.set_status(self.t().msg_clear_order, false);
                    } else if !self.hidden_cols.is_empty() {
                        self.hidden_cols.clear();
                        self.clamp_col_cursor();
                        self.set_status(self.t().msg_restore_cols, false);
                    } else {
                        self.focus = Focus::Tables;
                    }
                }
                KeyCode::Enter if !self.current_data.rows.is_empty() => {
                    self.detail_state.select(Some(0));
                    self.show_row_detail = true;
                }
                _ => {}
            },

            _ => {}
        }
    }
}
