# dbManer 交接文档

> 更新时间：2026-12-29　代码目录：`./dbv/`（`/Users/shinjo/PersonalProjects/dbv/dbv/dbv`）

## 1. 目标

- 用 **Rust 服务 + 系统默认浏览器前端** 实现本地数据库结构浏览器，读取导入的 JSON 模型文件。
- 首页是紧凑的**项目库**：可一次导入多个 JSON（每个文件 = 一个项目），持久化保存并选择项目查看。
- 项目概览可编辑项目名称 / 描述、对数据库做新增 / 删除 / 改名。
- 数据库详情页可编辑完整**数据库信息**（名称、引擎、主机、端口、数据库名、JDBC 驱动），左侧树可**新建表 / 删除表**，右侧可**编辑表名 / 显示名称 / 分组**并**增删改字段**（中文名称、数据类型、约束、默认值、备注）。
- 交付单个可执行文件：`target/release/dbManer`。HTML / CSS / JS 通过 `include_str!` 嵌入；启动监听 `0.0.0.0`（支持局域网访问，可用 `--host 127.0.0.1` 限制仅本机）并自动打开浏览器首页。
- 原始 JSON 文件不改写；所有界面编辑以覆盖数据形式持久化在本地项目索引中。

## 2. 技术约束

- Rust 2021；依赖仅 `axum 0.8`、`tokio`、`serde` / `serde_json`。
- 前端为 Vue 3 + Ant Design Vue 4 + Vue Router 4，由 Vite 构建到 `web/dist`，产物通过 `include_str!` 嵌入；运行时不依赖 Node、CDN 或外网资源。
- 默认监听 `0.0.0.0`（允许局域网访问，启动时打印局域网地址）；默认端口 `3860`，被占用时自动换空闲端口。
- 启动参数：`--store <DIR>`、`--data <PATH>`（可多次）、`--host <ADDR>`、`--port <PORT>`、`--no-open`、`--help`、`--version`。
- 存储目录优先级：`--store` > 环境变量 `DBMANER_DATA_DIR` > 系统应用数据目录（macOS 为 `~/Library/Application Support/dbManer`）> `./.dbManer-data`。
- 存储结构：`index.json` + `models/<projectId>.json`；写入使用临时文件 + 重命名。
- 上传限制：单个 JSON 最大 32 MB；仅接受 UTF-8 JSON，根节点必须是对象。
- 安全：模型中的 JDBC 用户名 / 密码在解析后丢弃，不进入任何 API 响应或页面；`PDManer` 不在页面 / 二进制中出现。
- 质量门槛：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`cd web && npm ci && npm run build`。

## 3. 当前代码状态

- Git 最新提交：`d560af0 可以编辑数据库信息，新增和删除表`；本交接文档 `HANDOFF.md` 为新增未提交文件。
- 可执行文件：`target/release/dbManer`（约 2.0 MB，已编译最新版本）。
- 模块：
  - `src/main.rs`：CLI、存储初始化、启动、自动打开浏览器、优雅退出。
  - `src/model.rs`：JSON 解析；`DatabaseSpec` 数据库列表；`SchemaOverrides` / `AddedTableSpec` / `TableOverrideSpec` 表增删改与字段覆盖；按引擎的数据域类型映射；分组、索引、关系图解析（重命名会映射索引与关联关系）。
  - `src/store.rs`：项目库持久化；项目名称 / 描述编辑；数据库增删改与完整信息编辑；表新建 / 删除 / 编辑（表名、显示名称、分组）；字段增删改；索引原子写入与损坏条目跳过。
  - `src/server.rs`：内嵌资源、JSON API、上传大小限制。
  - `web/src/`：Vue 3 + Ant Design Vue 单页应用（项目库、项目概览、数据库详情、弹窗与移动端抽屉）；`web/dist/` 为构建产物，由 `src/server.rs` 内嵌。
  - `tests/fixtures/sample.pdma.json`：仅单元测试用样例，不在运行时加载。
  - `README.md`：使用说明、数据规则、API 文档。
- 主要接口：
  - `GET /api/projects`、`POST /api/projects`（首页新建空项目）、`POST /api/projects/import?filename=...`、`GET/PATCH/DELETE /api/projects/{id}`
  - `POST /api/projects/{id}/databases`、`PATCH/DELETE /api/projects/{id}/databases/{dbId}`
  - `PATCH /api/projects/{id}/databases/{dbId}/info`（完整数据库信息）
  - `POST /api/projects/{id}/groups`、`PATCH /api/projects/{id}/groups/{groupId}`（新建 / 重命名项目级分组）
  - `POST /api/projects/{id}/tables`、`PATCH / DELETE /api/projects/{id}/tables/{tableKey}`
  - `POST /api/projects/{id}/tables/{tableKey}/fields`、`PATCH / DELETE /api/projects/{id}/tables/{tableKey}/fields/{fieldKey}`
  - `POST /api/projects/{id}/relations`、`PATCH / DELETE /api/projects/{id}/relations/{relationId}`
  - `GET /api/projects/{id}/export`（导出与导入同结构的完整模型 JSON，前端按 `项目名_yyyyMMddHHmmss.json` 下载）
  - `GET /api/health`
- 当前测试：29 个 Rust 单元测试通过，clippy / fmt 干净，`npm run build` 通过；浏览器端到端脚本在临时目录运行过（未纳入仓库），覆盖导入、数据库 CRUD、数据库信息多引擎切换、表增删、重启持久化、移动端与响应式。

## 4. 已确认结论

- 首次启动为空项目库，不加载任何默认模型；示例文件只用于测试。
- 每个 JSON 对应一个项目；内容完全相同的文件会跳过重复导入；支持多选一次导入多个文件。
- 首页不显示任何模型版本，项目卡片显示来源 JSON 文件名；项目概览页与数据库详情页不显示 JSON 文件名、模型版本。
- 项目名称必填（≤80 字符），描述可选（≤300 字符）；行内编辑，`Enter` 保存、`Esc` 取消；保存后同步首页、面包屑、侧栏和数据库概览。
- 项目概览的数据库操作中，快捷编辑只改数据库名称；新增数据库表单与编辑数据库信息一致（名称、引擎、主机、端口、数据库名、JDBC 驱动），默认引擎为「逻辑模型」；项目尚无任何分组时，新增数据库会自动创建「默认分组」；允许删除到 0 个数据库。
- 数据库详情页「编辑数据库信息」支持引擎：MySQL、GBase 8s、Oracle、PostgreSQL、SQL Server、达梦 DM、GaussDB、KingbaseES、SQLite、逻辑模型；切换引擎自动填默认驱动并重映射数据域字段类型；逻辑模型会清空连接信息。
- 表、字段与关联关系属于**项目级结构**，同一项目的所有数据库共享同一套结构；关联关系支持增删改并同步表 / 字段重命名；删除表会过滤相关关联关系；新建表初始 0 字段 / 0 索引；删除原始表后可用同名重建为空表；表名 / 显示名称 / 分组及字段均可在表详情页编辑（含原始表与新建表）；仅修改中文名称或约束时数据域字段保留按引擎类型映射，修改数据类型后保存为显式类型；重命名会同步映射索引字段与关联关系字段。
- 原始 JSON 的 `dbConn` 只决定首次导入时的初始数据库列表；之后的数据库与表结构变更均由 `index.json` 中的 `databases`、`schema.deletedTables`、`schema.addedTables` 覆盖。
- UI 弹窗均支持窄屏滚动；移动端左侧树为抽屉，新建 / 删除表按钮在触屏可见。

## 5. 待解决的问题 / 已知限制

- 字段、表信息、关联关系与分组名称均可编辑，支持新建分组，但**仍不支持编辑索引**，也不支持删除分组；新建表仍需先创建再逐个添加字段。
- 表增删是项目级共享的；如果产品后续要求“每个数据库独立表结构”，需要重构覆盖模型与 UI 文案。
- 如果某个项目的原始数据类型映射缺少所选引擎的映射 ID，数据域继承字段会退回逻辑类型名（显式声明的字段类型不受影响）。
- 数据库信息编辑只改模型配置，不会连接真实数据库验证主机 / 端口 / 驱动是否可用（产品定位为本地结构浏览器）。
- 项目库索引没有跨进程文件锁；不建议两个 dbManer 进程同时写同一个 `--store` 目录。
- 首页项目卡片显示来源 JSON 文件名；项目概览页与数据库详情页已隐藏。索引与接口仍保留 sourceFile 字段用于内部存储与导入记录。
- 浏览器 E2E 脚本未提交到仓库，目前仓库内自动化仅 Rust 单元测试；后续可补 Playwright 用例。
- Rust 工具链与浏览器 E2E 脚本未在本机环境验证；前端已通过 `npm run build` 构建校验。
