use crate::app::{App, Focus, InputMode};
use crate::i18n::Lang;
use crate::sqlite::Database;
use crate::theme::THEME;
use crossterm::{
    event::{self, Event, KeyEventKind},
    execute,
    terminal::{self, disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Clear, List, ListItem, Padding, Paragraph, Row, Table, Wrap},
    Frame, Terminal,
};
use std::io::{self, Stdout};
use std::time::Duration;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn run(
    db: Database,
    tables: Vec<String>,
    initial_index: usize,
    fixed_limit: Option<usize>,
    lang: Lang,
) -> Result<(), Box<dyn std::error::Error>> {
    let (_, initial_height) = terminal::size()?;
    let mut app = App::new(db, tables, initial_index, fixed_limit, initial_height, lang)?;

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res?;
    Ok(())
}

fn run_loop(terminal: &mut Terminal<CrosstermBackend<Stdout>>, app: &mut App) -> io::Result<()> {
    while !app.should_quit {
        terminal.draw(|frame| render_ui(frame, app))?;

        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Resize(_, new_height) => app.on_resize(new_height),
                Event::Key(key) if key.kind == KeyEventKind::Press => app.handle_key(key),
                _ => {}
            }
        }
    }
    Ok(())
}

fn display_width(s: &str) -> u16 {
    UnicodeWidthStr::width(s) as u16
}

fn build_cursor_line(text: &str, cursor_pos: usize, is_pristine: bool) -> Line<'static> {
    if is_pristine && !text.is_empty() {
        return Line::from(vec![
            Span::styled(
                text.to_string(),
                Style::default()
                    .bg(THEME.input_pristine_bg)
                    .fg(THEME.input_pristine_fg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " ",
                Style::default()
                    .bg(THEME.input_cursor_bg)
                    .fg(THEME.input_cursor_fg),
            ),
        ]);
    }

    let chars: Vec<char> = text.chars().collect();
    let before: String = chars.iter().take(cursor_pos).collect();
    let cursor_char = chars
        .get(cursor_pos)
        .map(|c| c.to_string())
        .unwrap_or_else(|| String::from(" "));
    let after: String = chars.iter().skip(cursor_pos + 1).collect();

    Line::from(vec![
        Span::styled(before, Style::default().fg(THEME.input_fg)),
        Span::styled(
            cursor_char,
            Style::default()
                .bg(THEME.input_cursor_bg)
                .fg(THEME.input_cursor_fg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(after, Style::default().fg(THEME.input_fg)),
    ])
}

// ==================== 主界面布局与三大区块渲染 ====================

fn render_ui(frame: &mut Frame, app: &mut App) {
    app.clear_expired_status();
    let bottom_height = if app.input_mode != InputMode::Normal { 3 } else { 1 };
    let vertical_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(bottom_height)])
        .split(frame.area());

    let main_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(22), Constraint::Percentage(78)])
        .split(vertical_chunks[0]);

    render_tables_panel(frame, app, main_chunks[0]);
    render_data_panel(frame, app, main_chunks[1]);
    render_bottom_bar(frame, app, vertical_chunks[1]);

    // 叠加渲染各类浮窗
    if app.show_row_detail {
        render_row_detail_popup(frame, app);
    } else if app.show_col_picker {
        render_col_picker_popup(frame, app);
    } else if app.show_schema {
        let selected_table = app
            .table_list_state
            .selected()
            .map(|i| app.tables[i].clone())
            .unwrap_or_default();
        render_schema_popup(frame, app, &selected_table);
    }
}

fn render_tables_panel(frame: &mut Frame, app: &mut App, area: Rect) {
    let items: Vec<ListItem> = app
        .tables
        .iter()
        .map(|name| ListItem::new(format!(" {}", name)))
        .collect();

    let border_color = if app.focus == Focus::Tables {
        THEME.border_active
    } else {
        THEME.border_inactive
    };

    let tables_list = List::new(items)
        .block(
            Block::default()
                .title(format!(" {} ({}) ", app.t().tables_title, app.tables.len()))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(border_color)),
        )
        .highlight_style(
            Style::default()
                .bg(THEME.list_sel_bg)
                .fg(THEME.list_sel_fg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶");

    frame.render_stateful_widget(tables_list, area, &mut app.table_list_state);
}

fn render_data_panel(frame: &mut Frame, app: &mut App, area: Rect) {
    let border_color = if app.focus == Focus::Data {
        THEME.border_active
    } else {
        THEME.border_inactive
    };

    let selected_table_name = app
        .table_list_state
        .selected()
        .map(|i| app.tables[i].as_str())
        .unwrap_or("");

    let available_width = area.width.saturating_sub(4);

    // 复用 app.visible_columns() 获取 (原始列索引, 列名)
    let active_cols: Vec<(usize, String)> = app
        .visible_columns()
        .into_iter()
        .map(|(idx, name)| (idx, name.to_string()))
        .collect();
    let total_cols = active_cols.len();

    // 1. 计算列宽并自动校准 col_offset 确保 selected_col 始终可见
    let mut widths: Vec<Constraint> = Vec::new();
    if total_cols > 0 {
        if app.compact_mode {
            let min_total_w = (total_cols as u16) * 6 + (total_cols as u16).saturating_sub(1);
            if min_total_w <= available_width {
                app.col_offset = 0;
            }
        }

        if app.col_offset > app.selected_col {
            app.col_offset = app.selected_col;
        }

        loop {
            widths.clear();
            let mut used_width: u16 = 0;
            let mut raw_widths: Vec<u16> = Vec::new();
            let mut ideal_widths: Vec<u16> = Vec::new();

            for actual_col_idx in app.col_offset..total_cols {
                let (raw_idx, col_name) = &active_cols[actual_col_idx];
                // 先计算该列基于表头与数据内容的真实理想宽度
                let mut max_w = display_width(col_name);
                for row in &app.current_data.rows {
                    if let Some(cell_val) = row.get(*raw_idx) {
                        let first_line = cell_val.lines().next().unwrap_or("");
                        let w = display_width(first_line);
                        if w > max_w {
                            max_w = w;
                        }
                    }
                }
                let ideal_w = max_w.clamp(6, 36);
                let col_w = if app.compact_mode { 6 } else { ideal_w };
                let needed = if raw_widths.is_empty() { col_w } else { col_w + 1 };

                if !raw_widths.is_empty() && used_width + needed > available_width {
                    let rem = available_width.saturating_sub(used_width + 1);
                    if rem >= 6 {
                        raw_widths.push(rem);
                        ideal_widths.push(ideal_w);
                        used_width += rem + 1;
                    }
                    break;
                }
                used_width += needed;
                raw_widths.push(col_w);
                ideal_widths.push(ideal_w);
            }

            // 紧凑模式下：若全表所有列都能一屏放下且有富余空间，按各列数据长度需求（ideal_w - 6）按比例分配剩余宽度
            if app.compact_mode && app.col_offset == 0 && raw_widths.len() == total_cols && used_width < available_width {
                let extra = available_width - used_width;
                let needs: Vec<u16> = ideal_widths
                    .iter()
                    .map(|&iw| iw.saturating_sub(6))
                    .collect();
                let total_need: u32 = needs.iter().map(|&n| n as u32).sum();

                if total_need > 0 {
                    let mut distributed: u16 = 0;
                    for i in 0..total_cols {
                        let add = ((extra as u32 * needs[i] as u32) / total_need) as u16;
                        raw_widths[i] += add;
                        distributed += add;
                    }
                    // 将整除剩下的零头余数优先补给需求最大的列
                    let mut rem = extra.saturating_sub(distributed);
                    while rem > 0 {
                        let mut progressed = false;
                        for i in 0..total_cols {
                            if rem > 0 && needs[i] > 0 {
                                raw_widths[i] += 1;
                                rem -= 1;
                                progressed = true;
                            }
                        }
                        if !progressed {
                            break;
                        }
                    }
                }
            }

            widths = raw_widths.into_iter().map(Constraint::Length).collect();

            let visible_count = widths.len().max(1);
            if app.selected_col >= app.col_offset + visible_count && app.col_offset < app.selected_col {
                app.col_offset += 1;
            } else {
                break;
            }
        }
    }

    let visible_count = widths.len().max(1);
    app.visible_cols_count = visible_count;
    let candidate_cols = if total_cols > app.col_offset {
        &active_cols[app.col_offset..]
    } else {
        &[]
    };
    let visible_cols = &candidate_cols[..visible_count.min(candidate_cols.len())];

    // 2. 渲染表头（高亮选中列 + 前置 ↑ / ↓ 排序标记）
    let header_cells = visible_cols.iter().enumerate().map(|(idx, (_, h))| {
        let actual_col_idx = app.col_offset + idx;
        let sort_icon = match &app.sort_state {
            Some((sort_col, true)) if sort_col == h => "↑",
            Some((sort_col, false)) if sort_col == h => "↓",
            _ => "",
        };
        let label = format!("{}{}", sort_icon, h);

        let is_selected_col = app.focus == Focus::Data && actual_col_idx == app.selected_col;
        let style = if is_selected_col {
            Style::default()
                .bg(THEME.header_sel_bg)
                .fg(THEME.header_sel_fg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(THEME.header_fg)
                .add_modifier(Modifier::BOLD)
        };
        Cell::from(label).style(style)
    });
    let header = Row::new(header_cells).height(1).bottom_margin(1);

    // 3. 渲染数据行（突出显示当前选中行与选中列交叉的活动单元格）
    let selected_row_idx = app.data_table_state.selected();
    let rows = app.current_data.rows.iter().enumerate().map(|(row_idx, row_data)| {
        let is_selected_row = app.focus == Focus::Data && selected_row_idx == Some(row_idx);
        let cells = visible_cols.iter().enumerate().map(|(idx, (raw_idx, _))| {
            let actual_col_idx = app.col_offset + idx;
            let is_selected_col = app.focus == Focus::Data && actual_col_idx == app.selected_col;
            let val = row_data.get(*raw_idx).map(String::as_str).unwrap_or("");
            let single_line = val.replace('\n', "↵");

            if is_selected_row && is_selected_col {
                Cell::from(single_line).style(
                    Style::default()
                        .fg(THEME.cell_sel_fg)
                        .add_modifier(Modifier::BOLD),
                )
            } else if is_selected_row {
                Cell::from(single_line).style(Style::default().fg(THEME.row_sel_fg))
            } else if is_selected_col {
                Cell::from(single_line).style(Style::default().fg(THEME.col_sel_fg))
            } else {
                Cell::from(single_line)
            }
        });
        Row::new(cells).height(1)
    });

    // 4. 构建面板边框与左右双标题（有隐藏列时分母仍显示全表真实总列数，并附加黄色隐藏计数提示）
    let all_cols_count = app.current_data.columns.len();
    let hidden_count = all_cols_count.saturating_sub(total_cols);
    let current_real_col = active_cols
        .get(app.selected_col)
        .map(|(raw_idx, _)| raw_idx + 1)
        .unwrap_or(0);

    let t = app.t();
    let mode_tag = if app.compact_mode { t.compact_tag } else { "" };
    let left_base = if app.custom_sql_active {
        format!(
            " {} {} {} | {} {}/{}",
            t.custom_sql_tag,
            app.current_data.total_rows,
            t.rows_unit,
            t.col_label,
            current_real_col,
            all_cols_count,
        )
    } else {
        let page_str = if t.page_suffix.is_empty() {
            format!("{} {}/{}", t.page_prefix, app.page + 1, app.total_pages())
        } else {
            format!("{} {}/{} {}", t.page_prefix, app.page + 1, app.total_pages(), t.page_suffix)
        };
        format!(
            " {} | {} {} {} | {} | {} {}/{}",
            selected_table_name,
            t.total_rows_label,
            app.current_data.total_rows,
            t.rows_unit,
            page_str,
            t.col_label,
            current_real_col,
            all_cols_count,
        )
    };

    let mut left_spans = vec![Span::raw(left_base)];
    if hidden_count > 0 {
        left_spans.push(Span::styled(
            format!(" ({}{})", t.hidden_cols_prefix, hidden_count),
            Style::default()
                .fg(THEME.title_accent)
                .add_modifier(Modifier::BOLD),
        ));
    }
    left_spans.push(Span::raw(format!("{} ", mode_tag)));
    let left_title = Line::from(left_spans);

    let has_order = app.sort_state.is_some();
    let has_where = !app.active_filter.is_empty();
    let filter_display = if has_where {
        app.active_filter.as_str()
    } else {
        "*"
    };

    let order_style = if has_order {
        Style::default()
            .fg(THEME.title_active)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(THEME.title_muted)
    };

    let where_label_style = if has_where {
        Style::default()
            .fg(THEME.title_active)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(THEME.title_muted)
    };

    let where_val_style = if has_where {
        Style::default()
            .fg(THEME.title_accent)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(THEME.title_muted)
    };

    let right_title = Line::from(vec![
        Span::styled(" (o) ORDER", order_style),
        Span::styled(" | ", Style::default().fg(THEME.title_muted)),
        Span::styled("(f/F) WHERE: ", where_label_style),
        Span::styled(format!("{} ", filter_display), where_val_style),
    ])
    .alignment(Alignment::Right);

    let mut right_block = Block::default()
        .title(left_title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color));

    if !app.custom_sql_active {
        right_block = right_block.title(right_title);
    }

    let data_table = Table::new(rows, widths)
        .header(header)
        .block(right_block)
        .row_highlight_style(
            Style::default()
                .bg(THEME.row_sel_bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");

    frame.render_stateful_widget(data_table, area, &mut app.data_table_state);
}

fn render_bottom_bar(frame: &mut Frame, app: &App, area: Rect) {
    if app.input_mode != InputMode::Normal {
        let prompt_title = match app.input_mode {
            InputMode::Filter => app.t().prompt_filter,
            InputMode::CustomSql => app.t().prompt_sql,
            InputMode::Normal => "",
        };
        let cursor_line = build_cursor_line(&app.input_buffer, app.input_cursor, app.input_pristine);
        let input_box = Paragraph::new(cursor_line).block(
            Block::default()
                .title(prompt_title)
                .borders(Borders::ALL)
                .border_style(Style::default().fg(THEME.border_active)),
        );
        frame.render_widget(input_box, area);
    } else if let Some(msg) = &app.status_message {
        let (bg_color, fg_color) = if app.status_is_error {
            (THEME.msg_err_bg, THEME.msg_err_fg)
        } else {
            (THEME.msg_ok_bg, THEME.msg_ok_fg)
        };
        let msg_bar = Paragraph::new(format!(" {} ", msg))
            .style(Style::default().bg(bg_color).fg(fg_color).add_modifier(Modifier::BOLD));
        frame.render_widget(msg_bar, area);
    } else {
        let bar_style = Style::default()
            .bg(THEME.status_bg)
            .fg(THEME.status_fg)
            .add_modifier(Modifier::BOLD);

        // 先用底栏背景色铺满整行，保证左右两段中间无缝衔接
        frame.render_widget(Block::default().style(bar_style), area);

        let left_hint = if app.focus == Focus::Tables {
            app.t().hint_tables_left
        } else {
            app.t().hint_data_left
        };
        let right_hint = app.t().hint_global_right;
        let right_w = display_width(right_hint).min(area.width);

        let bar_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(0), Constraint::Length(right_w)])
            .split(area);

        let left_bar = Paragraph::new(left_hint)
            .style(bar_style)
            .alignment(Alignment::Left);
        let right_bar = Paragraph::new(right_hint)
            .style(bar_style)
            .alignment(Alignment::Right);

        frame.render_widget(left_bar, bar_chunks[0]);
        frame.render_widget(right_bar, bar_chunks[1]);
    }
}

// ==================== 浮窗组件（行详情 / 列管理 / 表结构） ====================

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

/// 按指定列宽对多行文本进行自动折行，返回折行后的行列表（供属性表格精确计算行高）
fn wrap_text_lines(text: &str, max_width: usize) -> Vec<String> {
    let max_w = max_width.max(1);
    let mut result = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            result.push(String::new());
            continue;
        }
        let mut cur = String::new();
        let mut cur_w = 0usize;
        for ch in raw_line.chars() {
            let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
            if cur_w + cw > max_w && !cur.is_empty() {
                result.push(cur);
                cur = String::new();
                cur_w = 0;
            }
            cur.push(ch);
            cur_w += cw;
        }
        if !cur.is_empty() {
            result.push(cur);
        }
    }
    if result.is_empty() {
        result.push(String::new());
    }
    result
}

fn render_row_detail_popup(frame: &mut Frame, app: &mut App) {
    let area = centered_rect(76, 76, frame.area());
    frame.render_widget(Clear, area);

    let row_idx = app.data_table_state.selected().unwrap_or(0);
    let left_title = format!(
        "{}{}{}",
        app.t().detail_title_prefix,
        row_idx + 1,
        app.t().detail_title_suffix
    );
    let right_title = Line::from(Span::styled(
        app.t().detail_right_hint,
        Style::default().fg(THEME.title_muted),
    ))
    .alignment(Alignment::Right);

    let block = Block::default()
        .title(left_title)
        .title(right_title)
        .borders(Borders::ALL)
        .padding(Padding::new(1, 1, 1, 0))
        .border_style(
            Style::default()
                .fg(THEME.popup_border)
                .add_modifier(Modifier::BOLD),
        );

    let inner_area = block.inner(area);
    frame.render_widget(block, area);

    let Some(row) = app.current_data.rows.get(row_idx) else {
        return;
    };

    // 左列（字段名）根据最长列名自适应宽度（范围 12..=28），右列（字段值）占满剩余宽度
    let max_key_w = app
        .current_data
        .columns
        .iter()
        .map(|c| display_width(c))
        .max()
        .unwrap_or(10);
    let key_col_w = (max_key_w + 2).clamp(12, 28);
    // 减去高亮符号 2 格 + 列间距 1 格
    let val_col_w = inner_area
        .width
        .saturating_sub(key_col_w + 3)
        .max(10) as usize;

    let rows: Vec<Row> = app
        .current_data
        .columns
        .iter()
        .zip(row.iter())
        .map(|(col_name, val)| {
            let display_val = if val.is_empty() {
                app.t().empty_string_label.trim_start().to_string()
            } else {
                val.clone()
            };
            let wrapped_lines = wrap_text_lines(&display_val, val_col_w);
            let row_height = wrapped_lines.len().max(1) as u16;

            let key_cell = Cell::from(col_name.as_str()).style(
                Style::default()
                    .fg(THEME.field_label_fg)
                    .add_modifier(Modifier::BOLD),
            );
            let val_cell = Cell::from(wrapped_lines.join("\n"));

            Row::new(vec![key_cell, val_cell]).height(row_height)
        })
        .collect();

    let prop_table = Table::new(
        rows,
        [Constraint::Length(key_col_w), Constraint::Min(10)],
    )
    .row_highlight_style(
        Style::default()
            .bg(THEME.row_sel_bg)
            .fg(THEME.row_sel_fg)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▸ ");

    frame.render_stateful_widget(prop_table, inner_area, &mut app.detail_state);
}

fn render_col_picker_popup(frame: &mut Frame, app: &mut App) {
    let mut area = centered_rect(38, 70, frame.area());
    let min_w = (display_width(app.t().col_picker_bottom_hint) + 4).min(frame.area().width);
    if area.width < min_w {
        let diff = min_w - area.width;
        area.x = area.x.saturating_sub(diff / 2);
        area.width = min_w;
    }
    frame.render_widget(Clear, area);

    let total = app.current_data.columns.len();
    let visible = total.saturating_sub(app.hidden_cols.len());

    // 1. 渲染外层弹窗边框与精简标题（顶部恢复留空 1 行）
    let outer_block = Block::default()
        .title(format!(
            "{}{}/{}{}",
            app.t().col_picker_title_prefix,
            visible,
            total,
            app.t().col_picker_title_suffix
        ))
        .borders(Borders::ALL)
        .padding(Padding::new(1, 1, 1, 0))
        .border_style(
            Style::default()
                .fg(THEME.popup_border)
                .add_modifier(Modifier::BOLD),
        );

    let inner_area = outer_block.inner(area);
    frame.render_widget(outer_block, area);

    // 2. 将弹窗内部拆分为：上方字段勾选列表 + 底部快捷键提示栏（含顶部分割线）
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(2)])
        .split(inner_area);

    // 3. 渲染字段勾选列表
    let items: Vec<ListItem> = app
        .current_data
        .columns
        .iter()
        .map(|col| {
            let checked = if app.hidden_cols.contains(col) {
                "[ ]"
            } else {
                "[✓]"
            };
            ListItem::new(format!(" {}  {}", checked, col))
        })
        .collect();

    let list = List::new(items)
        .highlight_style(
            Style::default()
                .bg(THEME.list_sel_bg)
                .fg(THEME.list_sel_fg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶");

    frame.render_stateful_widget(list, chunks[0], &mut app.col_picker_state);

    // 4. 渲染底部快捷键工具栏
    let hint_para = Paragraph::new(app.t().col_picker_bottom_hint)
        .alignment(Alignment::Center)
        .style(Style::default().fg(THEME.title_muted))
        .block(
            Block::default()
                .borders(Borders::TOP)
                .border_style(Style::default().fg(THEME.border_inactive)),
        );
    frame.render_widget(hint_para, chunks[1]);
}

fn render_schema_popup(frame: &mut Frame, app: &mut App, table_name: &str) {
    let area = centered_rect(76, 76, frame.area());
    frame.render_widget(Clear, area);

    let left_title = format!("{}{} ", app.t().schema_title_prefix, table_name);
    let right_title = Line::from(Span::styled(
        app.t().schema_right_hint,
        Style::default().fg(THEME.title_muted),
    ))
    .alignment(Alignment::Right);

    let outer_block = Block::default()
        .title(left_title)
        .title(right_title)
        .borders(Borders::ALL)
        .padding(Padding::new(1, 1, 1, 0))
        .border_style(
            Style::default()
                .fg(THEME.popup_border)
                .add_modifier(Modifier::BOLD),
        );

    let inner_area = outer_block.inner(area);
    frame.render_widget(outer_block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(inner_area);

    if let Some(schema) = &app.current_schema {
        let t = app.t();
        let header = Row::new(t.schema_headers).style(
            Style::default()
                .fg(THEME.field_label_fg)
                .add_modifier(Modifier::BOLD),
        );

        let rows = schema.columns.iter().map(|c| {
            Row::new(vec![
                c.cid.to_string(),
                c.name.clone(),
                c.col_type.clone(),
                if c.notnull {
                    t.schema_yes.into()
                } else {
                    t.schema_no.into()
                },
                c.dflt_value.clone(),
                if c.pk { t.schema_pk.into() } else { "".into() },
            ])
        });

        let widths = [
            Constraint::Length(5),
            Constraint::Percentage(28),
            Constraint::Percentage(20),
            Constraint::Length(7),
            Constraint::Percentage(24),
            Constraint::Length(6),
        ];

        let schema_table = Table::new(rows, widths)
            .header(header)
            .block(
                Block::default()
                    .title(t.schema_info_title)
                    .borders(Borders::BOTTOM),
            )
            .row_highlight_style(
                Style::default()
                    .bg(THEME.row_sel_bg)
                    .fg(THEME.row_sel_fg)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▸ ");
        frame.render_stateful_widget(schema_table, chunks[0], &mut app.schema_table_state);

        let compact_sql = schema
            .create_sql
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let sql_para = Paragraph::new(compact_sql)
            .wrap(Wrap { trim: false })
            .style(Style::default().fg(THEME.sql_code_fg))
            .block(Block::default().title(t.schema_sql_title));
        frame.render_widget(sql_para, chunks[1]);
    }
}
