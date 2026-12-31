# dbManer 多用户 Git 数据同步方案

> 状态：方案草案（2026-12-31）。目标读者：dbManer 维护者 / 部署管理员。
> 前提：每个用户独立安装 dbManer 客户端，客户端之间不直连；用一个 Git 仓库作为共享数据仓库。

## 1. 背景与约束

现有存储模型（见 `HANDOFF.md`、`src/store.rs`）：

```
<store>/
  projects/<projectId>/state.json    # 项目元数据 + 覆盖（databases / schema）
  models/<projectId>.json            # 原始导入的模型 JSON（原文保存）
  .dbmaner.lock                      # 跨进程单实例锁
  .<name>.tmp-<pid>-<nonce>          # atomic_write 临时文件
```

关键约束（直接决定方案设计）：

1. **原始模型可能含凭据**：`models/<id>.json` 原样保存导入文件，其中的 `dbConn` 等字段可能含 JDBC 用户名 / 密码；HANDOFF 已明确提示"纳入版本控制前需清理原始文件或加密"。
2. **存储目录有单实例文件锁**：同一路径同时只允许一个 dbManer 进程；Git 操作不得依赖该文件被同步。
3. **进程内缓存**：`ProjectStore` 在启动时一次性把 `projects/*/state.json` + `models/*.json` 读入内存；外部（如 `git pull`）改了磁盘文件后，必须重载才能生效。
4. **接口只返回整项目结构**：并发修改的冲突粒度实际是"单个项目"。
5. **项目采用分片存储**：每个项目独立目录 + 独立模型文件，不同项目的修改天然互不冲突 —— 这是能直接用 Git 同步的基础。
6. **保持单二进制、纯 Rust、无新重依赖**：倾向调用系统 `git` CLI，而不是引入 libgit2 / reqwest + TLS。

## 2. 推荐方案（方案 A）：存储目录即 Git 工作区 + 客户端内置同步器

每个用户的 `<store>` 目录就是共享数据仓库的一个本地 clone：

```
Git 私有仓库 dbmaner-data（GitHub / GitLab / 自建 Gitea）
        ▲ push / pull（HTTPS 或 SSH）
        │
   ┌────┴─────────────┐            ┌──────────────────┐
   │ 用户 A 的客户端    │            │ 用户 B 的客户端    │
   │ dbManer.exe       │            │ dbManer.exe       │
   │ <store>=clone 目录 │            │ <store>=clone 目录 │
   │ 同步器(git CLI)    │            │ 同步器(git CLI)    │
   └───────────────────┘            └──────────────────┘
```

同步器与 Web 服务跑在同一个进程内（tokio 后台任务）：

- **写后推**：任何写接口成功落盘后，通知同步器；防抖 300–800 ms 后 `git add` 受管路径 → `commit` → `pull --rebase --autostash` → `push`。
- **启动拉 & 定时拉**：进程启动、打开 store 之前先 `pull`；运行中每 60 s（可配置）以及用户点击"同步"时 `pull`。
- **热重载**：`pull` 到新提交（HEAD 变化）后调用 `ProjectStore::reload_from_disk()`，在写锁内重建内存项目列表，前端刷新。
- **离线可用**：无网络时本地提交保留在本地分支，恢复后自动 push；界面显示"待推送 N 个提交"。

### 2.1 仓库布局与 Git 配置

数据仓库与代码仓库分开（代码仓库可能是公开的，数据必须私有）：

```
dbmaner-data/
  .gitignore
  .gitattributes
  README.md
  projects/<projectId>/state.json
  models/<projectId>.json
```

`.gitignore`（仓库根目录）：

```gitignore
# 客户端本地运行态，不参与同步
.dbmaner.lock
.*.tmp-*
.dbmaner/
.DS_Store
Thumbs.db
```

`.gitattributes`：

```gitattributes
* text=auto eol=lf
*.json text eol=lf
```

配套的写入侧小改动：

- `state.json` 与脱敏后的 `models/*.json` 统一以 LF、pretty JSON、末尾换行写出，保证各平台 diff 稳定、行级 3-way merge 可用。
- 项目 ID 是目录名 / 文件名，重命名项目不改 ID，Git 中表现为同路径内容修改，不产生重命名冲突。

### 2.2 安全设计（必须先落地）

1. **导入即脱敏**：在原始模型落盘前，复用 `src/model/export.rs` 的 `strip_sensitive_fields()`（目前为私有函数，提取为 `pub(crate)` 放到 `model` 模块）清洗 `models/<id>.json`。导出回环测试已证明脱敏后的 JSON 能正常解析和重建模型；JDBC 用户名 / 密码不再进入磁盘，也就永远不会进入 Git 历史。
   - 与"原始 JSON 不改写"的旧约束冲突：需更新 HANDOFF / README 为"本地保留脱敏后的原始模型；导出同样不含凭据"。若业务上必须留未脱敏原文件，只能存放在 `local/` 之类被 `.gitignore` 的本地目录，不参与同步。
2. **仓库私有 + 最小权限**：每个用户一个 fine-grained PAT（仅对该数据仓库 `Contents: Read and write`）或各自 SSH key；Token 放系统凭据管理器或环境变量 `DBMANER_GIT_TOKEN`，不写入仓库内配置，不打印到日志。
3. **`state.json` 仅含结构元数据**（数据库名 / 主机 / 端口 / 驱动 / 表结构），无密码；但主机名、库名、表结构仍属敏感信息，因此仓库必须私有。
4. **仓库保护**：开启"禁止 force push / 禁止删除分支"，保留完整提交历史（Git 本身就是审计日志：谁在何时改了哪个项目）。
5. 可选增强：对 `models/` 额外做客户端加密（age / git-crypt）——密钥分发与冲突处理复杂，除非合规强制，不建议一期做。

### 2.3 提交规范

- 一次写操作（或同一项目 800 ms 内的连续写）合并为一次 commit；只 stage `projects/`、`models/`，不 stage 其他路径。
- 作者身份来自本机配置：`user.name = "张三 (dbManer)"`、`user.email = zhangsan@corp`。
- 提交信息模板：
  ```
  dbManer: 修改项目「订单系统」 (p-xxxx)
  action: update-table
  device: DESKTOP-ABC / 张三
  ```
- 可通过 `git log -- projects/<id>/state.json` 精确追溯单个项目历史与回滚。

### 2.4 同步算法

```
onMutation(projectId):
    enqueue(projectId) → debounce → commit local changes
    → pushWithRebase()

pushWithRebase():
    for attempt in 1..=3:
        run: git pull --rebase --autostash   (先 rebase 到 origin/main)
        if rebase conflict:
            git rebase --abort
            writeConflictStatus(files)
            keep local commits; notify UI; return Conflict
        run: git push
        if ok: writeSyncStatus(ok); if HEAD changed since load → reload store
        else: backoff(2^attempt * 1s); continue
```

各场景行为：

| 场景 | 结果 |
|---|---|
| A、B 改不同项目 | 不同文件 → rebase 自动干净合并，双双推送成功 |
| A、B 改同一项目的不同表/字段/数据库 | `state.json` pretty JSON 行级三路合并，多数情况自动合并成功 |
| A、B 改同一项目的同一行/同一数组邻近位置 | Git 文本冲突 → 中止 rebase、保留本地提交与远端提交，进入"冲突"状态，等待用户选择 |
| 离线修改 | 本地提交排队，联网后自动 `pull --rebase && push` |
| 远端删除项目 | `pull` 后目录/文件消失 → 重载后项目从列表移除 |
| 项目被重命名 | ID 不变，路径不变，正常合并 |

### 2.5 冲突处理与用户体验

- 冲突不是错误丢数据：本地提交保留、远端提交在 `origin/main`，仅暂停自动同步。写 `.dbmaner/sync-status.json`（本地，不同步）记录：`state: "conflict" | "ok" | "pending" | "offline"`、冲突文件列表、本地/远端 SHA、最近同步时间。
- 前端顶部状态条展示同步状态（绿点：已同步；黄点：待推送/离线；红点：冲突），点击可"立即同步"。
- 冲突二选一（不需要用户会 Git）：
  - "以我的为准"：`git checkout --ours` 冲突文件 → 继续 rebase → push（会覆盖对方在该文件的修改，需二次确认）；
  - "以远端为准"：`git checkout --theirs` → 继续 rebase → push；
  - "稍后处理"：保持冲突状态，应用仍可本地只读/继续编辑（继续编辑会累积本地提交）。
- 可选进阶（二期）：项目级租约 `locks/<projectId>.lock`，编辑前先 push 空提交占锁、TTL 过期释放，减少同项目并发冲突；对内部小团队可先不做。

### 2.6 客户端配置与命令

本机配置文件（不在数据仓库内）：

- macOS：`~/Library/Application Support/dbManer/sync.json`
- Windows：`%APPDATA%\dbManer\sync.json`
- Linux：`$XDG_CONFIG_HOME/dbManer/sync.json`

```json
{
  "repo": "git@github.com:org/dbmaner-data.git",
  "branch": "main",
  "userName": "张三",
  "userEmail": "zhangsan@corp",
  "pollIntervalSecs": 60
}
```

CLI 设计（挂在现有 `dbManer` 可执行文件上）：

```bash
dbManer sync init --repo <url> --name 张三          # 新用户：clone 到默认 store 并写配置
dbManer sync init --repo <url> --name 张三 --store D:/data/dbmaner   # 指定目录
dbManer --sync                                      # 启动服务并启用自动同步（启动先 pull）
dbManer sync status                                 # 查看状态/冲突
dbManer sync now                                    # 立即 pull + push
dbManer sync resolve --ours | --theirs              # 解决冲突
```

前置依赖：客户端机器需有 `git`（macOS 随 Xcode CLT、Linux 装 git、Windows 可随安装包附带便携版 MinGit，约 50 MB，或要求用户自行安装 Git）。同步器只做 `git` CLI 调用，不新增 Rust 依赖，二进制体积不变。

### 2.7 HTTP API 与前端

- `GET /api/sync/status` → `{ enabled, state, pendingCommits, lastPullAt, lastPushAt, conflictFiles, remote }`
- `POST /api/sync/now` → 立即执行一次 pull + push，返回结果
- `POST /api/sync/resolve`（`{ choice: "ours" | "theirs" }`）→ 仅冲突状态可用
- 前端在顶栏显示状态点 / 冲突横幅；冲突时弹窗三选一。

## 3. 代码改动清单

| 模块 | 改动 |
|---|---|
| `src/model/export.rs` / `src/model.rs` | 暴露 `strip_sensitive_fields` 或新增 `sanitize_model_json(&str) -> Result<String>` 供导入与导出共用 |
| `src/store.rs` | ① 导入时把脱敏后的原文写入 `models/<id>.json`；② JSON 输出加尾随换行；③ 新增 `reload_from_disk()`（重建内存列表，保留单实例锁）；④ 写操作完成回调 / Notify 钩子供同步器监听 |
| `src/sync.rs`（新增） | 配置读写、`git` CLI 封装（add/commit/pull --rebase/push/status/冲突检测/abort/checkout ours|theirs）、防抖合并、重试退避、状态文件写入、后台 tokio 定时任务 |
| `src/main.rs` | 新增 `sync` 子命令与 `--sync` 参数；启动顺序：读配置 → pull（必要时）→ `ProjectStore::open` → 启动 server + 同步任务 |
| `src/server.rs` | `/api/sync/*` 路由；`AppState` 持有同步器句柄 |
| `web/src/` | 顶栏同步状态组件、冲突提示条与解决弹窗、手动同步按钮 |
| 文档 | README 增加"多用户 Git 同步"章节与初始仓库创建步骤；HANDOFF 更新存储说明（脱敏原文、同步器、热重载） |
| 测试 | 用临时裸仓库（`file://`）做集成测试：两用户改不同项目自动合并；同项目冲突检测与 `--ours/--theirs` 解决；离线提交后补推；远端删除传播；导入文件脱敏断言（Git 历史中无 password/username 键） |

### 分期建议

- **P0（安全前置，独立可交付）**：导入脱敏 + 尾随换行 + `reload_from_disk()`；即使不上同步器也建议先做。
- **P1（手动同步闭环）**：仓库布局、配置、`sync init/now/status`、启动前 pull；用户可半手动使用（改完点同步）。
- **P2（自动同步 + 热重载）**：写后防抖推送、定时拉取、状态 API 与前端状态条。
- **P3（体验强化）**：冲突二选一 UI、项目级租约、历史回溯页面。

## 4. 备选方案

**方案 B：以"导出 JSON"为同步单元**
同步仓库里每个项目只存一个文件 `projects/<id>.json`（`export_model_json` 的产物，天然脱敏、与导入格式一致）；另用 `index.json` 记录项目 ID 映射。
优点：仓库里完全没有原始模型、diff 更干净、与现有导入导出逻辑一致；缺点：每次修改都重写整个项目文件（大模型 diff 大）、同项目并发必然整文件冲突、需要处理稳定 ID 映射与本地 schema 覆盖层。适合安全要求高、并发写少的场景。

**方案 C：纯 GitHub API（不装 Git）**
用 GitHub Git Data API（blobs/trees/commits/refs）在 Rust 内直接读写仓库，以 ref 的 SHA 做乐观锁。优点：用户零 Git 依赖；缺点：新增 HTTP+TLS 依赖（二进制变大）、只支持 GitHub、需要自己实现 rebase/合并逻辑。作为 P3 可选的"无 Git 客户端"形态。

## 5. 风险与边界

- **仓库体积**：GitHub 单文件上限 100 MB，导入文件上限 32 MB，够用；但每次编辑产生新 blob，长期历史会膨胀，建议每年归档/重建历史或定期 `git gc`；不建议用 Git LFS（会增加客户端配置与合并复杂度）。
- **同项目高频并发**：文本三路合并可能把两边对同一数组的追加做成冲突；内部小团队可约定"同一时间只让一个人编辑某个项目"，或启用租约机制。
- **权限粒度只有仓库级**：Git 方案无法做到"某用户只能看某项目"；若后续需要项目级 ACL，需改用带服务端的方案（Git 仓库仍可作为备份/审计）。
- **网络可达性**：国内访问 GitHub 可能不稳定，可换 Gitee / 自建 Gitea / GitLab；同步器只依赖标准 `git` 命令，切换远端只改配置。
- **冲突误操作**："以我的为准"会覆盖他人修改，必须二次确认；被覆盖内容仍可从 Git 历史找回（若尚未被 force push 清除）。
- **单实例锁与同步**：`.dbmaner.lock` 属于本地运行态，已在 `.gitignore` 排除；不要在客户端之间同步该文件。
