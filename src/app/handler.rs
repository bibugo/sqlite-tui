use super::action::Action;
use super::input::InputMode;
use super::{App, Focus, SidebarTab};
use crate::sqlite::TableData;
use crate::clipboard::copy_to_clipboard;
use crate::sqlite::quote_ident;
use ratatui::widgets::TableState;

impl App {
    pub fn dispatch(&mut self, action: Action) {
        match action {
            Action::Noop => {}
            Action::Quit => self.should_quit = true,
            Action::ToggleLang => {
                self.lang = self.lang.toggle();
                self.set_status(self.t().msg_lang_switched, false);
            }
            Action::SidebarCycleNext => self.cycle_sidebar_left(true),
            Action::SidebarCyclePrev => self.cycle_sidebar_left(false),
            Action::ToggleAuxTab => {
                if !self.views.is_empty() && !self.indexes.is_empty() {
                    let next_tab = if self.aux_tab == SidebarTab::Views {
                        SidebarTab::Indexes
                    } else {
                        SidebarTab::Views
                    };
                    self.activate_aux_tab(next_tab);
                }
            }
            Action::ToggleFocus => {
                match self.focus {
                    Focus::Tables => {
                        if self.has_aux_panel() {
                            self.focus = Focus::ViewsIndexes;
                            self.activate_aux_tab(self.aux_tab);
                        } else {
                            self.focus = Focus::Data;
                        }
                    }
                    Focus::ViewsIndexes => {
                        self.focus = Focus::Data;
                    }
                    Focus::Data => {
                        self.focus = Focus::Tables;
                        if self.sidebar_tab != SidebarTab::Tables && !self.tables.is_empty() {
                            let idx = self.table_list_state.selected().unwrap_or(0).min(self.tables.len() - 1);
                            self.select_table(idx);
                        }
                    }
                }
            }
            Action::FocusPrev => {
                match self.focus {
                    Focus::Tables => {
                        self.focus = Focus::Data;
                    }
                    Focus::ViewsIndexes => {
                        self.focus = Focus::Tables;
                        if self.sidebar_tab != SidebarTab::Tables && !self.tables.is_empty() {
                            let idx = self.table_list_state.selected().unwrap_or(0).min(self.tables.len() - 1);
                            self.select_table(idx);
                        }
                    }
                    Focus::Data => {
                        if self.has_aux_panel() {
                            self.focus = Focus::ViewsIndexes;
                            self.activate_aux_tab(self.aux_tab);
                        } else {
                            self.focus = Focus::Tables;
                        }
                    }
                }
            }
            Action::OpenHelp => {
                self.show_help = true;
                self.help_filter.clear();
                self.help_filter_active = false;
                self.help_scroll = 0;
            }
            Action::HelpFilterStart => {
                self.help_filter_active = true;
            }
            Action::HelpFilterChar(c) => {
                self.help_filter.push(c);
                self.help_scroll = 0;
            }
            Action::HelpFilterBackspace => {
                self.help_filter.pop();
                self.help_scroll = 0;
            }
            Action::HelpFilterEnd => {
                self.help_filter_active = false;
            }
            Action::HelpJumpTop => {
                self.help_scroll = 0;
            }
            Action::HelpJumpBottom => {
                let len = self.filtered_help_items().len() as u16;
                self.help_scroll = len.saturating_sub(1);
            }
            Action::OpenSchema => {
                self.show_schema = true;
                let has_cols = self
                    .current_schema
                    .as_ref()
                    .map(|s| !s.columns.is_empty())
                    .unwrap_or(false);
                self.schema_table_state
                    .select(if has_cols { Some(0) } else { None });
            }
            Action::OpenSearch => {
                let init = self.search_query.clone();
                self.input.open(InputMode::Search, init);
            }
            Action::SearchNext => self.jump_search_match(true),
            Action::SearchPrev => self.jump_search_match(false),
            Action::OpenCustomSql => {
                let init = if self.custom_sql_active {
                    self.input.buffer.clone()
                } else {
                    self.current_query_sql()
                };
                self.input.open(InputMode::CustomSql, init);
            }
            Action::Escape => self.handle_escape(),
            Action::MoveUp => self.move_up(),
            Action::MoveDown => self.move_down(),
            Action::MoveLeft => self.scroll_col_left(),
            Action::MoveRight => self.scroll_col_right(),
            Action::JumpTop => self.jump_top(),
            Action::JumpBottom => self.jump_bottom(),
            Action::JumpColStart => {
                self.selected_col = 0;
                self.col_offset = 0;
            }
            Action::JumpColEnd => {
                let len = self.visible_columns().len();
                if len > 0 {
                    self.selected_col = len - 1;
                    let visible = self.visible_cols_count.max(1);
                    if self.selected_col >= self.col_offset + visible {
                        self.col_offset = self.selected_col + 1 - visible;
                    }
                }
            }
            Action::ViewportLeft => {
                let step = self.visible_cols_count.max(1);
                self.col_offset = self.col_offset.saturating_sub(step);
                self.selected_col = self.col_offset;
            }
            Action::ViewportRight => {
                let total = self.visible_columns().len();
                let step = self.visible_cols_count.max(1);
                if total > 0 {
                    if self.col_offset + step >= total {
                        // 最后一列已在当前视口内，仅将光标移至最后一列，不再把视口推空
                        self.selected_col = total - 1;
                    } else {
                        let max_offset = total.saturating_sub(step);
                        self.col_offset = (self.col_offset + step).min(max_offset);
                        self.selected_col = self.col_offset;
                    }
                }
            }
            Action::NextPage => self.next_page(),
            Action::PrevPage => self.prev_page(),
            Action::OpenJumpPage => {
                if !self.custom_sql_active && self.sidebar_tab != SidebarTab::Indexes {
                    self.input.open(InputMode::JumpPage, String::new());
                }
            }
            Action::FocusDataPanel => self.focus = Focus::Data,
            Action::ToggleSort => self.toggle_sort(),
            Action::ToggleCompactMode => self.compact_mode = !self.compact_mode,
            Action::HideSelectedCol => self.hide_selected_col(),
            Action::OpenColPicker => self.open_col_picker(),
            Action::OpenSmartFilter => self.open_smart_filter(),
            Action::FilterBySelectedCell => self.filter_by_selected_cell(),
            Action::YankCell => self.yank_cell(),
            Action::YankRowJson => self.yank_row_json(),
            Action::OpenExport => {
                if !self.current_data.columns.is_empty() {
                    let base = self.active_object_name().unwrap_or("export");
                    let default_file = format!("{}.csv", base);
                    let cursor_pos = base.chars().count();
                    self.input.open_with_cursor(InputMode::Export, default_file, cursor_pos);
                }
            }
            Action::OpenRowDetail => {
                if !self.current_data.rows.is_empty() {
                    self.detail_state.select(Some(0));
                    self.show_row_detail = true;
                }
            }
            Action::PopupClose => {
                self.show_row_detail = false;
                self.show_col_picker = false;
                self.show_schema = false;
                self.show_help = false;
                self.help_filter.clear();
                self.help_filter_active = false;
            }
            Action::PopupUp => self.move_popup_selection(-1),
            Action::PopupDown => self.move_popup_selection(1),
            Action::ColPickerToggle => self.toggle_col_visibility_in_picker(),
            Action::ColPickerShowAll => self.hidden_cols.clear(),
            Action::InputSubmit => self.submit_input(),
            Action::InputCancel => self.input.close(),
            Action::InputTabComplete => {
                let cols: Vec<String> = if let Some(schema) = &self.current_schema {
                    schema.columns.iter().map(|c| c.name.clone()).collect()
                } else {
                    self.current_data.columns.clone()
                };
                self.input.autocomplete_column(&cols);
            }
            Action::InputLeft => self.input.move_left(),
            Action::InputRight => self.input.move_right(),
            Action::InputHome => self.input.move_home(),
            Action::InputEnd => self.input.move_end(),
            Action::InputHistoryPrev => self.input.history_prev(),
            Action::InputHistoryNext => self.input.history_next(),
            Action::InputBackspace => self.input.backspace(),
            Action::InputDelete => self.input.delete(),
            Action::InputChar(c) => self.input.insert(c),
        }
    }

    fn handle_escape(&mut self) {
        if !self.search_query.is_empty() {
            self.search_query.clear();
        } else if self.custom_sql_active {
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
            self.focus = match self.sidebar_tab {
                SidebarTab::Tables => Focus::Tables,
                SidebarTab::Views | SidebarTab::Indexes => Focus::ViewsIndexes,
            };
        }
    }

    fn move_popup_selection(&mut self, delta: isize) {
        if self.show_help {
            let max_scroll = (self.filtered_help_items().len() as u16).saturating_sub(1);
            if delta < 0 {
                self.help_scroll = self.help_scroll.saturating_sub(1);
            } else if delta > 0 && self.help_scroll < max_scroll {
                self.help_scroll += 1;
            }
            return;
        }
        if self.show_col_picker {
            let total = self.current_data.columns.len();
            if total == 0 {
                return;
            }
            let cur = self.col_picker_state.selected().unwrap_or(0);
            if delta < 0 && cur > 0 {
                self.col_picker_state.select(Some(cur - 1));
            } else if delta > 0 && cur + 1 < total {
                self.col_picker_state.select(Some(cur + 1));
            }
            return;
        }

        let (state, total) = if self.show_row_detail {
            (&mut self.detail_state, self.current_data.columns.len())

        } else if self.show_schema {
            let len = self
                .current_schema
                .as_ref()
                .map(|s| s.columns.len())
                .unwrap_or(0);
            (&mut self.schema_table_state, len)
        } else {
            return;
        };
        if total == 0 {
            return;
        }
        let cur = state.selected().unwrap_or(0);
        if delta < 0 && cur > 0 {
            state.select(Some(cur - 1));
        } else if delta > 0 && cur + 1 < total {
            state.select(Some(cur + 1));
        }
    }

    fn cycle_sidebar_left(&mut self, forward: bool) {
        let mut ring = Vec::new();
        if !self.tables.is_empty() {
            ring.push(SidebarTab::Tables);
        }
        if !self.indexes.is_empty() {
            ring.push(SidebarTab::Indexes);
        }
        if !self.views.is_empty() {
            ring.push(SidebarTab::Views);
        }
        if ring.len() <= 1 {
            return;
        }
        let cur_tab = match self.focus {
            Focus::Tables => SidebarTab::Tables,
            Focus::ViewsIndexes => self.aux_tab,
            Focus::Data => return,
        };
        let pos = ring.iter().position(|&t| t == cur_tab).unwrap_or(0);
        let next_pos = if forward {
            (pos + 1) % ring.len()
        } else {
            (pos + ring.len() - 1) % ring.len()
        };
        match ring[next_pos] {
            SidebarTab::Tables => {
                self.focus = Focus::Tables;
                let idx = self.table_list_state.selected().unwrap_or(0).min(self.tables.len() - 1);
                self.select_table(idx);
            }
            aux @ (SidebarTab::Indexes | SidebarTab::Views) => {
                self.focus = Focus::ViewsIndexes;
                self.activate_aux_tab(aux);
            }
        }
    }

    fn activate_aux_tab(&mut self, tab: SidebarTab) {
        self.aux_tab = tab;
        self.sidebar_tab = tab;
        if self.aux_items().is_empty() {
            self.aux_list_state.select(None);
            self.current_data = TableData {
                columns: Vec::new(),
                rows: Vec::new(),
                total_rows: 0,
                total_rows_exact: true,
            };
            self.current_schema = None;
            self.active_filter.clear();
            self.sort_state = None;
            self.custom_sql_active = false;
        } else {
            let idx = self.aux_list_state.selected().unwrap_or(0);
            self.select_aux_item(idx.min(self.aux_items().len() - 1));
        }
    }

    fn jump_top(&mut self) {
        match self.focus {
            Focus::Tables => {
                if !self.tables.is_empty() && self.table_list_state.selected() != Some(0) {
                    self.select_table(0);
                }
            }
            Focus::ViewsIndexes => {
                if !self.aux_items().is_empty() && self.aux_list_state.selected() != Some(0) {
                    self.select_aux_item(0);
                }
            }
            Focus::Data => {
                if !self.current_data.rows.is_empty() {
                    self.data_table_state.select(Some(0));
                }
            }
        }
    }

    fn jump_bottom(&mut self) {
        match self.focus {
            Focus::Tables => {
                if !self.tables.is_empty() {
                    let last = self.tables.len() - 1;
                    if self.table_list_state.selected() != Some(last) {
                        self.select_table(last);
                    }
                }
            }
            Focus::ViewsIndexes => {
                let len = self.aux_items().len();
                if len > 0 {
                    let last = len - 1;
                    if self.aux_list_state.selected() != Some(last) {
                        self.select_aux_item(last);
                    }
                }
            }
            Focus::Data => {
                let len = self.current_data.rows.len();
                if len > 0 {
                    self.data_table_state.select(Some(len - 1));
                }
            }
        }
    }

    pub(super) fn select_table(&mut self, index: usize) {
        let Some(item_name) = self.tables.get(index).cloned() else { return };
        self.sidebar_tab = SidebarTab::Tables;
        self.table_list_state.select(Some(index));
        self.reset_and_load_object(&item_name);
    }

    pub(super) fn select_aux_item(&mut self, index: usize) {
        let Some(item_name) = self.aux_items().get(index).cloned() else { return };
        self.sidebar_tab = self.aux_tab;
        self.aux_list_state.select(Some(index));
        self.reset_and_load_object(&item_name);
    }

    fn reset_and_load_object(&mut self, item_name: &str) {
        self.page = 0;
        self.col_offset = 0;
        self.selected_col = 0;
        self.sort_state = None;
        self.hidden_cols.clear();
        self.active_filter.clear();
        self.search_query.clear();
        self.cached_total_rows = None;
        self.custom_sql_active = false;
        self.status_message = None;
        self.load_current_page();
        self.current_schema = if self.sidebar_tab == SidebarTab::Indexes {
            None
        } else {
            self.db.get_table_schema(item_name).ok()
        };
    }

    fn current_query_sql(&self) -> String {
        let tbl = self.active_object_name().unwrap_or("table");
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

    pub(super) fn spawn_background_count(&mut self) {
        let Some(tbl) = self.active_object_name().map(str::to_string) else {
            return;
        };
        self.count_gen = self.count_gen.wrapping_add(1);
        let token = self.count_gen;
        let path = self.db.path().to_path_buf();
        let filter = if self.active_filter.trim().is_empty() {
            None
        } else {
            Some(self.active_filter.clone())
        };
        let tx = self.count_tx.clone();

        std::thread::spawn(move || {
            if let Ok(exact) = crate::sqlite::Database::count_exact_on_path(
                &path,
                &tbl,
                filter.as_deref(),
            ) {
                let _ = tx.send((token, exact));
            }
        });
    }

    pub(super) fn load_current_page(&mut self) {
        let Some(item_name) = self.active_object_name().map(str::to_string) else { return };
        if self.sidebar_tab == SidebarTab::Indexes {
            match self.db.get_index_info_table(&item_name) {
                Ok(data) => {
                    self.cached_total_rows = Some((data.total_rows, true));
                    self.data_table_state = TableState::default();
                    if !data.rows.is_empty() {
                        self.data_table_state.select(Some(0));
                    }
                    self.current_data = data;
                    self.clamp_col_cursor();
                }
                Err(e) => {
                    self.set_status(format!("{}{}", self.t().msg_query_err_prefix, e), true);
                }
            }
            return;
        }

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
            &item_name,
            filter_opt,
            order_opt,
            self.effective_limit,
            offset,
            self.cached_total_rows,
        ) {
            Ok(data) => {
                let was_uncounted = self.cached_total_rows.is_none();
                let need_bg = was_uncounted && !data.total_rows_exact;
                self.cached_total_rows = Some((data.total_rows, data.total_rows_exact));
                self.data_table_state = TableState::default();
                if !data.rows.is_empty() {
                    self.data_table_state.select(Some(0));
                }
                self.current_data = data;
                self.clamp_col_cursor();
                self.status_message = None;
                if need_bg {
                    self.spawn_background_count();
                }
            }
            Err(e) => {
                self.set_status(format!("{}{}", self.t().msg_query_err_prefix, e), true);
            }
        }
    }

    fn submit_input(&mut self) {
        let query = self.input.buffer.trim().to_string();
        self.input.record_history(&query);
        match self.input.mode {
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
                let clean_cmd = query.trim();
                if let Some(rest) = clean_cmd.strip_prefix(".export") {
                    self.export_to_path(rest.trim());
                } else if query.is_empty() {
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
            InputMode::Search => {
                self.search_query = query;
                if !self.search_query.is_empty() {
                    self.jump_search_match(true);
                }
            }
            InputMode::JumpPage => self.jump_to_page_str(&query),
            InputMode::Export => self.export_to_path(&query),
            InputMode::Normal => {}
        }
        self.input.close();
    }

    fn open_smart_filter(&mut self) {
        if !self.active_filter.is_empty() {
            let init = self.active_filter.clone();
            self.input.open(InputMode::Filter, init);
            return;
        }
        if let Some((_, col_name)) = self.visible_columns().get(self.selected_col) {
            let template = format!("{} LIKE '%%'", quote_ident(col_name));
            let cursor_pos = template.chars().count().saturating_sub(2);
            self.input
                .open_with_cursor(InputMode::Filter, template, cursor_pos);
            return;
        }
        self.input.open(InputMode::Filter, String::new());
    }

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

    pub(super) fn clamp_col_cursor(&mut self) {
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


    fn jump_to_page_str(&mut self, raw: &str) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        let Ok(target_1based) = trimmed.parse::<usize>() else {
            self.set_status(self.t().msg_invalid_page, true);
            return;
        };
        if target_1based == 0 {
            self.set_status(self.t().msg_invalid_page, true);
            return;
        }
        if self.current_data.total_rows_exact {
            let max_p = self.total_pages().max(1);
            if target_1based > max_p {
                self.set_status(format!("{}{}", self.t().msg_page_out_of_range, max_p), true);
                return;
            }
        }
        let prev_page = self.page;
        self.page = target_1based - 1;
        self.load_current_page();
        if self.page > 0 && self.current_data.rows.is_empty() {
            self.page = prev_page;
            self.load_current_page();
            self.set_status(self.t().msg_invalid_page, true);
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
                if let Some(selected) = self.table_list_state.selected()
                    && selected > 0 {
                        self.select_table(selected - 1);
                    }
            }
            Focus::ViewsIndexes => {
                if let Some(selected) = self.aux_list_state.selected()
                    && selected > 0 {
                        self.select_aux_item(selected - 1);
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
                if let Some(selected) = self.table_list_state.selected()
                    && selected + 1 < self.tables.len() {
                        self.select_table(selected + 1);
                    }
            }
            Focus::ViewsIndexes => {
                if let Some(selected) = self.aux_list_state.selected()
                    && selected + 1 < self.aux_items().len() {
                        self.select_aux_item(selected + 1);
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

    fn yank_cell(&mut self) {
        let text_opt: Option<String> = if self.show_row_detail {
            let row_idx = self.data_table_state.selected().unwrap_or(0);
            let field_idx = self.detail_state.selected().unwrap_or(0);
            self.current_data
                .rows
                .get(row_idx)
                .and_then(|r| r.get(field_idx))
                .cloned()
        } else if matches!(self.focus, Focus::Tables | Focus::ViewsIndexes) {
            self.active_object_name().map(str::to_string)
        } else {
            let row_idx = self.data_table_state.selected();
            let raw_col_idx = self.visible_columns().get(self.selected_col).map(|&(idx, _)| idx);
            match (row_idx, raw_col_idx) {
                (Some(r), Some(c)) => self
                    .current_data
                    .rows
                    .get(r)
                    .and_then(|row| row.get(c))
                    .cloned(),
                _ => None,
            }
        };

        let Some(text) = text_opt else { return };
        let char_len = text.chars().count();
        match copy_to_clipboard(&text) {
            Ok(()) => {
                self.set_status(format!("{} ({} chars)", self.t().msg_copied_cell, char_len), false);
            }
            Err(e) => {
                self.set_status(format!("{}{}", self.t().msg_copy_err_prefix, e), true);
            }
        }
    }

    fn yank_row_json(&mut self) {
        let Some(row_idx) = self.data_table_state.selected() else {
            return;
        };
        let Some(row) = self.current_data.rows.get(row_idx) else {
            return;
        };

        let mut pairs = Vec::with_capacity(self.current_data.columns.len());
        for (col, val) in self.current_data.columns.iter().zip(row.iter()) {
            let k_json = escape_json_str(col);
            let v_json = format_json_scalar(val);
            pairs.push(format!("  {}: {}", k_json, v_json));
        }

        let json_str = format!("{{\n{}\n}}", pairs.join(",\n"));
        match copy_to_clipboard(&json_str) {
            Ok(()) => {
                self.set_status(self.t().msg_copied_row, false);
            }
            Err(e) => {
                self.set_status(format!("{}{}", self.t().msg_copy_err_prefix, e), true);
            }
        }
    }

    fn jump_search_match(&mut self, forward: bool) {
        let needle = self.search_query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return;
        }
        let visible = self.visible_columns();
        let row_cnt = self.current_data.rows.len();
        let col_cnt = visible.len();
        if row_cnt == 0 || col_cnt == 0 {
            return;
        }

        let start_r = self.data_table_state.selected().unwrap_or(0);
        let start_c = self.selected_col.min(col_cnt - 1);
        let total = row_cnt * col_cnt;
        let start_flat = start_r * col_cnt + start_c;

        for step in 1..=total {
            let flat = if forward {
                (start_flat + step) % total
            } else {
                (start_flat + total - (step % total)) % total
            };
            let r = flat / col_cnt;
            let c = flat % col_cnt;
            let raw_c = visible[c].0;
            if let Some(val) = self.current_data.rows.get(r).and_then(|row| row.get(raw_c))
                && val.to_ascii_lowercase().contains(&needle) {
                    self.data_table_state.select(Some(r));
                    self.selected_col = c;
                    let vis_w = self.visible_cols_count.max(1);
                    if c < self.col_offset {
                        self.col_offset = c;
                    } else if c >= self.col_offset + vis_w {
                        self.col_offset = c + 1 - vis_w;
                    }
                    return;
                }
        }
        self.set_status(self.t().msg_search_not_found, true);
    }


    fn export_to_path(&mut self, raw_arg: &str) {
        let trimmed = raw_arg.trim();
        let default_base = self.active_object_name().unwrap_or("export");
        let raw_path = if trimmed.is_empty() {
            format!("{}.csv", default_base)
        } else {
            trimmed.to_string()
        };

        let lower = raw_path.to_ascii_lowercase();
        let is_json = if lower.ends_with(".json") {
            true
        } else if lower.ends_with(".csv") {
            false
        } else {
            self.set_status(self.t().msg_export_usage, true);
            return;
        };

        let out_path = expand_tilde_path(&raw_path);
        let data_res = if self.custom_sql_active || self.sidebar_tab == SidebarTab::Indexes {
            Ok(TableData {
                columns: self.current_data.columns.clone(),
                rows: self.current_data.rows.clone(),
                total_rows: self.current_data.rows.len(),
                total_rows_exact: true,
            })
        } else if let Some(tbl) = self.active_object_name().map(str::to_string) {
            let filter_opt = if self.active_filter.is_empty() {
                None
            } else {
                Some(self.active_filter.as_str())
            };
            let order_opt = self
                .sort_state
                .as_ref()
                .map(|(col, asc)| (col.as_str(), *asc));
            self.db.query_all_for_export(&tbl, filter_opt, order_opt)
        } else {
            return;
        };

        match data_res {
            Ok(data) => {
                let content = if is_json {
                    format_as_json_array(&data.columns, &data.rows)
                } else {
                    format_as_csv(&data.columns, &data.rows)
                };
                match std::fs::write(&out_path, content) {
                    Ok(()) => self.set_status(
                        format!("{}{} ({} rows)", self.t().msg_export_ok_prefix, out_path, data.rows.len()),
                        false,
                    ),
                    Err(e) => self.set_status(format!("{}{}", self.t().msg_export_err_prefix, e), true),
                }
            }
            Err(e) => self.set_status(format!("{}{}", self.t().msg_query_err_prefix, e), true),
        }
    }
}

fn format_as_csv(columns: &[String], rows: &[Vec<String>]) -> String {
    let escape_csv = |field: &str| -> String {
        if field.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", field.replace('"', "\"\""))
        } else {
            field.to_string()
        }
    };
    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(columns.iter().map(|c| escape_csv(c)).collect::<Vec<_>>().join(","));
    for row in rows {
        lines.push(row.iter().map(|v| escape_csv(v)).collect::<Vec<_>>().join(","));
    }
    lines.join("\n")
}

fn format_as_json_array(columns: &[String], rows: &[Vec<String>]) -> String {
    let mut objs = Vec::with_capacity(rows.len());
    for row in rows {
        let mut pairs = Vec::with_capacity(columns.len());
        for (col, val) in columns.iter().zip(row.iter()) {
            let k_json = escape_json_str(col);
            let v_json = format_json_scalar(val);
            pairs.push(format!("    {}: {}", k_json, v_json));
        }
        objs.push(format!("  {{\n{}\n  }}", pairs.join(",\n")));
    }
    format!("[\n{}\n]", objs.join(",\n"))
}

fn format_json_scalar(val: &str) -> String {
    if val == "NULL" {
        String::from("null")
    } else if val == "true"
        || val == "false"
        || val.parse::<i64>().is_ok()
        || val.parse::<f64>().is_ok()
    {
        val.to_string()
    } else {
        escape_json_str(val)
    }
}

fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn expand_tilde_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{}/{}", home.trim_end_matches('/'), rest);
        }
    } else if path == "~"
        && let Ok(home) = std::env::var("HOME") {
            return home;
        }
    path.to_string()
}
