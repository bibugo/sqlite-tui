use ratatui::style::Color;

/// 集中管理的终端原生命名色系表（随 iTerm2 主题自动适配）
pub struct Theme {
    // 边框
    pub border_active: Color,
    pub border_inactive: Color,
    pub popup_border: Color, // 所有弹出浮窗统一的边框与标题颜色

    // 列表与表格高亮
    pub list_sel_bg: Color,
    pub list_sel_fg: Color,
    pub row_sel_bg: Color,
    pub row_sel_fg: Color,

    // 表头与选中列
    pub header_fg: Color,
    pub header_sel_bg: Color,
    pub header_sel_fg: Color,
    pub col_sel_fg: Color,
    pub cell_sel_fg: Color, // 选中行与选中列交叉的活动单元格前景色

    // 右上角标题
    pub title_muted: Color,
    pub title_active: Color, // 有排序或过滤时，(o) ORDER / (f) WHERE: 标签亮起的颜色
    pub title_accent: Color, // 具体的 WHERE 条件值高亮颜色

    // 底部状态栏与消息
    pub status_bg: Color,
    pub status_fg: Color,
    pub msg_ok_bg: Color,
    pub msg_ok_fg: Color,
    pub msg_err_bg: Color,
    pub msg_err_fg: Color,

    // 输入框与光标
    pub input_fg: Color,
    pub input_cursor_bg: Color,
    pub input_cursor_fg: Color,
    pub input_pristine_bg: Color,
    pub input_pristine_fg: Color,

    // 弹窗内部文本
    pub field_label_fg: Color,
    pub sql_code_fg: Color,
}

pub const THEME: Theme = Theme {
    border_active: Color::Yellow,
    border_inactive: Color::DarkGray,
    popup_border: Color::Green,

    list_sel_bg: Color::Blue,
    list_sel_fg: Color::Black,      // 浅蓝底配深色字，清晰易读
    row_sel_bg: Color::DarkGray,    // 恢复右侧选中行的深灰底条（之前误设为了 Reset）
    row_sel_fg: Color::White,

    header_fg: Color::Cyan,
    header_sel_bg: Color::Yellow,
    header_sel_fg: Color::Black,
    col_sel_fg: Color::Yellow,
    cell_sel_fg: Color::Green,

    title_muted: Color::DarkGray,
    title_active: Color::White,
    title_accent: Color::Yellow,

    status_bg: Color::Blue,
    status_fg: Color::Black,        // 浅蓝状态栏配深色字，清晰易读
    msg_ok_bg: Color::Green,
    msg_ok_fg: Color::Black,
    msg_err_bg: Color::Red,
    msg_err_fg: Color::White,

    input_fg: Color::Yellow,
    input_cursor_bg: Color::Yellow,
    input_cursor_fg: Color::Black,
    input_pristine_bg: Color::DarkGray,
    input_pristine_fg: Color::White,

    field_label_fg: Color::Yellow,
    sql_code_fg: Color::Cyan,
};
