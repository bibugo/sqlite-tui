# lazysqlite

[中文说明](#中文说明)

---

A fast, lightweight, **read-only** terminal SQLite browser written in Rust with Ratatui. Built for inspecting, filtering, searching, and exporting SQLite databases safely without accidental writes.

### Key Features

- **Read-Only Safety**: Opens databases with `SQLITE_OPEN_READ_ONLY` and validates custom SQL prefixes and multi-statements so only read-only queries (`SELECT`, `WITH`, `EXPLAIN`, and non-assigning `PRAGMA`) can run.
- **Zero-Dependency Single Binary**: Bundles SQLite 3 statically into a standalone executable with instant startup.
- **In-Page Search & Vim Navigation**: Press `/` in the **Data pane** for in-page keyword highlight search and jump between matches with `n` / `N`; navigate effortlessly with `gg` / `G` (top/bottom row), `0` / `^` / `$` (first/last column), `[` / `]` (prev/next page), and `gp` (jump to page).
- **Smart Filtering & Sorting**:
  - `f` opens a `WHERE` filter pre-filled with `"column" LIKE '%%'`, supporting `Tab` column name completion and `↑` / `↓` history.
  - `Shift+F` (`F`) appends an exact `AND` filter from the selected cell value.
  - `s` cycles column sort (`None` -> `ASC` -> `DESC`).
- **One-Key Yank & Data Export**: Yank the cell value (`y`, or table/index/view name in the sidebar) or yank the full selected record as formatted JSON (`Y` / `yy`); press `e` or run built-in dot commands (`.export <file.csv>` / `.export <file.json>`) in `:` mode to export all matching/filtered rows.
- **Adaptive Layout & Viewport Scrolling**: Dynamically scales page size to terminal height and calculates exact Unicode display widths. Press `c` in the **Data pane** to toggle compact mode (distributing remaining width proportionally when all columns fit), or use `zh` / `zl` to scroll the viewport left / right by screen width.
- **Multi-Pane Sidebar & Popups**: Cycle left sidebar across **Tables**, **Indexes**, and **Views** panes with `h` / `l` and switch auxiliary tabs with `]` / `[`. In the **Data pane**, hide columns (`x`, with live `−N` counter), open **Select Columns** (`Shift+C` / `C`), or open **Record Detail** (`Enter`); globally press `Shift+S` (`S`) to inspect **Schema** or `?` to open **Keybindings Cheatsheet**.
- **Bilingual UI**: Follows the system `LANG` variable automatically and toggles between English and Chinese on the fly (`Shift+L` / `L`).

### Installation

#### Homebrew (macOS)

```bash
brew tap bibugo/tap
brew install lazysqlite
```

#### Pre-built Binaries

Download the `arm64` or `x86_64` archive from [Releases](https://github.com/bibugo/sqlite-tui/releases):

```bash
tar -xzvf lazysqlite-macos-arm64.tar.gz
chmod +x lzsql
mv lzsql ~/.local/bin/
```

#### Build from Source

```bash
cargo install --git https://github.com/bibugo/sqlite-tui
```

### Usage

```bash
lzsql path/to/database.db
lzsql -f database.db -t users -l 50 --lang en
```

| Option | Description |
| :--- | :--- |
| `<DB_PATH>` / `-f, --file <PATH>` | SQLite database file path |
| `-t, --table <TABLE>` | Initial table to open on startup |
| `-l, --limit <LIMIT>` | Fixed rows per page (defaults to terminal height) |
| `--lang <LANG>` | UI language: `zh` or `en` (defaults to `LANG` env) |

### Keybindings

#### Panes & Focus

| Key | Action |
| :--- | :--- |
| `Tab` / `Shift+Tab` | Cycle focus across **Tables**, **Indexes & Views**, and **Data** panes |
| `h` / `l` *(Left Sidebar)* | Cycle left sidebar across Tables, Indexes, and Views |
| `]` / `[` *(Aux Pane)* | Switch Indexes / Views tab in Indexes & Views pane |
| `Enter` | Enter **Data pane** from sidebar; open **Record Detail** in Data pane |
| `Esc` | Step-by-step reset in **Data pane**, then return to source pane |

#### Navigation & Paging

| Key | Action |
| :--- | :--- |
| `h` / `j` / `k` / `l` or Arrows | Move cell cursor in **Data pane**; select item in sidebar |
| `gg` / `G` | Jump to top / bottom row (or sidebar item) |
| `0` / `^` / `$` | Jump to first / last column |
| `zh` / `zl` | Scroll viewport left / right by screen width |
| `]` / `[` / `gp` | Next / previous page / jump to page number |

#### Search & Filter

| Key | Action |
| :--- | :--- |
| `/` (`n` / `N`) | In-page highlight search in **Data pane** (`n` next / `N` prev) |
| `f` | Smart `WHERE` filter (prefills `LIKE '%%'`) |
| `Shift+F` (`F`) | Append exact `AND` filter from selected cell |
| `:` | Open Custom SQL & Commands (`Tab` col, `↑` / `↓` history) |

#### Data & Yank

| Key | Action |
| :--- | :--- |
| `y` | Yank cell value (or table/index/view name in sidebar) |
| `Shift+Y` (`Y`) / `yy` | Yank full selected record as formatted JSON |
| `s` | Cycle column sort (`None` -> `ASC` -> `DESC`) |
| `e` | Export current result set to `.csv` or `.json` |

#### Views, Popups & System

| Key | Action |
| :--- | :--- |
| `Shift+S` (`S`) | Open Table/View **Schema** & `CREATE` SQL inspector |
| `x` / `Shift+C` (`C`) / `c` | Hide column / **Select Columns** popup / Compact mode *(in Data pane)* |
| `?` / `Shift+L` (`L`) / `q` | **Keybindings Cheatsheet** / Toggle Language / Quit |

#### Built-in Dot Commands *(Type in `:` mode; leading `.` auto-clears prefill)*

| Command | Action |
| :--- | :--- |
| `.export <file.csv>` | Export all matching/filtered rows to a CSV file |
| `.export <file.json>` | Export all matching/filtered rows to a JSON array |

---

## 中文说明

一个基于 Rust 和 Ratatui 构建的轻量、极速、**纯只读**终端 SQLite 数据库浏览器，专为安全检视、筛选、检索与导出 SQLite 数据而设计。

### 核心特性

- **严格只读保护**：强制使用 `SQLITE_OPEN_READ_ONLY` 打开数据库，并对自定义 SQL 做词法前缀与多语句拦截，仅放行只读查询（`SELECT`、`WITH`、`EXPLAIN` 及无赋值的 `PRAGMA`）。
- **零外部依赖单文件**：静态编译内置 SQLite 3 引擎，打包为独立原生可执行文件，毫秒级启动。
- **页内搜索与类 Vim 导航**：在**数据面板**按 `/` 即可进行页内关键词高亮搜索（`n` 下一个 / `N` 上一个）；支持 `gg` / `G` 跳至首末行、`0` / `^` / `$` 跳至首末列、`]` / `[` 翻页，以及 `gp` 输入页码直接跳转。
- **智能过滤与排序**：
  - 按 `f` 打开智能 `WHERE` 条件过滤（自动预填 `"当前列" LIKE '%%'`，支持 `Tab` 补全字段与 `↑` / `↓` 历史记录）。
  - 按 `Shift+F`（`F`）按当前高亮单元格的值一键追加精确 `AND` 过滤。
  - 按 `s` 按当前列循环切换排序（默认 -> `ASC` -> `DESC`）。
- **一键复制与多方式导出**：按 `y` 复制当前单元格值（左侧面板复制表/索引/视图名），按 `Shift+Y`（`Y`）或 `yy` 将当前高亮记录格式化为 JSON 复制到剪贴板；按 `e` 或在 `:` 模式下输入内置点命令（`.export <文件.csv>` / `.export <文件.json>`）导出全部匹配/过滤结果。
- **自适应布局与视口横向平移**：根据终端高度动态计算分页行数，基于 Unicode 显示宽度精确对齐中英文与符号；在**数据面板**按 `c` 切换紧凑列宽（全表可一屏容纳时按各列实际数据长度比例分配剩余宽度），按 `zh` / `zl` 按视口宽度向左 / 向右快速平移列。
- **多面板协同与交互弹窗**：左侧支持通过 `h` / `l` 在**数据表面板**、**索引与视图面板**间闭环切换，并用 `]` / `[` 切换索引与视图标签；在**数据面板**中支持按 `x` 隐藏当前列（实时显示 `−N` 计数）、`Shift+C`（`C`）打开**选择显示列**弹窗、`Enter` 打开**记录详情**弹窗；全局支持按 `Shift+S`（`S`）打开**表结构**弹窗，按 `?` 打开**快捷键速查**。
- **中英双语热切换**：自动跟随系统 `LANG` 环境变量，运行中随时按 `Shift+L`（`L`）切换中英文界面。

### 安装方式

#### Homebrew（macOS 推荐）

```bash
brew tap bibugo/tap
brew install lazysqlite
```

#### 下载预编译二进制

前往 [Releases](https://github.com/bibugo/sqlite-tui/releases) 页面下载 Apple Silicon (`arm64`) 或 Intel (`x86_64`) 压缩包：

```bash
tar -xzvf lazysqlite-macos-arm64.tar.gz
chmod +x lzsql
mv lzsql ~/.local/bin/
```

#### 从源码编译安装

```bash
cargo install --git https://github.com/bibugo/sqlite-tui
```

### 使用方法

```bash
lzsql path/to/database.db
lzsql -f database.db -t users -l 50 --lang zh
```

| 参数 | 说明 |
| :--- | :--- |
| `<DB_PATH>` / `-f, --file <PATH>` | SQLite 数据库文件路径 |
| `-t, --table <TABLE>` | 启动时默认打开的表名 |
| `-l, --limit <LIMIT>` | 固定每页显示行数（默认随终端高度自动调整） |
| `--lang <LANG>` | 指定界面语言 `zh` 或 `en`（默认跟随系统 `LANG` 环境变量） |

### 快捷键速查

#### 面板与焦点

| 按键 | 功能说明 |
| :--- | :--- |
| `Tab` / `Shift+Tab` | 在**数据表面板**、**索引与视图面板**与**数据面板**间正/反向循环 |
| `h` / `l` *(左侧面板)* | 在左侧数据表面板、索引与视图标签间闭环切换 |
| `]` / `[` *(左下)* | 在索引与视图面板内切换索引与视图标签 |
| `Enter` | 左侧面板进入**数据面板**；数据面板打开**记录详情**弹窗 |
| `Esc` | **数据面板**逐级清除搜索/过滤/排序，最终返回来源面板 |

#### 导航与分页

| 按键 | 功能说明 |
| :--- | :--- |
| `h` / `j` / `k` / `l` 或方向键 | **数据面板**内移动单元格；左侧面板内上下选择条目 |
| `gg` / `G` | 跳至当前页首行 / 末行（或左侧面板首/末项） |
| `0` / `^` / `$` | 跳至当前记录首列 / 末列 |
| `zh` / `zl` | 按视口宽度向左 / 向右快速平移列 |
| `]` / `[` / `gp` | **数据面板**下一页 / 上一页 / 输入页码直接跳转 |

#### 搜索与过滤

| 按键 | 功能说明 |
| :--- | :--- |
| `/` (`n` / `N`) | **数据面板**页内关键词高亮搜索（`n` 下一个 / `N` 上一个） |
| `f` | 智能 `WHERE` 条件过滤（预填当前列 `LIKE '%%'`） |
| `Shift+F` (`F`) | 按当前高亮单元格的值一键追加精确 `AND` 过滤 |
| `:` | 打开自定义 SQL 与命令框（`Tab` 补全字段，`↑` / `↓` 历史） |

#### 数据与复制

| 按键 | 功能说明 |
| :--- | :--- |
| `y` | 复制当前单元格值（左侧面板复制表/索引/视图名） |
| `Shift+Y` (`Y`) / `yy` | 将当前高亮记录格式化为 JSON 复制到剪贴板 |
| `s` | 按当前列循环切换排序（默认 -> `ASC` -> `DESC`） |
| `e` | 导出当前结果集为 `.csv` 或 `.json` 文件 |

#### 视图、弹窗与系统

| 按键 | 功能说明 |
| :--- | :--- |
| `Shift+S` (`S`) | 打开当前表/视图的**表结构**与建表 SQL 弹窗 |
| `x` / `Shift+C` (`C`) / `c` | 隐藏当前列 / **选择显示列**弹窗 / 切换紧凑列宽 *(数据面板)* |
| `?` / `Shift+L` (`L`) / `q` | **快捷键速查** / 切换中英界面 / 退出程序 |

#### 内置点命令 *(在 `:` 模式下输入，首按 `.` 自动清空预填 SQL)*

| 命令 | 功能说明 |
| :--- | :--- |
| `.export <文件.csv>` | 将当前查询/过滤的全部结果导出为 CSV 文件 |
| `.export <文件.json>` | 将当前查询/过滤的全部结果导出为 JSON 数组 |

---

### License

[MIT License](LICENSE)
