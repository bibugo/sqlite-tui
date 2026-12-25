# 技术架构与开发指南 (`sqlite-tui` / `lzsql` v0.2.0)

## 1. 项目概览与命名体系

`sqlite-tui` 是一个基于 Rust 与 Ratatui 构建的轻量级、高性能、只读终端 SQLite 数据库浏览器。项目在不同分发渠道下使用如下统一映射：

| 维度 | 名称 | 说明 |
| :--- | :--- | :--- |
| **GitHub 仓库 / Cargo 包名** | `sqlite-tui` | 源码仓库 `bibugo/sqlite-tui` 与 `Cargo.toml` 包标识 |
| **CLI 可执行二进制名** | `lzsql` | `[[bin]]` 目标名称，支持 `lzsql <DB_PATH>` 或 `lzsql -f <PATH>` 启动 |
| **Homebrew Formula 名称** | `lazysqlite` | 分发 Tap 仓库 `bibugo/homebrew-tap` 中的 Formula 标识 |

### 核心技术栈 (`Cargo.toml`)
* **Edition**: Rust 2024
* **TUI 渲染与终端控制**: `ratatui` `0.30.2` + `crossterm` `0.29.0`
* **数据库引擎**: `rusqlite` `0.44.0`（启用 `bundled` 特性静态编译 SQLite，实现零外部系统库依赖）
* **CLI 参数解析**: `clap` `4.6.10`（`derive` 模式）
* **字符宽度计算**: `unicode-width` `0.2.3`（用于中日韩等宽字符与表格列宽精确对齐）
* **Release 编译优化**: 开启全量 `lto = true`、`codegen-units = 1` 与 `strip = true` 以最小化二进制体积并最大化运行速度。

---

## 2. 目录结构与模块职责

```text
src/
├── main.rs            # CLI 参数解析、数据库只读预检、启动环境初始化
├── app/               # 核心状态机与业务逻辑层（单向数据流驱动）
│   ├── mod.rs         # App 核心状态定义、主事件循环 (run_loop)、后台线程通信与超时清理
│   ├── action.rs      # 强类型 Action 枚举、多模式键盘映射 (map_key_to_action)、双键序列状态机
│   ├── handler.rs     # Action 分发器 (dispatch)、查询构建、导出格式化 (CSV/JSON) 与游标算法
│   └── input.rs       # 底部输入框状态机 (InputState)、历史记录管理与字段 Tab 循环补全
├── sqlite.rs          # 数据库只读封装、SQL 注入防护 (quote_ident)、大表惰性分页探针
├── ui.rs              # Ratatui 界面布局、动态列宽与水平视口校准算法、多级弹窗浮层渲染
├── theme.rs           # 终端原生命名色系主题表 (THEME)，自适应暗色/亮色终端配色方案
├── i18n.rs            # 零开销静态中英双语文案字典 (Texts / ZH / EN)
└── clipboard.rs       # macOS 原生剪贴板集成（通过管道调用 pbcopy）
```

---

## 3. 核心架构与数据流闭环

程序采用经典的 **TEA (The Elm Architecture) 单向数据流** 模式，所有终端交互均收敛为 `Event -> Action -> State Mutation -> Render` 闭环：

```text
  [Terminal / Crossterm]
           │  Event::Key / Event::Resize (50ms poll)
           ▼
  [app::action::map_key_to_action]  ◄── InputMode / 弹窗优先级 / 350ms 双键前缀超时
           │  Vec<Action>
           ▼
  [app::handler::App::dispatch]     ───► 调用 sqlite::Database 只读查询 / clipboard::copy
           │  变更 App 状态字段
           ▼
  [ui::render_ui]                   ───► 读取 App 状态 + app.t() 双语词条 + THEME 渲染帧
```

### 事件循环周期 (`App::run_loop`)
主循环以 `50ms` 为轮询周期，在每次绘制帧前依次执行三项维护任务：
1. `clear_expired_status()`：自动清理超过 TTL（普通提示 `2.5s`，错误提示 `5.0s`）的状态栏消息。
2. `flush_expired_pending_key()`：处理双键组合（如 `y` vs `yy`）的 `350ms` 挂起超时回退。
3. `poll_background_count()`：非阻塞接收后台线程发回的精确 `COUNT(*)` 结果并刷新总页数。

---

## 4. 数据层与交互状态机设计

### 4.1 双重只读安全防线 (`src/sqlite.rs`)
为确保在生产环境或敏感数据库上绝对安全，系统在引擎层与语法层设置了双重隔离：
1. **底层连接标志**：所有数据库连接（包括后台统计线程）均强制使用 `OpenFlags::SQLITE_OPEN_READ_ONLY` 打开，内核层面拒绝任何写入或创建行为。
2. **自定义 SQL 词法预检 (`is_readonly_query`)**：
   * 剥离前导空白、单行注释 (`--`) 与块注释 (`/* ... */`)。
   * 拦截包含中间分号的多语句堆叠攻击（仅允许末尾单个 `;`）。
   * 仅放行首词为 `SELECT`、`WITH`、`EXPLAIN` 以及不含赋值符号 `=` 的只读 `PRAGMA` 语句。
3. **标识符安全转义 (`quote_ident`)**：所有表名、列名均通过双引号包裹并将内部 `"` 转义为 `""`，防止特殊字符或关键字引发语法错误。

### 4.2 百万级大表秒开：10,000 行探针与后台异步统计 (`src/sqlite.rs` & `src/app/handler.rs`)
针对大型 SQLite 数据库直接执行 `SELECT COUNT(*)` 导致界面卡顿的问题，设计了两阶段混合分页机制：
1. **快速探针 (`probe_row_count`)**：首次加载表或变更 `WHERE` 条件时，先执行 `SELECT COUNT(*) FROM (SELECT 1 FROM <table> WHERE ... LIMIT 10001)`。
   * 若结果 `<= 10,000`：直接得到精确总行数 (`total_rows_exact = true`)。
   * 若结果 `> 10,000`：立即截断探测，转入**惰性分页模式**（每次查询 `LIMIT + 1` 条以判断是否存在下一页），保证首屏毫秒级响应。
2. **后台异步精确统计 (`spawn_background_count`)**：进入惰性分页的同时，派生独立子线程打开只读连接执行完整 `SELECT COUNT(*)`，并通过 `std::sync::mpsc` 通道将 `(count_gen, exact_total)` 回传主线程。`count_gen` 递增令牌机制可自动丢弃切换表或变更过滤条件后迟到的旧统计结果。

### 4.3 多层级按键路由与双键状态机 (`src/app/action.rs`)
`map_key_inner` 按照严格的状态优先级解析按键，避免快捷键冲突：
1. **输入模式 (`InputMode != Normal`)**：独占所有按键，支持光标移动、历史记录上下翻阅（最多保留 50 条）及字段名 `Tab` 循环补全（`autocomplete_column` 自动记录上次补全长度 `tab_comp_last_len` 实现原地替换）。
2. **模态弹窗层**：按 `Help`（支持 `/` 二级实时过滤模式） -> `RowDetail` -> `ColPicker` -> `Schema` 顺序拦截按键。
3. **双键前缀状态机 (`pending_key`)**：
   * 支持 `gg`（跳至顶部）、`gp`（跳转页码）、`zh` / `zl`（视口按屏幕宽度整屏水平平移）、`yy`（复制整行 JSON）。
   * 针对 `y` 与 `yy` 的前缀重叠问题：按下单个 `y` 时先存入 `pending_key = Some(('y', Instant::now()))` 并在右下角回显 `y.`；若 `350ms` 内无后续按键或按了其他键，则通过 `resolve_single_pending` 回退触发 `Action::YankCell`。

### 4.4 `Esc` 键逐级退避策略 (`App::handle_escape`)
在数据面板 (`Focus::Data`) 按下 `Esc` 时，按以下状态权重逐级清除上下文，而非直接退出，最大化操作容错率：
1. 清除页内高亮搜索词 (`search_query`)
2. 退出自定义 SQL 视图 (`custom_sql_active`) 并恢复常规表分页
3. 清空 `WHERE` 过滤条件 (`active_filter`)
4. 清除 `ORDER BY` 排序状态 (`sort_state`)
5. 恢复所有通过 `x` 或 `Shift+C` 隐藏的列 (`hidden_cols`)
6. 将焦点交还给左侧对应的来源面板（`Tables` 或 `ViewsIndexes`）

---

## 5. UI 渲染层与视觉架构 (`src/ui.rs` & `src/theme.rs`)

### 5.1 终端生命周期安全接管 (`ui::run`)
进入 TUI 前启用 `enable_raw_mode()` 并切换至终端备用缓冲区（`EnterAlternateScreen`）；无论主循环正常退出或发生异常，`run` 函数都会保证先恢复行缓冲模式（`disable_raw_mode()`）、退出备用缓冲区（`LeaveAlternateScreen`）并重新显示光标，确保终端状态不残留污染。

### 5.2 主界面三区块响应式布局 (`render_ui`)
* **纵向主分割**：上方主工作区（`Constraint::Min(0)`）+ 底部状态/输入栏（默认 `1` 行，输入模式激活时自动扩展为 `3` 行带边框输入框）。
* **横向主分割**：左侧边栏（`22%`）+ 右侧主数据面板（`78%`）。
* **左侧边栏自适应拆分 (`render_tables_panel`)**：
  * 当数据库同时存在用户表与视图/索引时，自动拆分为上方 `67%` 数据表面板与下方 `33%` 索引/视图双标签面板（默认优先定位到非空的 `Indexes` 或 `Views`）。
  * 若数据库中既无视图也无索引，数据表面板自动占满左侧 `100%` 高度。

### 5.3 智能动态列宽与水平视口校准算法 (`render_data_panel`)
右侧数据面板在每次渲染帧中通过自适应收敛循环（`loop`）动态计算可见列与列宽，确保宽表在任意终端尺寸下均有最佳视觉表现：
1. **数据驱动列宽测量**：遍历当前可见列（跳过已隐藏列与 `col_offset` 左侧列），计算每列数据首行的 Unicode 显示宽度（`UnicodeWidthStr::width`），并钳位在 `6..=36` 字符之间（空表时回退参考表头宽度）。
2. **紧凑模式与富余空间按需分配 (`compact_mode`)**：
   * 紧凑模式下默认每列压缩至 `6` 字符以同屏容纳更多列。
   * 若全表所有列都能一屏放下且仍有剩余宽度（`used_width < available_width`），算法会按各列实际数据宽度需求（`ideal_w - 6`）的权重**按比例分配富余宽度**，并将整除余数依次补给需求最大的列，消除右侧空白浪费。
3. **残缺尾列过滤**：当剩余空间不足以容纳下一列的完整宽度时，仅在剩余空间 `>= ideal_w.min(10)` 时才放入最后一列，避免屏幕最右侧出现 6~7 格宽的不可读半残列。
4. **双向视口自校准**：
   * **向右追踪**：若当前高亮列 `selected_col` 超出当前视口右边界，自动递增 `col_offset` 重新计算布局直到光标可见。
   * **向左回吸**：当视口已触达最右列时，主动探测 `col_offset - 1` 列能否完整塞进当前剩余宽度；若可以则自动向左回吸填满屏幕，避免横向滚动到末尾时出现大面积留白。
5. **四级单元格视觉层级**：渲染单元格时按优先级依次应用样式：`活动交叉单元格 (绿字粗体)` > `页内搜索命中词 (反白高亮)` > `当前选中行 (深灰底条白字)` > `当前选中列 (黄字)`。

### 5.4 模态弹窗与自适应文本折行 (`centered_rect` & `wrap_text_lines`)
* **全选态输入框 (`build_cursor_line`)**：打开带预填内容（如 `f` 过滤模板、`:` 当前 SQL 或 `e` 默认文件名）的输入框时，初始状态标记为 `pristine = true` 并以反白背景整段高亮；此时直接按 `Backspace`/`Delete` 或在 `:` 模式下首按 `.` 会自动一键清空预填内容，按方向键或普通字符则无缝转入精确单字符光标编辑。
* **记录详情弹窗 (`render_row_detail_popup`)**：内置按字符宽度精确折行的 `wrap_text_lines` 算法，针对长文本或包含 `\n` 换行符的字段自动计算 `Row::height(row_height)`，支持在弹窗内直接按 `y` 复制单字段完整原值或 `yy` 复制整行 JSON。
* **快捷键速查弹窗 (`render_help_popup`)**：根据当前语言（中文/英文）的描述文本最大宽度动态计算弹窗总宽度，支持 `/` 实时关键词过滤以及底部内置点命令（`.export`）专区展示。

### 5.5 零开销双语系统与原生色系主题 (`src/i18n.rs` & `src/theme.rs`)
* **静态双语字典 (`i18n.rs`)**：`Lang` 枚举实现 `Copy`，通过 `app.t()` 返回 `&'static Texts` 常量引用（`&ZH` 或 `&EN`）。按下 `L` 切换语言仅翻转枚举值，下一帧即可全界面无分配即时刷新。
* **终端原生色系 (`theme.rs`)**：集中管理于 `THEME` 常量结构体中，全部采用 ANSI 原生命名色（`Yellow`、`Cyan`、`Green`、`Blue`、`DarkGray` 等），自动适配用户终端（如 iTerm2、Alacritty、Ghostty、WezTerm）的暗色与亮色主题配色方案。

---

## 6. 二次开发扩展指南

### 新增一个功能快捷键的步骤
1. **注册动作**：在 `src/app/action.rs` 的 `Action` 枚举中添加新变体。
2. **绑定按键**：在 `map_key_inner` 对应的焦点分支（如 `Focus::Data`）中将 `KeyCode` 映射到该 `Action`。
3. **实现逻辑**：在 `src/app/handler.rs` 的 `App::dispatch` 中编写状态变更逻辑。
4. **补充文档与双语文案**：在 `src/i18n.rs` 的 `ZH` 和 `EN` 常量中更新 `help_items` 速查列表与状态栏提示词。

### 跨平台剪贴板扩展提示
当前 `src/clipboard.rs` 针对 macOS 零依赖调用 `pbcopy`。若未来需扩展至 Linux / Windows 平台，可在 `copy_to_clipboard` 中按 `#[cfg(target_os = "...")]` 分发至 `wl-copy` / `xclip` / `clip.exe`，无需改动上层 `handler.rs` 调用接口。

---

## 7. 构建与发布流水线

项目同时配备了 **GitHub Actions 云端自动化发布**（`.github/workflows/release.yml`）与 **本地双架构交叉编译发布脚本**（`scripts/release.sh`）：

1. **云端自动发布（默认推荐）**：
   * 推送 `v*` 标签（如 `git tag v0.2.0 && git push origin v0.2.0`）后，自动在 `macos-latest` Runner 上编译 `aarch64-apple-darwin` 与 `x86_64-apple-darwin` 双架构目标。
   * 打包生成 `lazysqlite-macos-arm64.tar.gz`、`lazysqlite-macos-x86_64.tar.gz` 及对应的 `.sha256` 文件并创建 GitHub Release。
   * 使用 `TAP_GITHUB_TOKEN` 自动克隆 `bibugo/homebrew-tap`，更新 `Formula/lazysqlite.rb` 中的版本号与双架构 SHA256 并推送提交。
2. **本地兜底发布脚本 (`scripts/release.sh`)**：
   * 当需要在本地离线构建或强制覆盖已有 Tag 重发时运行，内置 `Cargo.toml` 与 `Cargo.lock` 版本一致性校验、未推送提交检查，并在确认发布时自动禁用云端 `release.yml` 以防冲突。
