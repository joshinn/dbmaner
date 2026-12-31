# dbManer 交接文档

> 更新时间：2026-12-30　代码目录：`/Users/shinjo/PersonalProjects/dbv/dbv/dbv`

## 1. 目标

- 用 **Rust 服务 + 系统默认浏览器前端** 实现本地数据库结构浏览器，读取导入的 JSON 模型文件。
- 软件、命令、页面品牌、Cargo 包名与构建产物统一为 **dbManer**；当前按第一版处理，不兼容旧版 `dbv` 的数据目录 / 环境变量。
- 首页是紧凑的**项目库**：可一次导入多个 JSON（每个文件 = 一个项目），也可手动新建空项目，持久化保存并选择项目查看。
- 项目概览可编辑项目名称 / describe（描述）、导出与 JSON 导入格式一致的项目文件、对数据库做新增 / 删除 / 改名。
- 数据库详情页可编辑完整**数据库信息**（名称、引擎、主机、端口、数据库名、JDBC 驱动）；左侧树可新建 / 重命名分组、新建 / 删除 / 编辑表；右侧可编辑表名 / 显示名称 / 分组、增删改字段（字段名、中文名称、数据类型、约束、默认值、备注）以及增删改关联关系。
- 交付单个可执行文件：`target/release/dbManer`。HTML / CSS / JS 通过 `include_str!` 嵌入；启动监听 `0.0.0.0`（支持局域网访问，可用 `--host 127.0.0.1` 限制仅本机）并自动打开浏览器首页。
- 原始 JSON 文件不改写；所有界面编辑以覆盖数据形式持久化在本地项目索引中；导出时再合并为与导入文件同结构的完整 JSON。

## 2. 技术约束

- Rust 2021；依赖仅 `axum 0.8`、`tokio`、`serde` / `serde_json`。
- 前端为 Vue 3 + Ant Design Vue 4 + Vue Router 4，由 Vite 构建到 `web/dist`，产物通过 `include_str!` 嵌入；运行时不依赖 Node、CDN 或外网资源。前端包名为 `dbmaner-web`。
- 默认监听 `0.0.0.0`（允许局域网访问，启动时打印局域网地址）；默认端口 `3860`，被占用时自动换空闲端口。
- 启动参数：`--store <DIR>`、`--data <PATH>`（可多次）、`--host <ADDR>`、`--port <PORT>`、`--no-open`、`--help`、`--version`。
- 存储目录优先级：`--store` > 环境变量 `DBMANER_DATA_DIR` > 系统应用数据目录（macOS 为 `~/Library/Application Support/dbManer`，Windows 为 `%APPDATA%\dbManer`，Linux 为 `$XDG_DATA_HOME/dbManer` 或 `~/.local/share/dbManer`）> `./.dbManer-data`。
- 存储结构：`index.json` + `models/<projectId>.json`；写入使用临时文件 + 重命名。内部生成的实体 / 字段 / 关系 / 关系图 / 类型支持 ID 使用 `dbManer-` 前缀。
- 上传限制：单个 JSON 最大 32 MB；仅接受 UTF-8 JSON，根节点必须是对象。
- 安全：模型中的 JDBC 用户名 / 密码在解析后丢弃，不进入任何 API 响应或页面；导出的 JSON 只保留 `driver_class_name` / `url`，不包含凭据；`PDManer` 不在页面 / 二进制中出现。
- 质量门槛：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`cd web && npm ci && npm run build`。

## 3. 当前代码状态

- Git 最新代码提交：`448de6d 支持编辑分组名称`；本次交接文档更新尚未提交。
- 可执行文件：`target/release/dbManer`（约 3.1 MB，已编译最新版本）。
- 模块：
  - `src/main.rs`：CLI、存储初始化、启动、自动打开浏览器、优雅退出；帮助与版本输出均为 `dbManer`。
  - `src/model.rs`：JSON 解析；`DatabaseSpec` 数据库列表；`SchemaOverrides`（表增删改与字段覆盖、新建 / 重命名分组、关联关系删除与新增 / 编辑）；按引擎的数据域类型映射；分组、索引、关系图解析；重命名时同步映射索引、关联关系；项目 JSON 导出合并与凭据剔除。
  - `src/store.rs`：项目库持久化；新建空项目；项目名称 / describe 编辑；数据库增删改与完整信息编辑（新增数据库同样支持完整字段）；分组新建 / 重命名；表新建 / 删除 / 编辑（表名、显示名称、分组）；字段增删改；关联关系增删改与重命名同步 / 删除清理；项目导出；索引原子写入与损坏条目跳过。
  - `src/server.rs`：内嵌资源、JSON API、上传大小限制、导出下载响应。
  - `web/src/`：Vue 3 + Ant Design Vue 单页应用（首页项目库、项目概览、数据库详情、弹窗与移动端抽屉）；`web/dist/` 为构建产物，由 `src/server.rs` 内嵌。
  - `tests/fixtures/sample.pdma.json`：仅单元测试用样例，不在运行时加载。
  - `README.md`：使用说明、数据规则、API 文档。
- 主要接口：
  - `GET /api/projects`、`POST /api/projects`（首页新建空项目）、`POST /api/projects/import?filename=...`、`GET/PATCH/DELETE /api/projects/{id}`
  - `GET /api/projects/{id}/export`（导出与导入同结构的完整模型 JSON，前端按 `项目名_yyyyMMddHHmmss.json` 下载）
  - `POST /api/projects/{id}/databases`（新增，支持完整数据库信息字段）、`PATCH/DELETE /api/projects/{id}/databases/{dbId}`
  - `PATCH /api/projects/{id}/databases/{dbId}/info`（完整数据库信息）
  - `POST /api/projects/{id}/groups`、`PATCH /api/projects/{id}/groups/{groupId}`（新建 / 重命名项目级分组）
  - `POST /api/projects/{id}/tables`、`PATCH / DELETE /api/projects/{id}/tables/{tableKey}`
  - `POST /api/projects/{id}/tables/{tableKey}/fields`、`PATCH / DELETE /api/projects/{id}/tables/{tableKey}/fields/{fieldKey}`
  - `POST /api/projects/{id}/relations`、`PATCH / DELETE /api/projects/{id}/relations/{relationId}`
  - `GET /api/health`
- 当前测试：29 个 Rust 单元测试通过，clippy / fmt 干净，`npm run build` 通过；已用临时项目库做过 HTTP 接口冒烟测试（新建项目等）。浏览器端到端脚本在临时目录运行过（未纳入仓库），覆盖导入、数据库 CRUD、数据库信息多引擎切换、表增删、重启持久化、移动端与响应式。

## 4. 已确认结论

- 首次启动为空项目库，不加载任何默认模型；示例文件只用于测试。
- 首页支持新建项目（项目名必填 ≤80 字符、describe / 项目描述可选 ≤300 字符）；每个导入 JSON 对应一个项目，内容完全相同的文件会跳过重复导入；支持多选一次导入多个文件。
- 首页项目卡片：不显示模型版本；来源 JSON 文件名单独占一行；导入时间与「查看项目」在同一行（左右分布）；每张卡片最多显示 3 个数据库入口，超过时显示 `+N 个数据库`。
- 项目概览页与数据库详情页不显示 JSON 文件名与模型版本；所有页面仅首页项目卡片显示来源文件名。
- 项目名称必填（≤80 字符），描述可选（≤300 字符）；行内编辑，`Enter` 保存、`Esc` 取消；保存后同步首页、面包屑、侧栏和数据库概览。
- 项目概览支持导出：`导出` 按钮下载 `项目名_yyyyMMddHHmmss.json`，内容与导入 JSON 结构一致，已合并项目名称 / 描述、数据库、分组、数据表、字段、索引与关联关系，剔除 JDBC 凭据，可重新导入。
- 项目概览的数据库快捷编辑只改数据库名称；新增数据库表单字段与「编辑数据库信息」一致（名称、引擎、主机、端口、数据库名、JDBC 驱动），默认引擎为「逻辑模型」；项目尚无任何分组时，新增数据库会自动创建「默认分组」；允许删除到 0 个数据库。
- 数据库详情页「编辑数据库信息」支持引擎：MySQL、GBase 8s、Oracle、PostgreSQL、SQL Server、达梦 DM、GaussDB、KingbaseES、SQLite、逻辑模型；切换引擎自动填默认驱动并重映射数据域字段类型；逻辑模型会清空连接信息。
- 数据库详情页右上角按钮为「返回项目」，点击回到当前项目的项目概览页；项目概览页自身按钮仍返回项目库。
- 左侧树：最上层数据库根节点右侧有仅图标、无边框的「新建分组」按钮（文件夹加号图标）；每个分组行右侧有编辑图标，可修改分组名称；每个表项右侧有仅图标、无边框的删除按钮；侧栏使用独立滚动区域，展开全部或单个分组时底部不会丢失背景或无法滚动。
- 表、字段、分组与关联关系属于**项目级结构**，同一项目的所有数据库共享同一套结构；表名 / 显示名称 / 分组及字段均可在表详情页编辑（含原始表与新建表）；仅修改中文名称、约束、默认值或备注时数据域字段保留按引擎类型映射，修改数据类型后保存为显式类型；重命名会同步映射索引字段与关联关系。
- 字段编辑弹窗：数据类型为下拉选择常见数据库数据类型（兼容当前字段的自定义 / 旧类型显示为「当前」）；默认值与备注各占一整行；可编辑字段名、中文名称、数据类型、长度 / 精度、主键 / 非空 / 自增约束、默认值、备注。
- 关联关系支持增删改：新增 / 编辑弹窗可修改关联类型、关系图名称，并按「源分组 → 源表 → 源字段」「目标分组 → 目标表 → 目标字段」选择；表 / 字段重命名同步关联引用；删除表 / 字段清理相关自定义关联；导出时新增 / 编辑关系写入关系图（必要时创建关系图 / 表节点），删除关系移除对应关系图连线。
- 新建表初始 0 字段 / 0 索引；删除原始表后可用同名重建为空表；删除表会过滤相关关联关系。
- 分组属于项目级结构：支持新建与重命名，名称必填 ≤80 字符且同项目内不能重名；重命名保持分组 ID 不变，同步显示在该项目的所有数据库下；导出时写入原始 JSON 的 `viewGroups`，空分组也会保留。
- 原始 JSON 的 `dbConn` 只决定首次导入时的初始数据库列表；之后的数据库与表结构变更由 `index.json` 中的 `databases`、`schema.deletedTables`、`schema.addedTables`、`schema.tableOverrides`、`schema.addedGroups`、`schema.groupOverrides`、`schema.deletedRelations`、`schema.relationOverrides` 覆盖。
- UI 弹窗均支持窄屏滚动；移动端左侧树为抽屉，新建 / 删除表等按钮在触屏可见。

## 5. 待解决的问题 / 已知限制

- 字段、表信息、关联关系与分组名称均可编辑，支持新建分组，但**仍不支持编辑索引**，也不支持删除分组 / 调整分组顺序；新建表仍需先创建再逐个添加字段。
- 表 / 字段 / 分组 / 关联关系是项目级共享的；如果产品后续要求“每个数据库独立表结构”，需要重构覆盖模型与 UI 文案。
- 如果某个项目的原始数据类型映射缺少所选引擎的映射 ID，数据域继承字段会退回逻辑类型名（显式声明的字段类型不受影响）。
- 数据库信息编辑只改模型配置，不会连接真实数据库验证主机 / 端口 / 驱动是否可用（产品定位为本地结构浏览器）。
- 项目库索引没有跨进程文件锁；不建议两个 dbManer 进程同时写同一个 `--store` 目录。
- 原始导入的模型 JSON 仍按原样保存在 `models/<projectId>.json`，其中可能包含导入文件原有的 JDBC 用户名 / 密码；这些内容不会出现在任何 API 响应、页面或导出的 JSON 中，但若要把存储目录纳入版本控制 / 共享，需要先清理原始文件或加密。
- 导出合并会尝试从当前模型重建连接 URL 与类型支持；对非常规第三方模型字段或缺失字段 ID 的极端文件，导出后重新导入可能存在细微差异。
- 浏览器 E2E 脚本未提交到仓库，目前仓库内自动化仅 Rust 单元测试；后续可补 Playwright 用例。
- 当前软件按第一版处理，不兼容旧版 `dbv` 数据目录 / `DBV_DATA_DIR` / `.dbv-data`。
