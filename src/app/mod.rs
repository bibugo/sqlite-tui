pub mod action;
pub mod handler;
pub mod input;

pub use input::{InputMode, InputState};

use crate::i18n::{Lang, Texts};
use crate::sqlite::{Database, TableData, TableSchema};
use crate::ui;
use action::map_key_to_action;
use crossterm::event::{self, Event, KeyEvent, KeyEventKind};
use ratatui::{
    backend::CrosstermBackend,
    widgets::{ListState, TableState},
    Terminal,
};
use std::collections::HashSet;
use std::io::{self, Stdout};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Focus {
    Tables,
    ViewsIndexes,
    Data,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum SidebarTab {
    Tables,
    Views,
    Indexes,
}

pub struct App {
    pub(super) db: Database,
    pub(super) fixed_limit: Option<usize>,
    pub(super) effective_limit: usize,

    pub sidebar_tab: SidebarTab,
    pub aux_tab: SidebarTab,
    pub tables: Vec<String>,
    pub views: Vec<String>,
    pub indexes: Vec<String>,
    pub table_list_state: ListState,
    pub aux_list_state: ListState,

    pub current_data: TableData,
    pub data_table_state: TableState,
    pub current_schema: Option<TableSchema>,
    pub page: usize,
    pub col_offset: usize,
    pub visible_cols_count: usize,
    pub selected_col: usize,
    pub compact_mode: bool,
    pub hidden_cols: HashSet<String>,

    pub sort_state: Option<(String, bool)>,
    pub active_filter: String,
    pub search_query: String,
    pub(super) cached_total_rows: Option<(usize, bool)>,
    pub(super) count_tx: Sender<(u64, usize)>,
    pub(super) count_rx: Receiver<(u64, usize)>,
    pub(super) count_gen: u64,
    pub custom_sql_active: bool,

    pub focus: Focus,
    pub show_schema: bool,
    pub schema_table_state: TableState,
    pub show_col_picker: bool,
    pub col_picker_state: ListState,
    pub show_row_detail: bool,
    pub show_help: bool,
    pub help_scroll: u16,
    pub help_filter: String,
    pub help_filter_active: bool,
    pub detail_state: TableState,

    pub input: InputState,
    pub pending_key: Option<(char, Instant)>,
    pub last_key_echo: Option<String>,
    pub lang: Lang,
    pub status_message: Option<String>,
    pub status_expires_at: Option<Instant>,
    pub status_is_error: bool,
    pub should_quit: bool,
}

pub fn calc_dynamic_limit(term_height: u16) -> usize {
    term_height.saturating_sub(6).max(5) as usize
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

        let views = db.get_view_names().unwrap_or_default();
        let indexes = db.get_index_names().unwrap_or_default();
        let initial_aux_tab = if !indexes.is_empty() {
            SidebarTab::Indexes
        } else {
            SidebarTab::Views
        };
        let mut aux_list_state = ListState::default();
        let has_aux_items = match initial_aux_tab {
            SidebarTab::Indexes => !indexes.is_empty(),
            _ => !views.is_empty(),
        };
        if has_aux_items {
            aux_list_state.select(Some(0));
        }
        let (count_tx, count_rx) = mpsc::channel();
        let current_data =
            db.query_table_page(&tables[initial_index], None, None, effective_limit, 0, None)?;
        let initial_total = Some((current_data.total_rows, current_data.total_rows_exact));
        let current_schema = db.get_table_schema(&tables[initial_index]).ok();

        let mut data_table_state = TableState::default();
        if !current_data.rows.is_empty() {
            data_table_state.select(Some(0));
        }

        let mut app = Self {
            db,
            fixed_limit,
            effective_limit,
            sidebar_tab: SidebarTab::Tables,
            aux_tab: initial_aux_tab,
            tables,
            views,
            indexes,
            table_list_state,
            aux_list_state,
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
            search_query: String::new(),
            cached_total_rows: initial_total,
            count_tx,
            count_rx,
            count_gen: 0,
            custom_sql_active: false,
            focus: Focus::Tables,
            show_schema: false,
            schema_table_state: TableState::default(),
            show_col_picker: false,
            col_picker_state: ListState::default(),
            show_row_detail: false,
            show_help: false,
            help_scroll: 0,
            help_filter: String::new(),
            help_filter_active: false,
            detail_state: TableState::default(),
            input: InputState::default(),
            pending_key: None,
            last_key_echo: None,
            lang,
            status_message: None,
            status_expires_at: None,
            status_is_error: false,
            should_quit: false,
        };
        if !app.current_data.total_rows_exact {
            app.spawn_background_count();
        }
        Ok(app)
    }

    pub fn t(&self) -> &'static Texts {
        self.lang.texts()
    }

    pub(super) fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_message = Some(msg.into());
        self.status_is_error = is_error;
        let ttl = if is_error {
            Duration::from_secs(5)
        } else {
            Duration::from_millis(2500)
        };
        self.status_expires_at = Some(Instant::now() + ttl);
    }

    pub fn clear_expired_status(&mut self) {
        if let Some(expires_at) = self.status_expires_at
            && Instant::now() >= expires_at {
                self.status_message = None;
                self.status_expires_at = None;
            }
    }

    pub fn filtered_help_items(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let needle = self.help_filter.trim().to_ascii_lowercase();
        self.t()
            .help_items
            .iter()
            .copied()
            .filter(|(cat, key, desc)| {
                needle.is_empty()
                    || cat.to_ascii_lowercase().contains(&needle)
                    || key.to_ascii_lowercase().contains(&needle)
                    || desc.to_ascii_lowercase().contains(&needle)
            })
            .collect()
    }

    pub fn has_aux_panel(&self) -> bool {
        !self.views.is_empty() || !self.indexes.is_empty()
    }

    pub fn aux_items(&self) -> &[String] {
        match self.aux_tab {
            SidebarTab::Indexes => &self.indexes,
            _ => &self.views,
        }
    }

    pub fn active_object_name(&self) -> Option<&str> {
        match self.sidebar_tab {
            SidebarTab::Tables => self
                .table_list_state
                .selected()
                .and_then(|i| self.tables.get(i))
                .map(String::as_str),
            SidebarTab::Views | SidebarTab::Indexes => self
                .aux_list_state
                .selected()
                .and_then(|i| self.aux_items().get(i))
                .map(String::as_str),
        }
    }

    pub fn visible_columns(&self) -> Vec<(usize, &str)> {
        self.current_data
            .columns
            .iter()
            .enumerate()
            .filter(|(_, name)| !self.hidden_cols.contains(*name))
            .map(|(idx, name)| (idx, name.as_str()))
            .collect()
    }

    pub fn total_pages(&self) -> usize {
        if self.custom_sql_active || self.current_data.total_rows == 0 {
            1
        } else {
            self.current_data.total_rows.div_ceil(self.effective_limit)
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

    pub fn handle_key(&mut self, key: KeyEvent) {
        self.status_message = None;
        self.status_expires_at = None;
        let actions = map_key_to_action(self, key);
        for action in actions {
            self.dispatch(action);
        }
    }

    pub fn flush_expired_pending_key(&mut self) {
        if let Some((prefix, started)) = self.pending_key
            && started.elapsed() >= Duration::from_millis(350) {
                self.pending_key = None;
                if let Some(act) = action::resolve_single_pending(self, prefix) {
                    self.last_key_echo = Some(prefix.to_string());
                    self.dispatch(act);
                } else {
                    self.last_key_echo = None;
                }
            }
    }

    pub fn poll_background_count(&mut self) {
        while let Ok((token, exact_total)) = self.count_rx.try_recv() {
            if token == self.count_gen && !self.custom_sql_active {
                self.cached_total_rows = Some((exact_total, true));
                self.current_data.total_rows = exact_total;
                self.current_data.total_rows_exact = true;
            }
        }
    }

    pub fn run_loop(&mut self, terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> io::Result<()> {
        while !self.should_quit {
            self.clear_expired_status();
            self.flush_expired_pending_key();
            self.poll_background_count();
            terminal.draw(|frame| ui::render_ui(frame, self))?;

            if event::poll(Duration::from_millis(50))? {
                match event::read()? {
                    Event::Resize(_, new_height) => self.on_resize(new_height),
                    Event::Key(key) if key.kind == KeyEventKind::Press => self.handle_key(key),
                    _ => {}
                }
            }
        }
        Ok(())
    }
}
