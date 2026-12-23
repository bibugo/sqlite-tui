# lazysqlite (`sqlite-tui`)

[English](#english) | [中文说明](#中文说明)

---

## English

A fast, lightweight, **read-only** terminal SQLite browser written in Rust with Ratatui. Built for inspecting, filtering, and querying SQLite databases safely without accidental writes.

### Key Features

- **Read-Only Safety**: Opens files with `SQLITE_OPEN_READ_ONLY` and validates custom queries so only read-only statements (`SELECT`, `WITH`, `EXPLAIN`, `PRAGMA` without assignment) can run.
- **Zero-Dependency Single Binary**: Bundles SQLite 3 statically into a compact standalone executable with instant startup.
- **Adaptive Layout & Compact Mode**: Dynamically scales page size to terminal height, computes exact Unicode column widths, and supports proportional column expansion in compact mode (`c`).
- **Smart Filtering & Sorting**:
  - `f` opens a `WHERE` filter pre-filled with `"column" LIKE '%%'` and `Tab` column name completion.
  - `Shift+F` filters by the active cell value and chains conditions with `AND`.
  - `o` cycles column sorting (`ASC` -> `DESC` -> `Off`).
- **Column Visibility & Popups**: Hide columns (`x`), manage visibility (`Shift+C`), inspect full rows in a two-column property view (`Enter`), or view table schema and DDL (`s`).
- **Bilingual UI**: Follows the system `LANG` variable automatically and toggles between Chinese and English on the fly (`Shift+L`).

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
chmod +x lazysqlite
mv lazysqlite ~/.local/bin/
```

#### Build from Source

```bash
cargo install --git https://github.com/bibugo/sqlite-tui
```

### Usage

```bash
lazysqlite path/to/database.db
lazysqlite -f database.db -t users -l 50 --lang en
```

- `<DB_PATH>` / `-f, --file <PATH>`: SQLite database file path.
- `-t, --table <TABLE>`: Initial table to open on startup.
- `-l, --limit <LIMIT>`: Fixed rows per page (defaults to terminal height).
- `--lang <LANG>`: UI language (`zh` or `en`, defaults to `LANG` env).

### Keybindings

- **Global**: `Tab` switch focus | `s` schema popup | `:` or `/` custom SQL | `Shift+L` toggle language | `q` quit
- **Tables Panel**: `j` / `k` or `↑` / `↓` select table | `Enter` or `Tab` focus data
- **Data Panel**: `j` / `k` / `h` / `l` or arrows move cursor | `n` / `p` next/prev page | `o` sort | `f` edit `WHERE` | `Shift+F` filter by cell | `x` hide column | `Shift+C` column manager | `c` compact mode | `Enter` row detail | `Esc` step-by-step reset / return to tables

---

## 中文说明

一个基于 Rust 和 Ratatui 构建的轻量、极速、**纯只读**终端 SQLite 数据库浏览器，专为安全检视、筛选与查询 SQLite 数据而设计。

### 核心特性

- **严格只读保护**：强制使用 `SQLITE_OPEN_READ_ONLY` 打开数据库，并对自定义 SQL 做词法前缀与多语句拦截，仅放行只读查询。
- **零外部依赖单文件**：内置编译 SQLite 3 引擎，打包为独立原生可执行文件，毫秒级启动。
- **自适应布局与智能紧凑模式**：根据终端高度动态计算分页行数，基于 Unicode 显示宽度精确对齐中文与符号；按 `c` 切换紧凑模式并按数据长度比例分配剩余宽度。
- **高效过滤与排序**：
  - 按 `f` 打开 `WHERE` 过滤框，自动预填 `"当前列" LIKE '%%'` 并支持 `Tab` 补全列名。
  - 在任意单元格按 `Shift+F` 一键按当前值精确过滤，自动以 `AND` 累加。
  - 按 `o` 循环切换当前列排序（升序 -> 降序 -> 取消）。
- **列管理与多维浮窗**：按 `x` 隐藏当前列（标题栏实时显示 `(−N)` 计数），按 `Shift+C` 管理显示列，按 `Enter` 查看自动折行的属性详情表，按 `s` 查看表结构与建表 SQL。
- **中英双语热切换**：自动跟随系统 `LANG` 环境变量，运行中随时按 `Shift+L` 切换中英文界面。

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
chmod +x lazysqlite
mv lazysqlite ~/.local/bin/
```

#### 从源码编译安装

```bash
cargo install --git https://github.com/bibugo/sqlite-tui
```

### 使用方法

```bash
lazysqlite path/to/database.db
lazysqlite -f database.db -t users -l 50 --lang zh
```

- `<DB_PATH>` / `-f, --file <PATH>`：SQLite 数据库文件路径。
- `-t, --table <TABLE>`：启动时默认打开的表名。
- `-l, --limit <LIMIT>`：固定每页显示行数（默认随终端高度自动调整）。
- `--lang <LANG>`：指定界面语言 `zh` 或 `en`（默认跟随系统 `LANG` 环境变量）。

### 快捷键速查

- **全局**：`Tab` 切换左右焦点 | `s` 表结构弹窗 | `:` 或 `/` 自定义 SQL | `Shift+L` 切换中英文 | `q` 退出
- **左侧表列表**：`j` / `k` 或 `↑` / `↓` 选表 | `Enter` 或 `Tab` 进入右侧数据表
- **右侧数据表**：`j` / `k` / `h` / `l` 或方向键移动光标 | `n` / `p` 翻页 | `o` 排序 | `f` 编辑 `WHERE` | `Shift+F` 按单元格过滤 | `x` 隐藏列 | `Shift+C` 列管理 | `c` 紧凑模式 | `Enter` 行详情 | `Esc` 逐层重置并返回左侧

### License

[MIT License](LICENSE)
