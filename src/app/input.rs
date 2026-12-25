use crate::sqlite::quote_ident;

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum InputMode {
    Normal,
    Filter,
    CustomSql,
    Search,
    JumpPage,
    Export,
}

pub struct InputState {
    pub mode: InputMode,
    pub buffer: String,
    pub cursor: usize,
    pub pristine: bool,
    pub tab_comp_idx: usize,
    pub tab_comp_last_len: usize,
    filter_history: Vec<String>,
    sql_history: Vec<String>,
    history_idx: Option<usize>,
    draft_buffer: String,
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            mode: InputMode::Normal,
            buffer: String::new(),
            cursor: 0,
            pristine: false,
            tab_comp_idx: 0,
            tab_comp_last_len: 0,
            filter_history: Vec::new(),
            sql_history: Vec::new(),
            history_idx: None,
            draft_buffer: String::new(),
        }
    }
}

impl InputState {
    pub fn open(&mut self, mode: InputMode, initial_text: String) {
        let end_pos = initial_text.chars().count();
        self.open_with_cursor(mode, initial_text, end_pos);
    }

    pub fn open_with_cursor(&mut self, mode: InputMode, initial_text: String, cursor_pos: usize) {
        self.mode = mode;
        let max_len = initial_text.chars().count();
        self.cursor = cursor_pos.min(max_len);
        self.pristine = !initial_text.is_empty();
        self.tab_comp_idx = 0;
        self.tab_comp_last_len = 0;
        self.history_idx = None;
        self.draft_buffer = initial_text.clone();
        self.buffer = initial_text;
    }

    pub fn close(&mut self) {
        self.mode = InputMode::Normal;
        self.history_idx = None;
    }

    fn active_history(&self) -> Option<&Vec<String>> {
        match self.mode {
            InputMode::Filter => Some(&self.filter_history),
            InputMode::CustomSql => Some(&self.sql_history),
            _ => None,
        }
    }

    fn active_history_mut(&mut self) -> Option<&mut Vec<String>> {
        match self.mode {
            InputMode::Filter => Some(&mut self.filter_history),
            InputMode::CustomSql => Some(&mut self.sql_history),
            _ => None,
        }
    }

    pub fn record_history(&mut self, entry: &str) {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            return;
        }
        let Some(list) = self.active_history_mut() else {
            return;
        };
        if list.last().map(|s| s.as_str()) != Some(trimmed) {
            list.push(trimmed.to_string());
            if list.len() > 50 {
                list.remove(0);
            }
        }
    }

    pub fn history_prev(&mut self) {
        let Some((len, prev_item_if_first)) = self.active_history().map(|l| (l.len(), l.last().cloned())) else {
            return;
        };
        if len == 0 {
            return;
        }
        let (next_idx, next_val) = match self.history_idx {
            None => {
                self.draft_buffer = self.buffer.clone();
                (len - 1, prev_item_if_first.unwrap_or_default())
            }
            Some(0) => (0, self.active_history().unwrap()[0].clone()),
            Some(i) => (i - 1, self.active_history().unwrap()[i - 1].clone()),
        };
        self.history_idx = Some(next_idx);
        self.buffer = next_val;
        self.cursor = self.buffer.chars().count();
        self.pristine = false;
    }

    pub fn history_next(&mut self) {
        let Some(len) = self.active_history().map(|l| l.len()) else {
            return;
        };
        let Some(curr) = self.history_idx else {
            return;
        };
        if curr + 1 < len {
            let next_idx = curr + 1;
            let next_val = self.active_history().unwrap()[next_idx].clone();
            self.history_idx = Some(next_idx);
            self.buffer = next_val;
        } else {
            self.history_idx = None;
            self.buffer = self.draft_buffer.clone();
        }
        self.cursor = self.buffer.chars().count();
        self.pristine = false;
    }

    pub fn autocomplete_column(&mut self, cols: &[String]) {
        if cols.is_empty() {
            return;
        }
        if self.pristine {
            self.buffer.clear();
            self.cursor = 0;
            self.pristine = false;
        }
        if self.tab_comp_last_len > 0 && self.cursor >= self.tab_comp_last_len {
            let start_char = self.cursor - self.tab_comp_last_len;
            let start_byte = char_to_byte_idx(&self.buffer, start_char);
            let end_byte = char_to_byte_idx(&self.buffer, self.cursor);
            self.buffer.replace_range(start_byte..end_byte, "");
            self.cursor = start_char;
        }

        let col_name = &cols[self.tab_comp_idx % cols.len()];
        let inserted = quote_ident(col_name);
        let inserted_char_len = inserted.chars().count();

        let byte_idx = char_to_byte_idx(&self.buffer, self.cursor);
        self.buffer.insert_str(byte_idx, &inserted);
        self.cursor += inserted_char_len;

        self.tab_comp_last_len = inserted_char_len;
        self.tab_comp_idx = (self.tab_comp_idx + 1) % cols.len();
    }

    pub fn insert(&mut self, c: char) {
        if self.pristine && self.mode == InputMode::CustomSql && c == '.' {
            self.buffer.clear();
            self.cursor = 0;
        }
        self.pristine = false;
        let byte_idx = char_to_byte_idx(&self.buffer, self.cursor);
        self.buffer.insert(byte_idx, c);
        self.cursor += 1;
    }

    pub fn backspace(&mut self) {
        if self.pristine {
            self.buffer.clear();
            self.cursor = 0;
            self.pristine = false;
            return;
        }
        if self.cursor > 0 {
            self.cursor -= 1;
            let byte_idx = char_to_byte_idx(&self.buffer, self.cursor);
            self.buffer.remove(byte_idx);
        }
    }

    pub fn delete(&mut self) {
        if self.pristine {
            self.buffer.clear();
            self.cursor = 0;
            self.pristine = false;
            return;
        }
        let len = self.buffer.chars().count();
        if self.cursor < len {
            let byte_idx = char_to_byte_idx(&self.buffer, self.cursor);
            self.buffer.remove(byte_idx);
        }
    }

    pub fn move_left(&mut self) {
        self.pristine = false;
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        self.pristine = false;
        let max_len = self.buffer.chars().count();
        if self.cursor < max_len {
            self.cursor += 1;
        }
    }

    pub fn move_home(&mut self) {
        self.pristine = false;
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.pristine = false;
        self.cursor = self.buffer.chars().count();
    }
}
