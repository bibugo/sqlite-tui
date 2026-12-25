use super::input::InputMode;
use super::{App, Focus};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    ToggleLang,
    ToggleFocus,
    FocusPrev,
    ToggleAuxTab,
    SidebarCycleNext,
    SidebarCyclePrev,
    OpenSchema,
    OpenHelp,
    HelpFilterStart,
    HelpFilterChar(char),
    HelpFilterBackspace,
    HelpFilterEnd,
    HelpJumpTop,
    HelpJumpBottom,
    OpenCustomSql,
    OpenSearch,
    SearchNext,
    SearchPrev,
    Escape,
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    JumpTop,
    JumpBottom,
    JumpColStart,
    JumpColEnd,
    ViewportLeft,
    ViewportRight,
    NextPage,
    PrevPage,
    OpenJumpPage,
    FocusDataPanel,
    ToggleSort,
    ToggleCompactMode,
    HideSelectedCol,
    OpenColPicker,
    OpenSmartFilter,
    FilterBySelectedCell,
    OpenRowDetail,
    OpenExport,
    YankCell,
    YankRowJson,
    PopupUp,
    PopupDown,
    PopupClose,
    ColPickerToggle,
    ColPickerShowAll,
    InputSubmit,
    InputCancel,
    InputTabComplete,
    InputLeft,
    InputRight,
    InputHome,
    InputEnd,
    InputHistoryPrev,
    InputHistoryNext,
    InputBackspace,
    InputDelete,
    InputChar(char),
    Noop,
}

/// 当等待第二键超时（或紧接着按了非组合键）时，解析前缀键本身对应的单键动作
pub fn resolve_single_pending(app: &App, prefix: char) -> Option<Action> {
    match prefix {
        'y' if app.show_row_detail || app.focus == Focus::Data => Some(Action::YankCell),
        _ => None,
    }
}

fn format_key_label(key: KeyEvent) -> String {
    match key.code {
        KeyCode::Char(' ') => "␣".into(),
        KeyCode::Char(c) => {
            if key.modifiers.contains(KeyModifiers::CONTROL) {
                format!("^{}", c)
            } else {
                c.to_string()
            }
        }
        KeyCode::Enter => "⏎".into(),
        KeyCode::Esc => "⎋".into(),
        KeyCode::Tab => "⇥".into(),
        KeyCode::BackTab => "⇤".into(),
        KeyCode::Up => "↑".into(),
        KeyCode::Down => "↓".into(),
        KeyCode::Left => "←".into(),
        KeyCode::Right => "→".into(),
        KeyCode::PageUp => "⇞".into(),
        KeyCode::PageDown => "⇟".into(),
        KeyCode::Home => "↖".into(),
        KeyCode::End => "↘".into(),
        KeyCode::Backspace => "⌫".into(),
        KeyCode::Delete => "⌦".into(),
        _ => String::new(),
    }
}

pub fn map_key_to_action(app: &mut App, key: KeyEvent) -> Vec<Action> {
    let was_input = app.input.mode != InputMode::Normal;
    let prev_prefix = app.pending_key.map(|(c, _)| c);
    let actions = map_key_inner(app, key);

    if was_input || app.input.mode != InputMode::Normal {
        app.last_key_echo = None;
    } else if let Some((p, _)) = app.pending_key {
        // 正在等待双键序列的第二键
        app.last_key_echo = Some(format!("{}.", p));
    } else if actions.is_empty() || actions.iter().all(|a| *a == Action::Noop) {
        // 按了无用键，清空上一个回显
        app.last_key_echo = None;
    } else {
        let cur_label = format_key_label(key);
        if let Some(p) = prev_prefix {
            // 刚完成双键组合（如 gg / yy / zh / zl / gp）或回退触发了单键+新键
            if actions.len() == 1
                && matches!(
                    actions[0],
                    Action::JumpTop
                        | Action::HelpJumpTop
                        | Action::YankRowJson
                        | Action::ViewportLeft
                        | Action::ViewportRight
                        | Action::OpenJumpPage
                )
            {
                app.last_key_echo = Some(format!("{}{}", p, cur_label));
            } else if !cur_label.is_empty() {
                app.last_key_echo = Some(cur_label);
            }
        } else if !cur_label.is_empty() {
            app.last_key_echo = Some(cur_label);
        }
    }
    actions
}

fn map_key_inner(app: &mut App, key: KeyEvent) -> Vec<Action> {
    // 1. 输入框模式
    if app.input.mode != InputMode::Normal {
        app.pending_key = None;
        if key.code != KeyCode::Tab {
            app.input.tab_comp_last_len = 0;
        }
        let act = match key.code {
            KeyCode::Enter => Action::InputSubmit,
            KeyCode::Esc => Action::InputCancel,
            KeyCode::Tab => Action::InputTabComplete,
            KeyCode::Left => Action::InputLeft,
            KeyCode::Right => Action::InputRight,
            KeyCode::Home => Action::InputHome,
            KeyCode::End => Action::InputEnd,
            KeyCode::Up => Action::InputHistoryPrev,
            KeyCode::Down => Action::InputHistoryNext,
            KeyCode::Char('p') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Action::InputHistoryPrev
            }
            KeyCode::Char('n') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Action::InputHistoryNext
            }
            KeyCode::Backspace => Action::InputBackspace,
            KeyCode::Delete => Action::InputDelete,
            KeyCode::Char(c) => Action::InputChar(c),
            _ => Action::Noop,
        };
        return vec![act];
    }

    // 2. 帮助浮窗模式
    if app.show_help {
        if app.help_filter_active {
            app.pending_key = None;
            let act = match key.code {
                KeyCode::Esc | KeyCode::Enter => Action::HelpFilterEnd,
                KeyCode::Backspace => Action::HelpFilterBackspace,
                KeyCode::Up => Action::PopupUp,
                KeyCode::Down => Action::PopupDown,
                KeyCode::Char(c) => Action::HelpFilterChar(c),
                _ => Action::Noop,
            };
            return vec![act];
        }
        if let Some((prefix, _)) = app.pending_key.take()
            && prefix == 'g' && key.code == KeyCode::Char('g') {
                return vec![Action::HelpJumpTop];
            }
        let act = match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?') | KeyCode::Char('q') => {
                Action::PopupClose
            }
            KeyCode::Char('/') => Action::HelpFilterStart,
            KeyCode::Down | KeyCode::Char('j') => Action::PopupDown,
            KeyCode::Up | KeyCode::Char('k') => Action::PopupUp,
            KeyCode::Char('g') => {
                app.pending_key = Some(('g', Instant::now()));
                Action::Noop
            }
            KeyCode::Char('G') => Action::HelpJumpBottom,
            _ => Action::Noop,
        };
        return vec![act];
    }

    // 3. 行详情浮窗模式（支持 y 超时复制单元格，yy 立即复制整行 JSON）
    if app.show_row_detail {
        let mut actions = Vec::new();
        if let Some((prefix, _)) = app.pending_key.take() {
            if prefix == 'y' && key.code == KeyCode::Char('y') {
                return vec![Action::YankRowJson];
            }
            if let Some(single) = resolve_single_pending(app, prefix) {
                actions.push(single);
            }
        }
        let act = match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => Action::PopupClose,
            KeyCode::Down | KeyCode::Char('j') => Action::PopupDown,
            KeyCode::Up | KeyCode::Char('k') => Action::PopupUp,
            KeyCode::Char('y') => {
                app.pending_key = Some(('y', Instant::now()));
                Action::Noop
            }
            KeyCode::Char('Y') => Action::YankRowJson,
            _ => Action::Noop,
        };
        if act != Action::Noop {
            actions.push(act);
        }
        return actions;
    }

    // 4. 列管理与表结构浮窗
    if app.show_col_picker {
        app.pending_key = None;
        let act = match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('C') | KeyCode::Char('q') => {
                Action::PopupClose
            }
            KeyCode::Up | KeyCode::Char('k') => Action::PopupUp,
            KeyCode::Down | KeyCode::Char('j') => Action::PopupDown,
            KeyCode::Char(' ') => Action::ColPickerToggle,
            KeyCode::Char('a') => Action::ColPickerShowAll,
            _ => Action::Noop,
        };
        return vec![act];
    }

    if app.show_schema {
        app.pending_key = None;
        let act = match key.code {
            KeyCode::Char('S') | KeyCode::Esc | KeyCode::Char('q') => Action::PopupClose,
            KeyCode::Up | KeyCode::Char('k') => Action::PopupUp,
            KeyCode::Down | KeyCode::Char('j') => Action::PopupDown,
            _ => Action::Noop,
        };
        return vec![act];
    }

    // 5. 常规浏览模式：优先检查挂起的前缀组合键（gg / yy / zh / zl）
    let mut actions = Vec::new();
    if let Some((prefix, _)) = app.pending_key.take() {
        match (prefix, key.code) {
            ('g', KeyCode::Char('g')) => return vec![Action::JumpTop],
            ('g', KeyCode::Char('p')) if app.focus == Focus::Data => return vec![Action::OpenJumpPage],
            ('y', KeyCode::Char('y')) if app.focus == Focus::Data => {
                return vec![Action::YankRowJson];
            }
            ('z', KeyCode::Char('h')) if app.focus == Focus::Data => {
                return vec![Action::ViewportLeft];
            }
            ('z', KeyCode::Char('l')) if app.focus == Focus::Data => {
                return vec![Action::ViewportRight];
            }
            _ => {
                if let Some(single) = resolve_single_pending(app, prefix) {
                    actions.push(single);
                }
            }
        }
    }

    // 6. 常规单键或新前缀注册
    let act = match key.code {
        KeyCode::Char('q') => Action::Quit,
        KeyCode::Char('L') => Action::ToggleLang,
        KeyCode::Char('S') => Action::OpenSchema,
        KeyCode::Char('?') => Action::OpenHelp,
        KeyCode::Tab => Action::ToggleFocus,
        KeyCode::BackTab => Action::FocusPrev,
        KeyCode::Char(':') => Action::OpenCustomSql,
        KeyCode::Char('/') if app.focus == Focus::Data => Action::OpenSearch,
        KeyCode::Char('g') => {
            app.pending_key = Some(('g', Instant::now()));
            Action::Noop
        }
        KeyCode::Char('z') if app.focus == Focus::Data => {
            app.pending_key = Some(('z', Instant::now()));
            Action::Noop
        }
        KeyCode::Char('G') => Action::JumpBottom,
        _ if app.focus == Focus::Tables => match key.code {
            KeyCode::Up | KeyCode::Char('k') => Action::MoveUp,
            KeyCode::Down | KeyCode::Char('j') => Action::MoveDown,
            KeyCode::Left | KeyCode::Char('h') => Action::SidebarCyclePrev,
            KeyCode::Right | KeyCode::Char('l') => Action::SidebarCycleNext,
            KeyCode::Enter => Action::FocusDataPanel,
            KeyCode::Char('y') => Action::YankCell,
            _ => Action::Noop,
        },
        _ if app.focus == Focus::ViewsIndexes => match key.code {
            KeyCode::Up | KeyCode::Char('k') => Action::MoveUp,
            KeyCode::Down | KeyCode::Char('j') => Action::MoveDown,
            KeyCode::Left | KeyCode::Char('h') => Action::SidebarCyclePrev,
            KeyCode::Right | KeyCode::Char('l') => Action::SidebarCycleNext,
            KeyCode::Char('[') | KeyCode::Char(']') => Action::ToggleAuxTab,
            KeyCode::Enter => Action::FocusDataPanel,
            KeyCode::Char('y') => Action::YankCell,
            _ => Action::Noop,
        },
        _ if app.focus == Focus::Data => match key.code {
            KeyCode::Up | KeyCode::Char('k') => Action::MoveUp,
            KeyCode::Down | KeyCode::Char('j') => Action::MoveDown,
            KeyCode::Left | KeyCode::Char('h') => Action::MoveLeft,
            KeyCode::Right | KeyCode::Char('l') => Action::MoveRight,
            KeyCode::Char('0') | KeyCode::Char('^') => Action::JumpColStart,
            KeyCode::Char('$') => Action::JumpColEnd,
            KeyCode::Char(']') | KeyCode::PageDown => Action::NextPage,
            KeyCode::Char('[') | KeyCode::PageUp => Action::PrevPage,
            KeyCode::Char('n') => Action::SearchNext,
            KeyCode::Char('N') => Action::SearchPrev,
            KeyCode::Char('s') => Action::ToggleSort,
            KeyCode::Char('c') => Action::ToggleCompactMode,
            KeyCode::Char('x') => Action::HideSelectedCol,
            KeyCode::Char('C') => Action::OpenColPicker,
            KeyCode::Char('f') => Action::OpenSmartFilter,
            KeyCode::Char('F') => Action::FilterBySelectedCell,
            KeyCode::Esc => Action::Escape,
            KeyCode::Enter => Action::OpenRowDetail,
            KeyCode::Char('e') => Action::OpenExport,
            KeyCode::Char('y') => {
                app.pending_key = Some(('y', Instant::now()));
                Action::Noop
            }
            KeyCode::Char('Y') => Action::YankRowJson,
            _ => Action::Noop,
        },
        _ => Action::Noop,
    };

    if act != Action::Noop {
        actions.push(act);
    }
    actions
}
