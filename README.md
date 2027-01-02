# dbManer · 数据库结构浏览器

一个用 **Rust 服务 + 系统浏览器前端** 实现的本地数据库结构浏览工具，支持导入由 **PDManer** 生成的 JSON 模型文件（`.pdma.json` / `.json`），每个文件作为一个独立项目保存在本机。

前端使用 **Vue 3 + Ant Design Vue**（Vite 构建），构建产物位于 `web/dist`，在编译时通过 `include_str!` 嵌入可执行文件；运行时不依赖 Node、CDN、网络或外部资源文件。启动可执行文件后会自动打开系统默认浏览器并进入项目库首页。

## 功能

- **多项目首页（紧凑布局）**：
  - 首次启动没有任何默认项目，页面显示导入引导。
  - 点击「新建项目」可手动创建一个空项目，填写项目名称（必填，最长 80 个字符）和 describe／项目描述（可选，最长 300 个字符）；创建后项目会出现在首页项目库中。
  - 点击「导入 JSON」可一次选择一个或多个由 **PDManer** 生成的 `.json` / `.pdma.json` 模型文件；每个文件对应一个项目。
  - 项目卡片展示名称、描述、数据库／表／字段／分组数量、数据库快捷入口、数据源文件名和导入时间；不展示模型版本。
  - 点击「查看项目」进入项目概览；也可以点击卡片内的数据库标签，直接进入对应数据库详情。
  - 支持移除项目（带确认弹窗）；被移除的文件可以再次导入。
- **项目概览页**：
  - 展示项目统计信息、导入／更新时间和该项目下的数据库连接卡片；不显示 JSON 文件名和模型版本。
  - **支持编辑项目名称和项目描述**：点击标题旁的铅笔按钮进入行内编辑，可以同时修改项目名称与描述；名称必填、最长 80 个字符，描述可选、最长 300 个字符。支持保存、取消（`Esc`）或按 `Enter` 保存；保存后会同步到首页卡片、面包屑、数据库页面、侧栏和数据库概览的模型信息。
  - **导出项目**：点击项目概览右上角「导出」按钮，将项目名称、描述、数据库、分组、数据表、字段、索引、关联关系等全部当前信息合并到与导入文件同结构的 JSON 中并下载到本地；文件名格式为 `项目名_yyyyMMddHHmmss.json`，导出内容不包含 JDBC 用户名 / 密码。
  - **Git 改动历史**：项目概览页「同步」按钮左侧提供历史图标按钮，点击后按日期分组展示该项目的 Git 改动历史，每条只显示有改动的数据库名称与改动作者；数据库概览页右上角提供历史图标按钮，按日期分组显示该数据库下有改动的数据表与作者；数据表详情页顶部提供历史图标按钮，按日期分组显示该表最细粒度的改动（表属性、字段、索引、关联关系等）。历史读取同步仓库中最近 60 条提交，弹窗优先展示本地缓存，同时后台向后端请求刷新：同一仓库在 5 分钟内（含点击「同步」成功拉取 / 推送后的时间窗）只读本地缓存、不重复 fetch，超过 5 分钟会在后台 fetch 并在成功后刷新列表。弹窗说明中标注“仅显示前 N 条记录”（N 取接口返回的实际上限 60），显示最近一次 fetch 的时间，并提供一个手动刷新图标按钮（绕过 TTL 立即 fetch）。变动记录中的数据库名、数据表名可点击跳转到对应页面，被删除的数据库 / 数据表记录不可跳转。未配置仓库或无法访问时在弹窗内提示。
  - **数据库管理**：支持新增、删除数据库以及编辑已有数据库。可调整的内容只有**数据库名称**（必填、最长 80 个字符、同一项目内不能重名）；连接引擎、地址、驱动等其他信息不会被修改，接口也会忽略额外字段。
    - 新增数据库表单与「编辑数据库信息」一致，包含数据库名称、数据库引擎、主机地址、端口、数据库名和 JDBC 驱动；默认引擎为「逻辑模型」（不绑定真实连接），切换引擎会自动填入默认 JDBC 驱动。如果项目还没有任何分组，新增数据库时会自动创建一个「默认分组」。
    - 删除数据库只影响当前项目的数据库列表，项目的数据表和原始 JSON 文件都会保留；允许删除到 0 个数据库，之后仍可继续新增。
    - 所有数据库变更保存在项目索引中，重启后仍然生效。
- **数据库详情页**：
  - 左侧树状目录：`数据库 → 业务分组 → 全部数据表`。
  - 支持按表名、中文名、字段名、字段类型搜索；匹配到字段时会在表名下显示「字段 · XXX」。
  - 支持折叠／展开单个分组、折叠／展开全部、折叠数据库根节点；移动端变为抽屉。
  - **数据库信息编辑**：数据库概览右上角提供「编辑数据库信息」，可修改数据库名称、数据库引擎、主机地址、端口、数据库名和 JDBC 驱动。引擎下拉包含 MySQL、GBase 8s、Oracle、PostgreSQL、SQL Server、达梦 DM、GaussDB、KingbaseES、SQLite、IBM Db2、MaxCompute、Hive、Apache Doris 和「逻辑模型」；切换引擎会自动填入常用 JDBC 驱动，并按新引擎重新映射数据域字段类型。选择「逻辑模型」会清空并禁用连接相关字段。
  - **左侧树中新建分组 / 新建表 / 删除表**：树最上层数据库行右侧提供仅图标、无边框的「新建分组」按钮，可填写分组名称（必填、最长 80 个字符、同项目内不能重名）；每个分组行右侧提供编辑按钮，可修改分组名称；分组属于项目级结构并同步显示在该项目的所有数据库下；侧栏搜索框下方提供「新建表」按钮，可填写表名（必填）、显示名称（可选）和所属分组；表项右侧不再提供删除按钮，删除表统一在右侧数据表详情页顶部「编辑表」旁的「删除表」按钮操作。新表初始没有字段和索引。**数据表属于项目级结构**，增删会同步影响该项目的所有数据库；删除表时其字段、索引和关联关系一并移除，原始 JSON 文件保持不变。
  - **编辑表信息**：表详情页顶栏提供「编辑表」按钮，可修改表名、显示名称和所属分组；原始表和新建表都支持，重命名后关联关系中的表名 / 字段名会同步映射。
  - **字段增删改**：字段结构页签提供「新增字段」按钮，每行提供编辑 / 删除操作；可修改字段名、中文名称、数据类型、长度／精度、主键 / 非空 / 自增约束、默认值和备注。
  - **关联关系增删改**：关联关系页签提供「新增关联」按钮，每条关系卡片提供编辑 / 删除操作；可修改关联类型、关系图名称，以及先选择分组再选择源表 / 源字段、目标表 / 目标字段。关联关系属于项目级结构并同步显示在该项目的所有数据库下；表或字段重命名时会同步更新关联引用，导出时也会保留。仅修改中文名称或约束时，数据域继承字段仍保持按数据库引擎的类型映射；修改数据类型后会保存为显式类型。
- **右侧结构详情**：
  - 未选表时显示数据库概览：统计卡片、数据库信息、模型信息、业务分组、关联关系。
  - 选中表后显示「字段结构 / 索引 / 关联关系 / 表信息」四个页签，包含字段类型、长度／精度、主键、非空、自增、默认值、备注、索引字段与排序、关系图字段关联等。
  - 字段列表支持二次筛选。
  - 数据域类型按数据库引擎映射：例如 `DateTime` 数据域在 MySQL 下显示 `DATETIME`，在 GBase 8s 下显示 `DATE`。
- **结构编辑增强（P0 能力）**：
  - **索引增删改**：数据表详情「索引」页签支持新增、编辑、删除索引，维护索引名、显示名称、唯一约束、备注以及按顺序排列的索引字段与升降序；原始表和新建表均支持。
  - **表注释与自定义属性编辑**：「编辑表」弹窗可修改表注释与自定义属性（属性名 / 属性值增删改）；「表信息」页签展示更新后的注释与属性。
  - **字段数据域 / 数据字典绑定**：字段编辑弹窗可选择数据域与数据字典；绑定数据域后字段类型按当前数据库引擎从基础数据类型映射解析，清空数据域会保留当前显示类型为显式类型。
  - **数据字典**：项目概览「模型数据」中可新增、编辑、删除字典及字典条目（条目代码、名称、父条目、排序、是否启用、说明等）。
  - **数据域与基础数据类型管理**：可维护数据域（代码、名称、基础数据类型、长度、精度）与基础数据类型（逻辑类型到各数据库物理类型的映射）；删除数据域 / 字典会同步清理字段上的绑定。
  - **多表透视（视图）**：可从多张数据表挑选字段组合成视图（字段代码、显示名称、来源表与来源字段），支持新增、编辑、删除。
  - 以上 P0 数据均以覆盖层保存在项目 `state.json` 中（原始模型 JSON 不改写），导出时合并写回 `indexes` / `comment` / `properties` / `domain` / `refDict` / `dicts` / `domains` / `dataTypeMapping` / `views`，并已纳入 Git 同步的字段级冲突对比与自定义合并。
- **细节体验**：深链接、浏览器前进 / 后退、一键复制字段名（表名可通过标题下的代码胶囊点击复制）、Toast 提示、键盘快捷键（`/` 聚焦搜索、`Esc` 清除搜索或关闭抽屉、左右方向键切换页签）、404／加载失败重试页面。
- **导入反馈**：多文件逐个导入并显示进度；导入结束后汇总新增项目、重复跳过和失败原因（如 JSON 格式错误、根节点不是对象）。
- **持久化**：项目保存在本地项目库，重启后自动恢复。
- **安全**：默认仅监听 `127.0.0.1`（仅本机可访问）；如需局域网访问需显式 `--host 0.0.0.0`，启动时会打印无鉴权风险提示。模型中的 JDBC 用户名和密码在解析后即被丢弃，不会出现在任何 API 响应、页面或导出 JSON 中；导出时会递归清除未知字段中的凭据类键名；原始模型文件在 Unix 上以 `0600` 权限保存。写接口校验 `Origin` 同源，导入接口要求 `Content-Type: application/json`，所有响应带 `Content-Security-Policy`、`X-Frame-Options: DENY` 与 `Referrer-Policy: no-referrer`。

## 快速开始

```bash
cd dbv
cargo run --release
```

或者直接运行编译好的二进制：

```bash
cargo build --release
./target/release/dbManer
```

默认会在 `127.0.0.1:3860` 启动服务（仅本机可访问），终端会打印本机地址并自动打开默认浏览器访问项目库首页。每次启动时都会检查目标端口（来自 `--port`、软件设置或默认 `3860`）是否被占用，若被占用则自动更换一个空闲端口启动，并在终端提示实际监听地址。终端按 `Ctrl+C` 停止服务，也可以点击首页「本地项目库」左侧的电源按钮关闭程序。

首页版本按钮右侧的设置图标可打开「软件设置」修改监听端口：保存后 dbManer 会自动重启，并使用新端口重新打开软件；新端口会持久化到存储目录的 `settings.json`，下次启动继续生效（命令行 `--port` 优先级更高）。

> 局域网访问时，若其他设备打不开，请检查本机防火墙是否放行 `dbManer.exe` 或对应端口（Windows 首次启动可能弹出「允许访问网络」提示，需勾选专用网络）。

如需允许局域网内其他设备访问，启动时显式加 `--host 0.0.0.0`（服务本身无鉴权，请确认所在网络可信）。

**首次启动时项目库为空**：点击页面右上角的「新建项目」手动创建空项目，或点击「导入 JSON」／空状态中的「选择 JSON 文件」，选择一个或多个由 **PDManer** 生成的 JSON 模型文件即可开始使用。示例文件 `tests/fixtures/sample.pdma.json` 仅用于单元测试，不会在运行时自动加载。

### 命令行选项

```text
用法:
  dbManer [选项]

选项:
  --store <DIR>   指定本地项目存储目录（默认使用系统应用数据目录）
  --data <PATH>   启动时导入指定的 JSON 项目文件并保存到项目库（可选，可多次使用）
  --host <ADDR>   指定监听地址（默认 127.0.0.1，仅本机可访问；设为 0.0.0.0 允许局域网访问）
  --port <PORT>   指定监听端口（默认 3860；端口被占用时自动改用空闲端口）
  --no-open       启动后不自动打开默认浏览器
  -h, --help      显示帮助
  -V, --version   显示版本号
```

示例：

```bash
# 使用独立存储目录，启动时导入两个 JSON 项目
./target/release/dbManer --store ./my-dbManer-data \
  --data "../../doc/250106 智能巡检12.1.pdma.json" \
  --data "./设备台账.json" --port 8080

# 使用临时存储目录，不自动打开浏览器
./target/release/dbManer --store /tmp/dbManer-test --no-open --port 3860
```

> 自动打开浏览器：macOS 使用 `open`，Windows 使用 `cmd /C start`，Linux 使用 `xdg-open`。

## 本地项目存储

默认存储目录（优先顺序）：

1. `--store <DIR>` 命令行参数；
2. 环境变量 `DBMANER_DATA_DIR`；
3. 系统应用数据目录：
   - macOS：`~/Library/Application Support/dbManer`
   - Windows：`%APPDATA%\dbManer`
   - Linux：`$XDG_DATA_HOME/dbManer` 或 `~/.local/share/dbManer`
4. 以上都不可用时回退到当前目录下的 `.dbManer-data`。

存储结构：

```text
<store>/
├── .dbmaner.lock           # 跨进程单实例文件锁（进程退出自动释放）
├── .dbmaner/
│   └── sync/               # Git 同步元数据：config.json、基线、待处理冲突与仓库缓存
├── projects/
│   └── <projectId>/
│       └── state.json      # 单项目状态：文件名、导入时间、显示名称、描述、数据库列表、表增删覆盖
└── models/
    ├── p-xxxxxxxx-0.json   # 导入时保存的原始 JSON 文件
    └── p-xxxxxxxx-1.json
```

行为说明：

- 上传前会先校验并解析 JSON；格式错误、根节点不是对象或文件为空会被拒绝，不影响已有项目。
- 文件内容与已有项目完全相同时跳过重复导入（接口返回 `created: false`），不会创建重复项目。
- 单个文件最大 **32 MB**。
- 项目模型和状态文件通过「临时文件 + `fsync` + 重命名 + 目录 `fsync`」方式原子写入；移除项目时删除对应模型文件和状态分片。一个存储目录同一时间只允许一个 dbManer 进程打开，冲突时会在启动阶段报错退出。
- 编辑项目名称、描述、数据库信息或表结构只更新该项目自己的 `state.json` 覆盖字段，不重写其他项目、也不改写已保存的原始 JSON 文件；重启后仍以状态文件中的内容为准。原始 JSON 中的 `dbConn` 只在首次导入且状态尚未记录数据库列表时用于生成初始数据库列表。
- 表结构覆盖保存在项目状态的 `schema` 字段中：`deletedTables` 记录被隐藏的原始表名，`addedTables` 记录在 dbManer 中新建的表及其字段，`tableOverrides` 记录对原始表的重命名 / 显示名称 / 分组 / 字段增删改，`addedGroups` 记录在 dbManer 中新建的分组，`groupOverrides` 记录重命名的原始分组，`deletedRelations` / `relationOverrides` 记录关联关系的删除与新增 / 编辑。新建或重命名的表名、字段名只允许字母、数字、下划线、连字符和 `$`，最长 64 个字符。
- 启动时如果某个项目的状态文件或模型文件缺失、损坏或版本不受支持，只会跳过该条目并在终端给出提示，其余项目照常加载。
- 同步提交使用本机 Git 配置的 `user.name` / `user.email` 作为改动作者，未配置时回退为 `dbManer` / `dbmaner@local`；改动历史中的作者取自提交的 author 信息。
- Git 同步的配置与元数据保存在 `<store>/.dbmaner/sync/`（`config.json`、`base/` 基线、`conflicts/` 冲突快照、`repos/` 仓库缓存）；仓库地址在保存前会校验，拒绝以 `-` 开头、包含空白或控制字符、以及 `ext::` 形式的地址。
- 项目 ID 由时间戳和计数器生成（如 `p-1a2c09ce09e-0`），所有页面路由都带有项目 ID，因此不同项目中相同的数据库 ID／表名互不干扰。

## 数据解析规则

> 导入的 JSON 文件由软件 **PDManer** 生成（常见扩展名 `.pdma.json` 或 `.json`）。

解析逻辑位于 `src/model.rs`：

| 模型 JSON 数据 | dbManer 中的含义 |
| --- | --- |
| `dbConn`（兼容 `dbConns`） | 项目下的数据库连接。通过 `profile.dataTypeSupports`、JDBC 驱动和 URL 推断引擎与主机端口。 |
| `viewGroups[].refEntities` | 左侧树中的业务分组；未归入任何分组的表进入「未分组」，没有分组时归入「全部数据表」。 |
| `entities` | 数据表；`defKey` 为物理表名，`defName` 为中文名。 |
| `entities[].fields` | 字段；`type` 为空时按数据域 `domain.applyFor` 找到 `dataTypeMapping`，再按当前数据库引擎取物理类型；长度／精度缺省时继承数据域。 |
| `entities[].indexes` | 索引；`fieldDefKey` 保存的是字段 UUID，解析为字段名后展示，并保留 `A`（升序）/ `D`（降序）。 |
| `diagrams[].canvasData.cells` | 关系图；把 `erdRelation` 连线解析为「源表.字段 → 目标表.字段」的关联关系并在对应表中双向展示。 |
| `entities[].properties` / `env` | 附加属性；过滤空值后展示在「表信息」页签。 |
| `properties.password` / `properties.username` / JDBC URL | 不进入任何输出结构。 |

其他细节：

- 所有未识别的 JSON 字段会被忽略；缺失或为 `null` 的集合／对象会按空处理。
- 模型没有任何数据库连接时，会生成一个名为模型名称的「逻辑模型」入口，保证仍可浏览表结构。
- 当模型文件包含多个数据库连接时，每个连接都会展示模型中的全部数据表（模型中的表是项目级逻辑结构，没有字段把它们归属到某一个连接），字段类型按各自引擎解析。
- 本工具只读取模型文件，不会连接真实数据库，也不会生成或执行 SQL。

## 页面路由

| 页面 | 路由 |
| --- | --- |
| 项目库首页 | `/` |
| 项目概览 | `/projects/{projectId}` |
| 数据库概览 | `/projects/{projectId}/databases/{databaseId}` |
| 数据表详情 | `/projects/{projectId}/databases/{databaseId}/tables/{tableKey}` |

上述地址均支持直接打开和刷新；未知项目、数据库、数据表或路径会显示对应的提示页面。

## 项目结构

```text
dbManer/
├── Cargo.toml
├── Cargo.lock
├── build.rs                   # 校验 web/dist 构建产物并注入 DBMANER_VERSION
├── README.md
├── src/
│   ├── main.rs                # 命令行解析、项目存储初始化、启动、自动打开浏览器
│   ├── settings.rs            # 本地设置（监听端口）读写
│   ├── model.rs               # 模型数据结构、摘要与类型映射出口
│   ├── model/
│   │   ├── raw.rs             # PDManer 原始 JSON 结构
│   │   ├── build.rs           # 模型构建、覆盖合并与新增实体
│   │   ├── engine.rs          # 引擎与 JDBC URL 解析辅助
│   │   ├── export.rs          # 导出路径：覆盖合并、凭据字段清洗
│   │   └── tests.rs           # 模型单元测试
│   ├── store.rs               # 本地项目库核心：导入、持久化、去重、移除、分片状态与单实例锁
│   ├── store/
│   │   ├── schema.rs          # 数据库、分组、表、字段、关系与索引编辑
│   │   ├── assets.rs          # 字典、域、数据类型、视图编辑
│   │   └── tests.rs           # 存储层与导出回环单元测试
│   ├── sync.rs                # Git 同步公共类型、配置、基线与同步计划
│   ├── sync/
│   │   ├── git.rs             # Git 子进程调用、仓库缓存、拉取与推送
│   │   ├── history.rs         # Git 改动历史重建与数据库/数据表语义差异
│   │   └── conflict.rs        # 字段级冲突比较、自定义合并与冲突解决
│   ├── server.rs              # Axum 路由、中间件、内嵌前端资源与运行状态
│   └── server/
│       ├── api.rs             # JSON API 处理函数
│       └── tests.rs           # HTTP 接口集成测试
├── tests/
│   └── fixtures/
│       └── sample.pdma.json   # 仅用于单元测试的样例模型
└── web/
    ├── package.json           # Vue 3 + Ant Design Vue + Vite 依赖与构建脚本
    ├── vite.config.js         # 固定产物名配置（assets/app.js、assets/app.css）
    ├── index.html             # Vite 入口页面
    ├── src/                   # Vue 组件、路由、API、状态管理与样式
    │   └── store/             # 状态容器（core.js）与模态框流程（modals.js），store.js 统一导出
    ├── tests/                 # node:test 单元测试（utils / update / store）
    └── dist/                  # 构建产物（include_str! 嵌入，随仓库提供）
        ├── index.html
        └── assets/
            ├── app.js
            └── app.css
```

## HTTP 接口

| 方法与路径 | 说明 |
| --- | --- |
| `GET /`、`GET /projects/...` | 返回内嵌单页应用，支持前端路由刷新与深链接 |
| `GET /assets/app.css`、`GET /assets/app.js` | 返回内嵌静态资源 |
| `GET /api/health` | 健康检查与项目数量 |
| `GET /api/meta` | 返回当前监听端口 `port`、版本 `version`、仓库 `repository`、后端引擎目录（`engines`：`key`、`label`、`supportKey`、`defaultDriver`）与输入长度上限（`limits`）；前端启动时加载以保持与后端单一来源一致 |
| `PUT /api/settings/port` | 修改监听端口。请求体 `{ "port": 3861 }`，端口范围 1-65535；若与当前端口相同则不重启，若被占用返回 `409`。保存后自动拉起新进程并优雅退出旧进程 |
| `GET /api/projects` | 项目库列表：每个项目的摘要（按最新导入排序，不含完整表结构） |
| `POST /api/projects` | 在项目库中新建空项目。请求体 `{ "name": "项目名", "description": "项目描述" }`（也兼容 `describe` 字段）；`name` 必填且最多 80 个字符，描述最多 300 个字符；成功返回 `201` 和 `{ project }`（新项目摘要，初始 0 个数据库、0 张表） |
| `POST /api/projects/import?filename=<name>` | 导入 JSON 项目。请求体为文件原始内容，`Content-Type` 必须为 `application/json`（否则 `415`）；若携带 `Origin` 必须与 `Host` 同源（否则 `403`）。成功返回 `201` 和 `{ created, project }`，重复内容返回 `200`、`created: false`，校验失败返回 `400`，存储失败返回 `500` |
| `GET /api/projects/{id}` | 单个项目的完整结构：`{ project, databases }` |
| `GET /api/projects/{id}/export` | 导出项目：返回与导入 JSON 同结构的完整模型文件（已合并项目 / 数据库 / 表 / 字段 / 分组等全部编辑，移除 JDBC 凭据），响应为 `application/json`，供前端按 `项目名_yyyyMMddHHmmss.json` 下载 |
| `GET /api/projects/{id}/history` | 项目 Git 改动历史：读取同步仓库中最近 60 条涉及该项目的提交（同一仓库 5 分钟内复用本地缓存不重复 fetch，同步按钮成功拉取 / 推送后同样计入该时间窗），按提交对比还原各数据库变化，返回 `{ entries, cacheAvailable, fetchedAt, refreshFailed, limit }`（`limit` 为单次返回上限，用于界面提示“仅显示前 N 条记录”）（`entries` 每条含 `hash`、`author`、`time`、`message`、`deleted`，`databases` 为 `{ id, name, exists }` 数组，`exists: false` 表示该数据库在该提交中被删除、不可跳转；`fetchedAt` 为最近一次成功 fetch 的毫秒时间戳；`refreshFailed` 表示本次刷新失败、返回的是缓存）。加 `?cacheOnly=true` 时只读本地缓存、不发起 fetch（无本地缓存时 `cacheAvailable: false`）；加 `?force=true` 忽略 TTL 强制 fetch。未配置仓库返回 `400`，Git 操作失败且无缓存返回 `500` |
| `GET /api/projects/{id}/databases/{dbId}/history` | 数据库 Git 改动历史：只返回该数据库发生变化的提交，`action` 为 `added` / `updated` / `deleted`，`tables` 为 `{ key, name, exists }` 数组（`exists: false` 表示该表在本次提交中已删除、不可跳转）；同样支持 `?cacheOnly=true` / `?force=true` 与 5 分钟 fetch TTL，返回结构一致 |
| `GET /api/projects/{id}/databases/{dbId}/tables/{tableKey}/history` | 数据表 Git 改动历史：只返回该表发生变化的提交，`changes` 为字段、索引、关联关系、表属性等最细粒度的中文改动描述；同样支持 `?cacheOnly=true` / `?force=true` 与 5 分钟 fetch TTL，返回结构一致 |
| `PATCH /api/projects/{id}` | 修改项目名称和／或描述。请求体 `{ "name": "新名称", "description": "新描述" }`；`name` 必填，`description` 可选（省略时保留原描述，空字符串表示清空）。自动去除首尾空白；空名称、名称超过 80 个字符或描述超过 300 个字符返回 `400`；成功返回 `{ project }`（更新后的项目摘要） |
| `POST /api/projects/{id}/databases` | 新增数据库。请求体与编辑数据库信息一致：`{ "name": "...", "engineKey": "mysql", "host": "...", "port": 3306, "database": "...", "driver": "..." }`；省略 `engineKey` 时默认「逻辑模型」；成功返回 `201` 和完整项目数据 `{ project, databases }` |
| `PATCH /api/projects/{id}/databases/{dbId}` | 编辑数据库名称（项目概览快捷操作）。请求体 `{ "name": "新名称" }`；其他字段（如 `engine`、`host`、`endpoint` 等）会被忽略。成功返回 `{ project, databases }` |
| `PATCH /api/projects/{id}/databases/{dbId}/info` | 编辑完整数据库信息（数据库概览页）。请求体 `{ "name": "...", "engineKey": "mysql", "host": "...", "port": 3306, "database": "...", "driver": "..." }`；`engineKey` 支持 `mysql`、`gbase`、`oracle`、`postgresql`、`sqlserver`、`dm`、`gaussdb`、`kingbase`、`sqlite`、`db2`、`maxcompute`、`hive`、`doris`、`generic`。字段类型按新引擎重新映射；`port` 可为数字、字符串或 `null`；`generic` 会清空连接信息。成功返回 `{ project, databases }` |
| `DELETE /api/projects/{id}/databases/{dbId}` | 从项目中删除数据库（保留项目数据表与原始 JSON），成功返回 `{ project, databases }` |
| `POST /api/projects/{id}/groups` | 在项目结构中新建分组。请求体 `{ "name": "分组名称" }`；`name` 必填、最长 80 个字符且同项目内不能重名；成功返回 `201` 和 `{ project, databases }` |
| `PATCH /api/projects/{id}/groups/{groupId}` | 修改分组名称。请求体 `{ "name": "新名称" }`；`name` 必填、最长 80 个字符且不能与其他分组重名；成功返回 `{ project, databases }` |
| `POST /api/projects/{id}/tables` | 在项目结构中新建一张空表。请求体 `{ "key": "表名", "name": "显示名称", "groupId": "分组 ID" }`；`key` 必填且项目内唯一，`name` 可省略，`groupId` 需要是已有分组。成功返回 `201` 和 `{ project, databases }` |
| `PATCH /api/projects/{id}/tables/{tableKey}` | 编辑表信息。请求体 `{ "key": "表名", "name": "显示名称", "groupId": "分组 ID" }`；`key` 必填且项目内唯一，可修改表名、显示名称与所属分组；成功返回 `{ project, databases }` |
| `DELETE /api/projects/{id}/tables/{tableKey}` | 删除项目中的一张表（原始表或新建表），同时移除相关关联关系；成功返回 `{ project, databases }` |
| `POST /api/projects/{id}/tables/{tableKey}/fields` | 在表中新增字段。请求体 `{ "key": "字段名", "name": "中文名称", "comment": "备注", "dataType": "VARCHAR", "length": "64", "scale": "", "primaryKey": false, "notNull": true, "autoIncrement": false, "defaultValue": "" }`；`key` 必填且表内唯一；成功返回 `201` 和 `{ project, databases }` |
| `PATCH /api/projects/{id}/tables/{tableKey}/fields/{fieldKey}` | 编辑字段（字段名、中文名称、数据类型、长度／精度、约束、默认值、备注），请求体同上；成功返回 `{ project, databases }` |
| `DELETE /api/projects/{id}/tables/{tableKey}/fields/{fieldKey}` | 删除字段；成功返回 `{ project, databases }` |
| `POST /api/projects/{id}/tables/{tableKey}/indexes`、`PATCH / DELETE .../indexes/{indexKey}` | 新增 / 编辑 / 删除索引（索引名、显示名称、唯一约束、备注、字段与升降序） |
| `POST /api/projects/{id}/dicts`、`PATCH / DELETE /api/projects/{id}/dicts/{dictId}` | 数据字典与字典条目新增 / 编辑 / 删除 |
| `POST /api/projects/{id}/domains`、`PATCH / DELETE /api/projects/{id}/domains/{domainId}` | 数据域新增 / 编辑 / 删除 |
| `POST /api/projects/{id}/data-types`、`PATCH / DELETE /api/projects/{id}/data-types/{typeId}` | 基础数据类型（数据库方言映射）新增 / 编辑 / 删除 |
| `POST /api/projects/{id}/views`、`PATCH / DELETE /api/projects/{id}/views/{viewId}` | 多表透视（视图）新增 / 编辑 / 删除 |
| `POST /api/projects/{id}/relations` | 新增关联关系。请求体 `{ "relation": "1:n", "diagram": "关系图名称", "sourceTable": "源表", "sourceField": "源字段", "targetTable": "目标表", "targetField": "目标字段" }`；源 / 目标表与字段必须存在；成功返回 `201` 和 `{ project, databases }` |
| `PATCH /api/projects/{id}/relations/{relationId}` | 编辑关联关系，请求体同上；成功返回 `{ project, databases }` |
| `DELETE /api/projects/{id}/relations/{relationId}` | 删除关联关系；成功返回 `{ project, databases }` |
| `DELETE /api/projects/{id}` | 从项目库移除项目并删除已保存的模型文件 |

数据库接口的校验规则：名称为空、包含控制字符、超过 80 个字符或与同项目内其他数据库重名（不区分英文大小写）时返回 `400`；项目或数据库不存在返回 `404`；端口非法或引擎不支持返回 `400`。

表接口的校验规则：表名 / 字段名为空、包含非法字符、超过 64 个字符、与现有表 / 字段重名（不区分英文大小写）或分组不存在时返回 `400`；项目、表或字段不存在返回 `404`。表与字段属于项目级结构，因此新增 / 删除 / 修改会反映到该项目的全部数据库。

## 测试与校验

前端构建与测试使用 Node.js `24.24.0`（见仓库根目录 `.nvmrc`，CI 与发布工作流同样固定该版本）。

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
cd web && npm ci && npm run build && npm test
```

`cargo test` 同时运行 Rust 单元测试与 `src/server.rs` 中的 HTTP 集成测试（`tower::ServiceExt::oneshot`，覆盖 `/api/meta`、安全响应头、项目生命周期与导入接口的 Content-Type / Origin 校验）；`web/tests/` 下的 Node 单元测试覆盖路由拼接、字符计数与 `/api/meta` 应用逻辑。CI 工作流（`.github/workflows/ci.yml`）在 push / PR 时运行 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked`、前端构建与 `npm test`；发布工作流依赖该检查通过。

Rust 测试覆盖：模型解析与计数、引擎类型映射、关系解析、非对象 JSON 根节点拒绝、JDBC URL 解析、空集合／`null` 容错、凭据不序列化、项目库新建空项目／导入／持久化／去重／改名与描述编辑／数据库新增（完整连接信息）与增删改／完整数据库信息编辑（多引擎切换与新增引擎往返）／分组新建、重命名与持久化／表的增删改与持久化（含分组移动、字段增删改、数据域类型保留、重命名后的索引与关联关系映射、新建空表与同名重建、表名大小写语义）／关联关系增删改与重命名同步／项目导出与重新导入往返（含逻辑数据库、零数据库、空分组、自定义关联关系、凭据与未知字段凭据清洗）／移除／分片损坏与隔离／单实例文件锁／锁中毒恢复／索引版本校验／命令行参数解析、真实 Git 仓库的推送 / 拉取 / 字段级冲突解决与项目/数据库/数据表改动历史端到端测试、HTTP 接口集成测试等。前端 `npm test` 覆盖工具函数、更新检查与 store 层（加载、导入、表编辑请求体与校验）流程。

## GitHub 发布

推送任意 Git tag 后，`.github/workflows/release.yml` 会自动构建前端和 Rust 可执行文件，并创建对应 tag 的 GitHub Release。Release 附件：

- Linux x86_64 / ARM64：`dbManer-<tag>-linux-x86_64.tar.gz`、`dbManer-<tag>-linux-arm64.tar.gz`（压缩包内为无后缀 ELF 可执行文件 `dbManer`、`dbmaner.png` 与 `dbmaner.desktop`）
- Windows x86_64 / ARM64：`dbManer-<tag>-windows-x86_64.exe`、`dbManer-<tag>-windows-arm64.exe`（直接下载的独立 `.exe`，已内嵌软件图标）
- macOS x86_64 / ARM64：`dbManer-<tag>-macos-x86_64.dmg`、`dbManer-<tag>-macos-arm64.dmg`（DMG 内包含 `dbManer.app` 及 `Applications` 快捷方式，使用 `packaging/macos/Info.plist` 和 `packaging/icons/macos/AppIcon.icns` 生成并做临时签名）

### 软件图标

三平台图标统一来自首页左上角品牌标识（深绿圆角底 + 薄荷绿 Ant Design `DatabaseOutlined` 机柜图标），权威源文件为 `packaging/icons/app.svg`，与 `web/index.html` 的浏览器标签页图标及 `/favicon.ico` 同款；运行 `python packaging/icons/generate.py` 可重新生成全部尺寸（仅依赖 Python 标准库）。

- **Windows**：`packaging/icons/windows/app.ico` 含 16/24/32/48/64/128/256 七种尺寸，由 `build.rs` 通过 `winres` 嵌入 `dbManer.exe`（MSVC 用 `rc.exe`，GNU 用 `windres`）；本地服务同时通过 `/favicon.ico` 提供同一图标。
- **macOS**：`packaging/icons/macos/AppIcon.icns` 含 16–1024 及 @2x Retina 尺寸，背景铺满画布（圆角由 macOS 系统自动裁切）；`Info.plist` 中 `CFBundleIconFile` / `CFBundleIconName` 指向 `AppIcon.icns`，发布工作流将其复制到 `dbManer.app/Contents/Resources/` 后再签名。
- **Linux**：`packaging/icons/linux/hicolor/<尺寸>x<尺寸>/apps/dbmaner.png` 提供 16–512 像素图标，遵循 freedesktop 图标主题规范，配套 `dbmaner.desktop`。手动安装桌面图标示例：

```bash
mkdir -p ~/.local/share/icons/hicolor/512x512/apps ~/.local/share/applications
cp dbmaner.png ~/.local/share/icons/hicolor/512x512/apps/dbmaner.png
cp dbmaner.desktop ~/.local/share/applications/
chmod +x dbManer
```

macOS 使用说明：`dbManer.app` 在 `Info.plist` 中声明了 `LSUIElement`，属于后台辅助应用（不在 Dock 显示图标、也不会出现图标一直弹跳）；启动后会在后台运行本地服务并自动打开浏览器。退出时在「活动监视器」中结束 `dbManer` 进程，或在终端执行 `pkill -x dbManer`。首次从网络下载的 dmg 可能带隔离属性并被 Gatekeeper 拦截（提示无法验证开发者或已损坏），可右键「打开」，或执行 `xattr -dr com.apple.quarantine /Applications/dbManer.app`。

工作流会把 tag 名称（去掉前缀 `v`）通过 `DBMANER_BUILD_VERSION` 注入 Rust 构建，`dbManer --version` 与 macOS `.app` 版本保持一致。

## 技术栈

- Rust 2021（`axum 0.8`、`tokio`、`serde` / `serde_json`）
- Vue 3 + Ant Design Vue 4 + Vue Router 4 + Vite（构建产物内嵌，运行时无外部依赖）
- 编译产物：`target/release/dbManer`
