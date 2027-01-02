# dbManer 交接文档

> 更新时间：2027-01-02　版本：0.4.0　代码目录：`D:/github/dbv`（远端 `git@github.com:joshinn/dbmaner.git`）

## 1. 目标

- 用 **Rust 服务 + 系统默认浏览器前端** 实现本地数据库结构浏览器，读取导入的 JSON 模型文件。
- 软件、命令、页面品牌、Cargo 包名与构建产物统一为 **dbManer**；当前按第一版处理，不兼容旧版 `dbv` 的数据目录 / 环境变量。
- 首页是紧凑的**项目库**：可一次导入多个 JSON（每个文件 = 一个项目），也可手动新建空项目，持久化保存并选择项目查看。
- 项目概览可编辑项目名称 / describe（描述）、导出与 JSON 导入格式一致的项目文件、对数据库做新增 / 删除 / 改名。
- 数据库详情页可编辑完整**数据库信息**（名称、引擎、主机、端口、数据库名、JDBC 驱动）；左侧树可新建 / 重命名分组、新建表；右侧数据表详情可编辑表名 / 显示名称 / 分组 / 表注释 / 自定义属性、删除表，增删改字段（字段名、中文名称、数据类型、约束、默认值、备注、数据域 / 数据字典绑定）、索引与关联关系；项目概览的「模型数据」可管理数据字典、数据域、基础数据类型映射与多表透视（视图）。
- 交付单个可执行文件：`target/release/dbManer`。HTML / CSS / JS 通过 `include_str!` 嵌入；默认监听 `127.0.0.1`（可用 `--host 0.0.0.0` 显式允许局域网访问）并自动打开浏览器首页。
- 首页顶部右侧有版本号边框按钮（`v{版本}`，版本来自 `GET /api/meta` 的 `version`；同一响应还返回 `repository: joshinn/dbmaner`）；每次进入首页都会静默检查 GitHub `releases/latest`（按 `localStorage` 的 `dbmaner:update-check` 记录最近检查时间，最小间隔 1 小时，失败也计入间隔），发现新版本时在版本按钮右上角显示红色圆点并缓存 release 信息（后续进入首页仍显示红点，不弹窗、不报错）；点击按钮则主动检查并弹出更新提示，确认后按浏览器平台与 CPU 架构选择 release 资产（Windows `.exe`、macOS `.dmg`、Linux `.tar.gz`，均区分 `x86_64` / `arm64`）并触发下载，找不到匹配资产时给出发布页入口。`Content-Security-Policy` 的 `connect-src` 额外放行 `https://api.github.com` 与本机回环端口（`http://127.0.0.1:*`、`http://localhost:*`）。版本按钮右侧有同风格设置图标按钮，点击弹出「软件设置」配置软件端口（端口下方提示修改后软件会重启）；保存经 `PUT /api/settings/port` 校验并持久化到 `<store>/settings.json`，随后释放单实例锁、拉起使用新端口的独立新进程并优雅退出旧进程，前端轮询新端口 `/api/health` 就绪后自动跳转到新地址，新进程按原 `--no-open` 设置决定是否打开浏览器。「本地项目库」左侧有无边框 Poweroff 关闭按钮（28×28，运行色 `#FF7A3D`、关闭后 `#7E8993`，距右侧 30px），确认后调用 `POST /api/shutdown` 优雅停机并显示「dbManer 已关闭」遮罩。
- 原始 JSON 文件不改写；所有界面编辑以覆盖数据形式持久化在本地项目索引中；导出时再合并为与导入文件同结构的完整 JSON。

## 2. 技术约束

- Rust 2021；运行依赖 `axum 0.8`、`tokio`（含 `sync` / `time`）、`serde` / `serde_json`；构建依赖 `winres`（Windows 图标嵌入）；开发依赖 `http-body-util`、`tower`。
- 前端与 Node.js 版本固定为 `24.24.0`（`.nvmrc`，CI / 发布工作流 `setup-node` 同版本）；前端为 Vue 3 + Ant Design Vue 4 + Vue Router 4，由 Vite 构建到 `web/dist`，产物通过 `include_str!` 嵌入；运行时不依赖 Node、CDN 或外网资源。前端包名为 `dbmaner-web`。
- 默认仅监听 `127.0.0.1`（仅本机可访问）；显式 `--host 0.0.0.0` 才允许局域网访问并在启动时打印无鉴权风险提示；默认端口 `3860`。端口优先级：`--port` > `<store>/settings.json` 持久化的端口 > 默认 `3860`；每次启动均以实际 `bind` 检查端口占用，无论端口来自哪里，只要被占用就自动改用系统分配的空闲端口启动并打印提示（不改写已保存的端口设置，占用解除后恢复原端口）。
- 启动参数：`--store <DIR>`、`--data <PATH>`（可多次）、`--host <ADDR>`、`--port <PORT>`、`--no-open`、`-h` / `--help`、`-V` / `--version`；同时支持 `--key=value` 写法。
- 存储目录优先级：`--store` > 环境变量 `DBMANER_DATA_DIR` > 系统应用数据目录（macOS 为 `~/Library/Application Support/dbManer`，Windows 为 `%APPDATA%\dbManer`，Linux 为 `$XDG_DATA_HOME/dbManer` 或 `~/.local/share/dbManer`）> `./.dbManer-data`。
- 存储结构：`projects/<projectId>/state.json`（单项目状态分片）+ `models/<projectId>.json` + `.dbmaner.lock` 单实例文件锁 + `settings.json`（软件端口设置）；写入使用临时文件 + `fsync` + 重命名 + 目录 `fsync`。内部生成的实体 / 字段 / 关系 / 关系图 / 类型支持 ID 使用 `dbManer-` 前缀。
- 导入的模型在落盘前先经 `sanitize_model_json` 脱敏（剔除凭据类字段），因此 `models/<projectId>.json` 不再包含导入文件原有的 JDBC 用户名 / 密码。
- Git 同步本地元数据全部位于 `<store>/.dbmaner/sync/`（不属于项目数据、不提交到 Git）：`config.json`（全局仓库 / 项目级全局或自定义仓库设置）、`base/<projectId>/`（上次同步基线快照）、`conflicts/<projectId>/`（冲突元数据与远端快照）、`repos/<key>/`（按仓库 URL 建立的 Git 缓存 clone）。
- 上传限制：单个 JSON 最大 32 MB；仅接受 UTF-8 JSON，根节点必须是对象。
- 安全：模型中的 JDBC 用户名 / 密码在解析后丢弃，不进入任何 API 响应或页面；导出的 JSON 只保留 `driver_class_name` / `url` 并递归清除未知字段中的凭据类键名；原始模型文件在 Unix 上以 `0600` 权限保存；默认仅本机监听；写接口校验 `Origin` 同源，导入接口要求 `Content-Type: application/json`；响应带 CSP / `X-Frame-Options: DENY` / `Referrer-Policy`。`PDManer` 不在页面 / 二进制中出现。
- 质量门槛：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`cd web && npm ci && npm run build && npm test`；由 `.github/workflows/ci.yml` 在 push / PR 执行，`release.yml` 依赖该检查通过。Windows 本地可使用 `build.ps1`（与 `build.sh` 功能等价：前端构建与测试 → fmt → clippy → Rust 测试 → release，自动加载 MSVC 与 Windows SDK 环境、清理 Git Bash `link.exe` 干扰并定位 `rc.exe`）。
- 发布产物：`target/release/dbManer`（Linux / macOS 无后缀 ELF / Mach-O，Windows 为 `dbManer.exe`，已内嵌品牌图标与前端产物）；GitHub Release 附件：Linux 为 `.tar.gz`（附带 `dbmaner.png` 与 `dbmaner.desktop`），Windows 直接提供独立 `.exe`（x86_64 / ARM64，内嵌多尺寸 ICO 与版本资源），macOS 提供 `.dmg`（内含带 `AppIcon.icns` 的 `dbManer.app` 与 `Applications` 快捷方式，临时签名）。

## 3. 当前代码状态

- Git 最新代码：`main` 已推送至 `origin/main`，最新版本 `0.4.0`（标签 `v0.4.0`）。包含 P0 建模能力、代码质量重构（sync / server / store / model 子模块拆分，前端 store 拆分）、Git 改动历史（项目 / 数据库 / 数据表三级历史，5 分钟 fetch TTL、缓存优先 + 后台刷新、最近 fetch 时间与手动刷新、记录可点击跳转）等；根目录的 `将 web 代码更换为 vue+antd.miora` 为 WorkBuddy 自动生成的会话文件，已通过 `.gitignore` 忽略。软件版本 `0.4.0`，`Cargo.toml` 为权威来源，`build.rs` 注入 `DBMANER_VERSION`，发布工作流以 `DBMANER_BUILD_VERSION` 覆盖为 tag 版本。
- 可执行文件：`target/release/dbManer`（Windows 下为 `dbManer.exe`，约 5.6 MB，已编译最新版本，内嵌前端产物与图标）。
- 模块：
  - `src/main.rs`：CLI、存储初始化、启动、自动打开浏览器、优雅退出；帮助与版本输出均为 `dbManer`。
  - `src/model.rs`：JSON 解析；统一引擎目录 `ENGINE_DEFINITIONS`；`DatabaseSpec` 数据库列表；`SchemaOverrides`（表增删改与字段覆盖、新建 / 重命名分组、关联关系删除与新增 / 编辑、表注释与属性、索引增删改、字段数据域 / 字典绑定）；`ProjectDataOverrides`（数据字典、数据域、基础数据类型映射、多表透视）；按引擎的数据域类型映射；分组、索引、关系图解析；重命名时同步映射索引字段、关联关系。
  - `src/model/export.rs`：项目 JSON 导出合并、数据库 / 结构覆盖写回、凭据字段清洗。
  - `src/store.rs`：项目库持久化（单项目 `state.json` 分片、单实例文件锁、fsync 原子写、写锁外磁盘 I/O）；新建空项目；项目名称 / describe 编辑；数据库增删改与完整信息编辑（新增数据库同样支持完整字段）；分组新建 / 重命名；表新建 / 删除 / 编辑（表名、显示名称、分组、表注释、自定义属性，查找与重名检查统一大小写不敏感）；字段增删改（含数据域 / 数据字典绑定）；索引增删改（字段顺序 / 升降序 / 唯一约束）；关联关系增删改与重命名同步 / 删除清理；数据字典、数据域、基础数据类型、多表透视图 CRUD；项目导出；损坏分片跳过与隔离。
  - `src/sync.rs`：Git 多用户同步引擎（配置读写、按仓库 URL 缓存的 Git cache clone、`git ls-tree`/`git show` 读取远端快照、规范化内容指纹与 L/R/B 三路分类、选择性拉取/上传、冲突快照记录与解决（保留本地自动 commit/rebase/push、采用远端覆盖本地、`custom` 逐项合并）、项目级全局/自定义仓库解析；冲突项细分到字段级 / 属性级 / 条目级，忽略 `endpoint` / `engine` / `dbTypeId` 派生字段重复对比并归一化 `tableOverrides` / `fieldOverrides` 的 `None` 与空键继承语义；所有 `git` 子进程设 `GIT_TERMINAL_PROMPT=0`、`.stdin(Stdio::null())`，Windows 下加 `CREATE_NO_WINDOW` 并把 Git Bash / MSYS 风格的 `HOME`（如 `/c/Users/name`）转换为 Windows 路径（避免子进程 ssh 读取私钥失败），不弹凭据输入框也不弹控制台窗口；项目级模型数据 `dicts` / `domains` / `dataTypes` / `views` 按条目 id 拆分冲突项并合并，表注释 / 属性 / 索引与字段 `domain` / `dict` 同样支持逐项合并；含分类矩阵、规范化相等与模型数据逐项合并单元测试）；同步提交作者取本机 Git `user.name` / `user.email`（未配置回退 `dbManer` / `dbmaner@local`）；`src/sync/history.rs` 从缓存仓库读取最近 60 条项目提交并重建项目 / 数据库 / 数据表三级改动历史（项目历史列出有改动的数据库，数据库历史列出有改动的数据表，数据表历史给出字段 / 索引 / 关系 / 表属性级中文差异）。
  - `src/store/tests.rs`：存储层、锁、导出回环单元测试，含 P0 建模能力测试（索引 / 表注释与属性 / 字典 / 数据域 / 数据类型 / 多表透视 / 字段绑定）。
  - `src/server.rs`：内嵌资源（含 `/favicon.ico` 返回品牌 ICO）、JSON API、`GET /api/meta`（引擎目录、长度上限、`version`、`repository` 与当前 `port`）、上传大小限制、导出下载响应、Origin 同源校验、安全响应头（CSP 放行 `https://api.github.com` 与本机回环端口）、`PUT /api/settings/port`、`POST /api/shutdown`、`/api/sync/*` 与冲突解决接口、列表/详情附带 `syncState` / `syncConflict`，以及 HTTP 集成测试。
  - `build.rs`：校验 `web/dist` 三个内嵌产物存在；从 `DBMANER_BUILD_VERSION`（release tag）注入 `DBMANER_VERSION`；Windows 目标下通过 `winres` 将 `packaging/icons/windows/app.ico` 嵌入 exe（支持 `DBMANER_RC_TOOLKIT_PATH` / `WindowsSdkDir` 直接定位 `rc.exe`，不依赖受限环境下可能被拦截的 `reg.exe`；GNU 目标下额外把 `resource.o` 直接传给链接器，避免 `--gc-sections` 丢弃 `.rsrc`）。
  - `web/src/`：Vue 3 + Ant Design Vue 单页应用（首页项目库、项目概览、数据库详情、弹窗与移动端抽屉、自定义冲突解决页、首页自动更新红点与软件设置弹窗、关闭程序按钮、全局同步 loading）；`web/dist/` 为构建产物，由 `src/server.rs` 内嵌。
  - `.github/workflows/release.yml`：推送任意 tag 自动构建前端 + Linux / Windows / macOS 的 x86_64 与 ARM64 产物并发布 GitHub Release；Windows 直接提供独立 `.exe`（内嵌图标），Linux 压缩包附带 `dbmaner.png` 与 `dbmaner.desktop`，macOS 打包 `dbManer.app`（含 `AppIcon.icns`）并生成包含 `Applications` 快捷方式的 `.dmg`，临时签名后上传。
  - `packaging/macos/Info.plist`：macOS `.app` 包信息模板（`CFBundleShortVersionString` / `CFBundleVersion` 由工作流按 tag 去掉前缀 `v` 替换）；`CFBundleIconFile` / `CFBundleIconName` 指向 `AppIcon.icns`；声明 `LSUIElement=true`，作为后台辅助应用运行（不显示 Dock 图标、避免 CLI 二进制在 Dock 持续弹跳），退出用活动监视器或 `pkill -x dbManer`。
  - `packaging/icons/`：统一软件图标资产，源为 `app.svg`（首页左上角深绿圆角底 + 薄荷绿 Ant Design `DatabaseOutlined` 机柜图标，与 `web/index.html` favicon 及 `/favicon.ico` 同款）；`generate.py` 用纯 Python 标准库光栅化并生成 `windows/app.ico`（16–256 七尺寸，`build.rs` 嵌入 exe，`/favicon.ico` 同源提供）、`macos/AppIcon.icns`（16–1024 与 @2x，铺满画布由系统裁圆角）、`linux/hicolor/<n>x<n>/apps/dbmaner.png`（16–512）与 `dbmaner.desktop`。
  - `tests/fixtures/sample.pdma.json`：仅单元测试用样例，不在运行时加载；已纳入版本控制。
  - `.github/workflows/ci.yml`：push / PR 执行质量门槛。
  - `README.md`：使用说明、数据规则、API 文档。
- 主要接口：
  - `GET /api/health`、`GET /api/meta`
  - `GET /api/projects`、`POST /api/projects`（首页新建空项目）、`POST /api/projects/import?filename=...`（要求 `Content-Type: application/json` 与同源 `Origin`）、`GET/PATCH/DELETE /api/projects/{id}`
  - `GET /api/projects/{id}/export`（导出与导入同结构的完整模型 JSON，前端按 `项目名_yyyyMMddHHmmss.json` 下载）
  - `POST /api/projects/{id}/databases`（新增，支持完整数据库信息字段）、`PATCH/DELETE /api/projects/{id}/databases/{dbId}`
  - `PATCH /api/projects/{id}/databases/{dbId}/info`（完整数据库信息）
  - `POST /api/projects/{id}/groups`、`PATCH /api/projects/{id}/groups/{groupId}`（新建 / 重命名项目级分组）
  - `POST /api/projects/{id}/tables`、`PATCH / DELETE /api/projects/{id}/tables/{tableKey}`
  - `POST /api/projects/{id}/tables/{tableKey}/fields`、`PATCH / DELETE /api/projects/{id}/tables/{tableKey}/fields/{fieldKey}`
  - `POST /api/projects/{id}/tables/{tableKey}/indexes`、`PATCH / DELETE /api/projects/{id}/tables/{tableKey}/indexes/{indexKey}`（索引增删改）
  - `POST /api/projects/{id}/dicts`、`PATCH / DELETE /api/projects/{id}/dicts/{dictId}`（数据字典）
  - `POST /api/projects/{id}/domains`、`PATCH / DELETE /api/projects/{id}/domains/{domainId}`（数据域）
  - `POST /api/projects/{id}/data-types`、`PATCH / DELETE /api/projects/{id}/data-types/{typeId}`（基础数据类型映射）
  - `POST /api/projects/{id}/views`、`PATCH / DELETE /api/projects/{id}/views/{viewId}`（多表透视）
  - `POST /api/projects/{id}/relations`、`PATCH / DELETE /api/projects/{id}/relations/{relationId}`
  - `GET /api/projects/{id}/conflict/compare`（列出本地与远端逐项冲突对比）、`POST /api/projects/{id}/conflict/resolve`（`{ choice: "local" | "remote" | "custom", selections?: [{ key, choice }] }`，解决同步冲突并自动回写 Git；`custom` 按逐项选择合并）
  - `POST /api/shutdown`（首页「本地项目库」左侧 Poweroff 关闭按钮的确认弹窗调用，触发优雅停机并退出进程）；`PUT /api/settings/port`（校验 1–65535 并检测占用，持久化端口后释放单实例锁并拉起新进程，旧进程优雅退出）
  - `GET /api/projects/{id}/history`（项目 Git 改动历史；同一仓库 5 分钟内复用本地缓存不重复 fetch，点击同步成功拉取 / 推送后同样计入时间窗；返回 `entries` / `cacheAvailable` / `fetchedAt`（最近 fetch 时间）/ `refreshFailed` / `limit`（单次返回条数上限，界面据此显示“仅显示前 N 条记录”），条目中的数据库 / 数据表带 id/key 与 `exists` 删除标记供前端判断是否可跳转；支持 `?cacheOnly=true` 先返回本地缓存由前端后台刷新、`?force=true` 手动刷新绕过 TTL）、`GET /api/projects/{id}/databases/{dbId}/history`（数据库改动历史）、`GET /api/projects/{id}/databases/{dbId}/tables/{tableKey}/history`（数据表最细粒度改动历史）；读取同步仓库最近 60 条提交，未配置仓库返回 400、Git 失败返回 500
- `GET /api/sync/status`、`POST /api/sync/compare`（fetch + 三路对比，返回远端差异 `remoteChanges` 与本地待上传 `localChanges`，不改本地数据）、`POST /api/sync/apply`（`{ sync, uploads }` 选择性拉取/标记冲突/上传，首页同步全部、项目页仅同步当前项目）、`GET / PUT /api/sync/settings`（全局仓库与项目级全局/自定义设置，落 `.dbmaner/sync/config.json`）
- 当前测试：65 个 Rust 测试通过（含 server HTTP 集成测试、存储分片/锁测试、端口占用回退、sync 分类/规范化/模型数据逐项合并测试，以及 P0 索引 / 表注释属性 / 字典 / 数据域 / 数据类型 / 多表透视 / 字段绑定测试），clippy / fmt 干净，`npm run build` 与 `npm test`（16 项）通过。浏览器端到端脚本在临时目录运行过（仍未纳入仓库），覆盖导入、数据库 CRUD、数据库信息多引擎切换、表增删、重启持久化、移动端与响应式。

## 4. 已确认结论

- 首次启动为空项目库，不加载任何默认模型；示例文件只用于测试。README 已标注导入的 JSON 模型文件由软件 **PDManer** 生成（常见扩展名 `.pdma.json` / `.json`）。
- 首页支持新建项目（项目名必填 ≤80 字符、describe / 项目描述可选 ≤300 字符）；每个导入 JSON 对应一个项目，内容完全相同的文件会跳过重复导入；支持多选一次导入多个文件。
- 首页项目卡片：不显示模型版本；来源 JSON 文件名单独占一行（仅 JSON 导入的项目显示，新建项目无来源文件名，由后端 `sourceFile` 为空并在加载时按占位模型识别历史新建项目）；导入时间与「查看项目」在同一行（左右分布）；每张卡片最多显示 3 个数据库入口，超过时显示 `+N 个数据库`。
- 项目概览页与数据库详情页不显示 JSON 文件名与模型版本；所有页面仅首页项目卡片显示来源文件名。
- 项目名称必填（≤80 字符），描述可选（≤300 字符）；行内编辑，`Enter` 保存、`Esc` 取消；保存后同步首页、面包屑、侧栏和数据库概览。
- 项目概览支持导出：`导出` 按钮下载 `项目名_yyyyMMddHHmmss.json`，内容与导入 JSON 结构一致，已合并项目名称 / 描述、数据库、分组、数据表、字段、索引与关联关系，剔除 JDBC 凭据，可重新导入。
- 项目概览的数据库快捷编辑只改数据库名称；新增数据库表单字段与「编辑数据库信息」一致（名称、引擎、主机、端口、数据库名、JDBC 驱动），默认引擎为「逻辑模型」；项目尚无任何分组时，新增数据库会自动创建「默认分组」；允许删除到 0 个数据库。
- 数据库详情页「编辑数据库信息」支持引擎：MySQL、GBase 8s、Oracle、PostgreSQL、SQL Server、达梦 DM、GaussDB、KingbaseES、SQLite、IBM Db2、MaxCompute、Hive、Apache Doris、逻辑模型；切换引擎自动填默认驱动并重映射数据域字段类型；逻辑模型会清空连接信息。引擎目录与输入长度上限由 `GET /api/meta` 下发给前端作为单一来源。
- 数据库详情页右上角按钮为「返回项目」，点击回到当前项目的项目概览页；项目概览页自身按钮仍返回项目库。
- 左侧树：最上层数据库根节点右侧有仅图标、无边框的「新建分组」按钮（文件夹加号图标）；每个分组行右侧有编辑图标，可修改分组名称；表项仅用于选择 / 跳转，不显示删除按钮；侧栏使用独立滚动区域，展开全部或单个分组时底部不会丢失背景或无法滚动。
- 表、字段、分组与关联关系属于**项目级结构**，同一项目的所有数据库共享同一套结构；表名 / 显示名称 / 分组及字段均可在表详情页编辑（含原始表与新建表）；仅修改中文名称、约束、默认值或备注时数据域字段保留按引擎类型映射，修改数据类型后保存为显式类型；重命名会同步映射索引字段与关联关系。
- 字段编辑弹窗：数据类型为下拉选择常见数据库数据类型（兼容当前字段的自定义 / 旧类型显示为「当前」）；默认值与备注各占一整行；可编辑字段名、中文名称、数据类型、长度 / 精度、主键 / 非空 / 自增约束、默认值、备注。
- 关联关系支持增删改：新增 / 编辑弹窗可修改关联类型、关系图名称，并按「源分组 → 源表 → 源字段」「目标分组 → 目标表 → 目标字段」选择；表 / 字段重命名同步关联引用；删除表 / 字段清理相关自定义关联；导出时新增 / 编辑关系写入关系图（必要时创建关系图 / 表节点），删除关系移除对应关系图连线。
- 新建表初始 0 字段 / 0 索引；删除原始表后可用同名重建为空表；删除表会过滤相关关联关系。
- 分组属于项目级结构：支持新建与重命名，名称必填 ≤80 字符且同项目内不能重名；重命名保持分组 ID 不变，同步显示在该项目的所有数据库下；导出时写入原始 JSON 的 `viewGroups`，空分组也会保留。
- P0 模型能力（索引、表注释 / 属性、字段数据域 / 字典绑定、数据字典、数据域、基础数据类型、多表透视）以覆盖层写回 `state.json`（`schema.tableOverrides` / `schema.addedTables` 与项目级 `dicts` / `domains` / `dataTypes` / `views`），不改写原始模型文件；导出 JSON 时合并写回 `indexes` / `comment` / `properties` / `domain` / `refDict` / `dicts` / `domains` / `dataTypeMapping` / `views`。同步引擎已为这些字段补齐字段级冲突项与合并逻辑（`entry:dict:*` / `entry:domain:*` / `entry:dataType:*` / `entry:view:*`、表注释 / 属性 / 索引、字段 `domain` / `dict`）。
- 原始 JSON 的 `dbConn` 只决定首次导入时的初始数据库列表；之后的数据库与表结构变更由 `projects/<projectId>/state.json` 中的 `databases`、`schema.deletedTables`、`schema.addedTables`、`schema.tableOverrides`、`schema.addedGroups`、`schema.groupOverrides`、`schema.deletedRelations`、`schema.relationOverrides` 覆盖。
- UI 弹窗均支持窄屏滚动；移动端左侧树为抽屉，新建表等按钮在触屏可见；删除表位于右侧数据表详情页顶部「编辑表」旁的「删除表」按钮（左侧树表项不再显示删除按钮）；顶部不再提供「复制表名」按钮，表名可通过标题下的代码胶囊点击复制。
- 数据表详情页字段表格：内容区在表格页最大宽度提升为 1760px（其他页面保持 1280px），表格 `scroll.x` 由各列宽度求和得到（1233），避免宽屏下仍出现横向滚动条。
- Windows 同步排障：若服务从 Git Bash 启动，子进程曾继承 POSIX 风格 `HOME=/c/Users/...` 导致 `git fetch` 的 ssh 报 `Load key ... Permission denied`；`sync.rs` 现已将此类 `HOME` 转换为 Windows 路径。

## 5. 待解决的问题 / 已知限制

- 字段、表信息、关联关系、分组、索引、表注释 / 自定义属性均可编辑，并支持数据字典、数据域、基础数据类型与多表透视图管理；仍不支持删除分组 / 调整分组顺序；新建表仍需先创建再逐个添加字段。
- 表 / 字段 / 分组 / 关联关系是项目级共享的；如果产品后续要求“每个数据库独立表结构”，需要重构覆盖模型与 UI 文案。
- 如果某个项目的原始数据类型映射缺少所选引擎的映射 ID，数据域继承字段会退回逻辑类型名（显式声明的字段类型不受影响）。
- 数据库信息编辑只改模型配置，不会连接真实数据库验证主机 / 端口 / 驱动是否可用（产品定位为本地结构浏览器）。
- 项目库已有跨进程单实例文件锁（Unix `flock`、Windows `share_mode(0)`），第二个进程打开同一 `--store` 目录会直接报错退出。
- 原始导入的模型 JSON 在落盘前已按导出同款规则递归剔除凭据类字段（`username` / `password` 等），存储目录可安全纳入版本控制 / 共享；但 `state.json` 与模型中的主机、端口、库名、表结构仍属敏感信息，数据仓库应保持私有。
- Git 同步行为约定（详见 `docs/git-sync-design.md`）：首页「同步」拉取并弹出差异项目列表由用户勾选，同步期间显示全局 loading 并阻止路由跳转；冲突项默认不勾选，勾选后仅标记冲突并保留本地内容；项目概览页有冲突时自动弹出冲突处理弹窗，可选「保留本地版本 / 采用远端版本 / 自定义」，选自定义进入 `/projects/:pid/conflict` 逐项选择，完成后自动提交并推送到 Git；本地新增/修改/删除在首页同步弹窗的「本地修改」区块中勾选后上传，项目概览页的「同步」只同步当前项目。冲突对比已细分到字段级 / 属性级 / 条目级，忽略 `endpoint` / `engine` / `dbTypeId` 等派生字段的重复对比，并归一化 `tableOverrides` / `fieldOverrides` 的 `None` / 空键继承语义以减少假冲突。
- Git 凭据处理：同步引擎直接调用系统 `git`，统一设置 `GIT_TERMINAL_PROMPT=0`、`.stdin(Stdio::null())`，Windows 下附加 `CREATE_NO_WINDOW`，因此**不会弹出账号密码输入框或 Git 控制台窗口，也不会挂起等待输入**。HTTPS 私有仓库需要认证时 Git 直接以非零状态退出，错误文本（如 `fatal: could not read Username for 'https://...': terminal prompts disabled` 或 `Authentication failed`）包装为「无法克隆/拉取 Git 仓库 …」或 `git push 失败：…`，经 `/api/sync/compare`、`/api/sync/apply` 以 HTTP 400 返回并在首页弹窗错误条或 toast 显示。软件不提供账号密码 / PAT 输入入口，也不把凭据写入 `.dbmaner/sync/config.json`，凭据依赖本机 Git 凭据管理器（Windows Credential Manager / macOS Keychain / `GIT_ASKPASS`）或 SSH key + ssh-agent；HTTPS 私有仓库建议先在本机执行 `git ls-remote` 缓存凭据，或改用 SSH 仓库地址。
- 导出合并会尝试从当前模型重建连接 URL 与类型支持；对非常规第三方模型字段或缺失字段 ID 的极端文件，导出后重新导入可能存在细微差异。
- 浏览器 E2E 脚本未提交到仓库，目前仓库内自动化为 Rust 单元测试与 `web/tests/` 下的 Node 单元测试（版本判断、节流与路由辅助等）；后续可补 Playwright 用例。
- 项目状态已分片为 `projects/<projectId>/state.json`，单项目损坏不会影响其他项目；每次编辑只重写目标项目分片并在写锁外落盘。
- 发布工作流通过 `DBMANER_BUILD_VERSION` 将 tag 版本注入 Rust 二进制，`dbManer --version` 与 macOS `.app` 版本一致；本地构建未设置该环境变量时仍回退为 `Cargo.toml` 的 `0.4.0`。
- 变更接口响应仍返回整个项目结构（前端依赖完整 payload 刷新缓存），模型很大时 payload 偏大，尚未评估改为增量响应。
- 巨型模块已完成拆分：`sync`（git/history/conflict）、`server`（api/tests）、`store`（schema/assets/tests）、`model`（raw/build/engine/export/tests）及前端 `store`（core/modals）；`ProjectModals.vue` 仍是单个 modal 按 type 切换的较大模板，后续如有组件测试再拆。
- 当前软件按第一版处理，不兼容旧版 `dbv` 数据目录 / `DBV_DATA_DIR` / `.dbv-data`。
