/* ==========================================================================
   DBV · 数据库结构浏览器 — frontend application
   No build step, no external dependencies.  All dynamic strings are escaped.
   ========================================================================== */

(() => {
  'use strict';

  // ---------------------------------------------------------------------------
  // Icons (inline SVG, Lucide-style line icons)
  // ---------------------------------------------------------------------------

  const ICONS = {
    database:
      '<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v6c0 1.7 3.6 3 8 3s8-1.3 8-3V5"/><path d="M4 11v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/>',
    chevronRight: '<path d="m9 18 6-6-6-6"/>',
    folder:
      '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/>',
    table: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M9 4v16"/>',
    columns: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16M15 4v16"/>',
    key: '<circle cx="8" cy="15" r="4"/><path d="m11 12 8-8M16 7l3 3M13 10l2 2"/>',
    list: '<path d="M8 6h12M8 12h12M8 18h12"/><path d="M4 6h.01M4 12h.01M4 18h.01"/>',
    link:
      '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
    search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
    x: '<path d="M18 6 6 18M6 6l12 12"/>',
    copy:
      '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>',
    arrowRight: '<path d="M5 12h14M13 6l6 6-6 6"/>',
    arrowLeft: '<path d="M19 12H5M11 18l-6-6 6-6"/>',
    arrowUp: '<path d="M12 19V5M6 11l6-6 6 6"/>',
    arrowDown: '<path d="M12 5v14M6 13l6 6 6-6"/>',
    lock: '<rect x="4" y="10" width="16" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>',
    server:
      '<rect x="3" y="4" width="18" height="6" rx="2"/><rect x="3" y="14" width="18" height="6" rx="2"/><path d="M7 7h.01M7 17h.01"/>',
    file:
      '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6"/>',
    calendar: '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M16 3v4M8 3v4M3 10h18"/>',
    clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
    menu: '<path d="M4 7h16M4 12h16M4 17h16"/>',
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',
    check: '<path d="m5 12 4.5 4.5L19 7"/>',
    alert:
      '<path d="M12 3 2.8 19a1.5 1.5 0 0 0 1.3 2.2h15.8a1.5 1.5 0 0 0 1.3-2.2L12 3Z"/><path d="M12 9v5M12 17.5h.01"/>',
    grid:
      '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>',
    chevronsDown: '<path d="m7 6 5 5 5-5M7 13l5 5 5-5"/>',
    chevronsUp: '<path d="m7 11 5-5 5 5M7 18l5-5 5 5"/>',
    flow:
      '<rect x="3" y="4" width="6" height="5" rx="1.5"/><rect x="15" y="15" width="6" height="5" rx="1.5"/><path d="M9 6.5h3a3 3 0 0 1 3 3V15"/>',
    layers: '<path d="m12 3 9 5-9 5-9-5 9-5Z"/><path d="m3 12 9 5 9-5"/><path d="m3 16 9 5 9-5"/>',
    refresh: '<path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/>',
    upload:
      '<path d="M12 15V4M7.5 8.5 12 4l4.5 4.5"/><path d="M4 15v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3"/>',
    trash:
      '<path d="M4 7h16M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2M6 7l1 13a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1l1-13M10 11v6M14 11v6"/>',
    box: '<path d="m12 3 8 4.5v9L12 21l-8-4.5v-9L12 3Z"/><path d="m4 7.5 8 4.5 8-4.5M12 12v9"/>',
    pencil:
      '<path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
  };

  const ENGINE_OPTIONS = [
    { key: 'mysql', label: 'MySQL', driver: 'com.mysql.cj.jdbc.Driver' },
    { key: 'gbase', label: 'GBase 8s', driver: 'com.gbasedbt.jdbc.Driver' },
    { key: 'oracle', label: 'Oracle', driver: 'oracle.jdbc.OracleDriver' },
    { key: 'postgresql', label: 'PostgreSQL', driver: 'org.postgresql.Driver' },
    {
      key: 'sqlserver',
      label: 'SQL Server',
      driver: 'com.microsoft.sqlserver.jdbc.SQLServerDriver',
    },
    { key: 'dm', label: '达梦 DM', driver: 'dm.jdbc.driver.DmDriver' },
    { key: 'gaussdb', label: 'GaussDB', driver: 'com.huawei.gaussdb.jdbc.Driver' },
    { key: 'kingbase', label: 'KingbaseES', driver: 'com.kingbase8.Driver' },
    { key: 'sqlite', label: 'SQLite', driver: 'org.sqlite.JDBC' },
    { key: 'generic', label: '逻辑模型（不绑定连接）', driver: '' },
  ];

  function engineOption(key, fallbackLabel = '') {
    return (
      ENGINE_OPTIONS.find((option) => option.key === key) || {
        key,
        label: fallbackLabel || key,
        driver: '',
      }
    );
  }

  function icon(name, extraClass = '') {
    const body = ICONS[name] || ICONS.info;
    const className = `icon${extraClass ? ` ${extraClass}` : ''}`;
    return `<svg class="${className}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${body}</svg>`;
  }

  // ---------------------------------------------------------------------------
  // Small helpers
  // ---------------------------------------------------------------------------

  const ESCAPES = {
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    '"': '&quot;',
    "'": '&#39;',
  };

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, (ch) => ESCAPES[ch]);
  }

  function normalize(value) {
    return String(value == null ? '' : value).toLowerCase().trim();
  }

  function formatCount(value) {
    const number = Number(value || 0);
    return Number.isFinite(number) ? number.toLocaleString('zh-CN') : String(value || 0);
  }

  function pad2(value) {
    return String(value).padStart(2, '0');
  }

  function parseDateParts(raw) {
    const match = String(raw || '')
      .trim()
      .match(/^(\d{4})[-/](\d{1,2})[-/](\d{1,2})(?:[ T](\d{1,2}):(\d{1,2})(?::(\d{1,2}))?)?/);
    if (!match) return null;
    return {
      year: match[1],
      month: pad2(match[2]),
      day: pad2(match[3]),
      hour: match[4] != null ? pad2(match[4]) : null,
      minute: match[5] != null ? pad2(match[5]) : null,
    };
  }

  function formatDate(raw) {
    const parts = parseDateParts(raw);
    return parts ? `${parts.year}-${parts.month}-${parts.day}` : String(raw || '—');
  }

  function formatDateTime(raw) {
    const parts = parseDateParts(raw);
    if (!parts) return String(raw || '—');
    const date = `${parts.year}-${parts.month}-${parts.day}`;
    return parts.hour != null ? `${date} ${parts.hour}:${parts.minute}` : date;
  }

  /** Formats either an epoch-milliseconds number or a date string in local time. */
  function formatTimestamp(value) {
    if (value == null || value === '') return '—';
    const text = String(value);
    if (typeof value === 'number' || /^\d{10,}$/.test(text)) {
      const date = new Date(Number(value));
      if (!Number.isNaN(date.getTime())) {
        return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())} ${pad2(
          date.getHours()
        )}:${pad2(date.getMinutes())}`;
      }
    }
    return formatDateTime(value);
  }

  function engineClassFor(key) {
    const slug = String(key || 'generic')
      .toLowerCase()
      .replace(/[^a-z0-9_-]/g, '');
    return `engine--${slug || 'generic'}`;
  }

  function engineMark() {
    return `<div class="engine-mark">${icon('database')}</div>`;
  }

  function projectUrl(projectId) {
    return `/projects/${encodeURIComponent(projectId)}`;
  }

  function dbUrl(projectId, dbId) {
    return `/projects/${encodeURIComponent(projectId)}/databases/${encodeURIComponent(dbId)}`;
  }

  function tableUrl(projectId, dbId, tableKey) {
    return `/projects/${encodeURIComponent(projectId)}/databases/${encodeURIComponent(
      dbId
    )}/tables/${encodeURIComponent(tableKey)}`;
  }

  function safeDecode(value) {
    try {
      return decodeURIComponent(value);
    } catch (_error) {
      return value;
    }
  }

  function findTable(db, key) {
    for (const group of db.groups || []) {
      for (const table of group.tables || []) {
        if (table.key === key) return table;
      }
    }
    return null;
  }

  function relatedRelations(db, tableKey) {
    return (db.relations || []).filter(
      (relation) => relation.sourceTable === tableKey || relation.targetTable === tableKey
    );
  }

  // ---------------------------------------------------------------------------
  // State
  // ---------------------------------------------------------------------------

  class ApiError extends Error {
    constructor(message, status) {
      super(message);
      this.name = 'ApiError';
      this.status = status;
    }
  }

  const state = {
    route: { name: 'init' },
    home: { status: 'idle', projects: [], error: '' },
    project: { status: 'idle', id: null, data: null, error: '', notFound: false },
    projectCache: new Map(),
    /** null or { active, total, done, currentName, imported, duplicates, errors: [{file,message}], finished } */
    import: null,
    /**
     * null or a modal state object:
     * - { type: 'delete-project', projectId, projectName, busy, error, returnFocus }
     * - { type: 'database-form', mode: 'add'|'edit', projectId, databaseId, value, busy, error, returnFocus }
     * - { type: 'delete-database', projectId, databaseId, databaseName, projectName, busy, error, returnFocus }
     */
    modal: null,
    /** null or { projectId, value, description, busy, error } — inline edit on the project overview page */
    rename: null,
    ui: {
      sidebarOpen: false,
      collapsedGroups: new Set(),
      rootCollapsed: false,
      search: '',
      searchCollapsedGroups: new Set(),
      searchRootCollapsed: false,
      activeTab: 'fields',
      fieldSearch: '',
    },
  };

  let pendingTreeScroll = null;

  function resetUiForDatabase() {
    state.ui.sidebarOpen = false;
    state.ui.collapsedGroups = new Set();
    state.ui.rootCollapsed = false;
    state.ui.search = '';
    state.ui.searchCollapsedGroups = new Set();
    state.ui.searchRootCollapsed = false;
    state.ui.activeTab = 'fields';
    state.ui.fieldSearch = '';
  }

  function isSearching() {
    return state.ui.search.trim().length > 0;
  }

  function currentProjectId() {
    if (state.route && state.route.pid) return state.route.pid;
    return state.project.data && state.project.data.project ? state.project.data.project.id : '';
  }

  function currentDb() {
    const payload = state.project.data;
    if (!payload || state.route.name !== 'detail') return null;
    return (payload.databases || []).find((db) => db.id === state.route.dbId) || null;
  }

  function currentTable() {
    const db = currentDb();
    if (!db || !state.route.tableKey) return null;
    return findTable(db, state.route.tableKey);
  }

  // ---------------------------------------------------------------------------
  // Modal
  // ---------------------------------------------------------------------------

  function renderModal() {
    const root = document.getElementById('modal-root');
    if (!root) return;
    const modal = state.modal;
    if (!modal) {
      root.innerHTML = '';
      document.body.classList.remove('modal-open');
      return;
    }

    let html = '';

    if (modal.type === 'delete-project') {
      html = `<div class="modal-backdrop">
        <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="modal-title" aria-describedby="modal-desc">
          <div class="modal-icon">${icon('trash')}</div>
          <h2 id="modal-title">移除项目？</h2>
          <p id="modal-desc">确定要从本地项目库移除「<strong>${esc(
            modal.projectName
          )}</strong>」吗？该项目的模型文件与导入记录将被删除，此操作无法撤销。</p>
          ${
            modal.error
              ? `<div class="modal-error" role="alert">${icon('alert')}<span>${esc(modal.error)}</span></div>`
              : ''
          }
          <div class="modal-actions">
            <button type="button" class="btn btn-secondary" data-action="modal-cancel" ${
              modal.busy ? 'disabled' : ''
            }>取消</button>
            <button type="button" class="btn btn-danger" data-action="modal-confirm-delete" ${
              modal.busy ? 'disabled' : ''
            }>${icon('trash')}${modal.busy ? '正在移除…' : '移除项目'}</button>
          </div>
        </div>
      </div>`;
    } else if (modal.type === 'database-form') {
      const isEdit = modal.mode === 'edit';
      html = `<div class="modal-backdrop">
        <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="modal-title" aria-describedby="modal-desc">
          <div class="modal-icon is-accent">${icon(isEdit ? 'pencil' : 'plus')}</div>
          <h2 id="modal-title">${isEdit ? '编辑数据库名称' : '新增数据库'}</h2>
          <p id="modal-desc">${
            isEdit
              ? '只能修改数据库名称；该数据库的引擎、连接地址等信息保持不变。'
              : '只需填写数据库名称。新增的数据库会作为逻辑数据库，展示当前项目的全部数据表结构。'
          }</p>
          <form class="modal-form" id="database-form" novalidate>
            <div class="edit-form-field">
              <label for="database-name-input">数据库名称</label>
              <input id="database-name-input" class="modal-input" name="name" type="text" maxlength="80" value="${esc(
                modal.value || ''
              )}" placeholder="输入数据库名称" autocomplete="off" spellcheck="false" aria-invalid="${
                modal.error ? 'true' : 'false'
              }" ${modal.busy ? 'disabled' : ''} />
            </div>
            ${
              modal.error
                ? `<div class="modal-error" role="alert">${icon('alert')}<span>${esc(
                    modal.error
                  )}</span></div>`
                : ''
            }
            <div class="modal-actions">
              <button type="button" class="btn btn-secondary" data-action="modal-cancel" ${
                modal.busy ? 'disabled' : ''
              }>取消</button>
              <button type="submit" class="btn btn-primary" ${
                modal.busy ? 'disabled' : ''
              }>${
                modal.busy
                  ? isEdit
                    ? '保存中…'
                    : '添加中…'
                  : isEdit
                    ? '保存'
                    : '添加数据库'
              }</button>
            </div>
          </form>
        </div>
      </div>`;
    } else if (modal.type === 'delete-database') {
      html = `<div class="modal-backdrop">
        <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="modal-title" aria-describedby="modal-desc">
          <div class="modal-icon">${icon('trash')}</div>
          <h2 id="modal-title">删除数据库？</h2>
          <p id="modal-desc">确定要从项目「<strong>${esc(
            modal.projectName
          )}</strong>」中删除数据库「<strong>${esc(
            modal.databaseName
          )}</strong>」吗？该项目的全部数据表会保留，原始 JSON 文件不会被修改。</p>
          ${
            modal.error
              ? `<div class="modal-error" role="alert">${icon('alert')}<span>${esc(modal.error)}</span></div>`
              : ''
          }
          <div class="modal-actions">
            <button type="button" class="btn btn-secondary" data-action="modal-cancel" ${
              modal.busy ? 'disabled' : ''
            }>取消</button>
            <button type="button" class="btn btn-danger" data-action="modal-confirm-database-delete" ${
              modal.busy ? 'disabled' : ''
            }>${icon('trash')}${modal.busy ? '正在删除…' : '删除数据库'}</button>
          </div>
        </div>
      </div>`;
    } else if (modal.type === 'database-info') {
      const currentOption = engineOption(modal.engineKey, modal.engineLabel || modal.engineKey);
      const options = ENGINE_OPTIONS.slice();
      if (!options.some((option) => option.key === currentOption.key)) {
        options.unshift({
          key: currentOption.key,
          label: `${currentOption.label}（当前）`,
          driver: currentOption.driver,
        });
      }
      const engineOptions = options
        .map(
          (option) =>
            `<option value="${esc(option.key)}"${
              option.key === modal.engineKey ? ' selected' : ''
            }>${esc(option.label)}</option>`
        )
        .join('');
      const isGeneric = modal.engineKey === 'generic';
      const connectionDisabled = modal.busy || isGeneric ? 'disabled' : '';
      const formDisabled = modal.busy ? 'disabled' : '';

      html = `<div class="modal-backdrop">
        <div class="modal-card modal-card--wide" role="dialog" aria-modal="true" aria-labelledby="modal-title" aria-describedby="modal-desc">
          <div class="modal-icon is-accent">${icon('pencil')}</div>
          <h2 id="modal-title">编辑数据库信息</h2>
          <p id="modal-desc">修改数据库名称、引擎与连接信息。字段类型会按所选引擎重新映射；选择「逻辑模型」时不绑定真实连接。</p>
          <form class="modal-form" id="database-info-form" novalidate>
            <div class="modal-grid">
              <div class="edit-form-field">
                <label for="db-info-name">数据库名称</label>
                <input id="db-info-name" class="modal-input" name="name" type="text" maxlength="80" value="${esc(
                  modal.name
                )}" placeholder="输入数据库名称" autocomplete="off" spellcheck="false" aria-invalid="${
                  modal.error ? 'true' : 'false'
                }" ${formDisabled} />
              </div>
              <div class="edit-form-field">
                <label for="db-info-engine">数据库引擎</label>
                <select id="db-info-engine" class="modal-input modal-select" name="engineKey" ${formDisabled}>${engineOptions}</select>
              </div>
              <div class="edit-form-field">
                <label for="db-info-host">主机地址</label>
                <input id="db-info-host" class="modal-input" name="host" type="text" maxlength="255" value="${esc(
                  modal.host
                )}" placeholder="例如：127.0.0.1" autocomplete="off" spellcheck="false" ${connectionDisabled} />
              </div>
              <div class="edit-form-field">
                <label for="db-info-port">端口</label>
                <input id="db-info-port" class="modal-input" name="port" type="text" inputmode="numeric" maxlength="5" value="${esc(
                  modal.port
                )}" placeholder="例如：3306" autocomplete="off" ${connectionDisabled} />
              </div>
              <div class="edit-form-field">
                <label for="db-info-database">数据库名</label>
                <input id="db-info-database" class="modal-input" name="database" type="text" maxlength="128" value="${esc(
                  modal.database
                )}" placeholder="例如：hpms" autocomplete="off" spellcheck="false" ${connectionDisabled} />
              </div>
              <div class="edit-form-field modal-field-wide">
                <label for="db-info-driver">JDBC 驱动</label>
                <input id="db-info-driver" class="modal-input" name="driver" type="text" maxlength="255" value="${esc(
                  modal.driver
                )}" placeholder="例如：com.mysql.cj.jdbc.Driver" autocomplete="off" spellcheck="false" ${connectionDisabled} />
              </div>
            </div>
            ${
              isGeneric
                ? `<div class="modal-form-note">${icon(
                    'info'
                  )}<span>「逻辑模型」仅用于展示结构，不保存主机地址、端口、数据库名和 JDBC 驱动。</span></div>`
                : ''
            }
            ${
              modal.error
                ? `<div class="modal-error" role="alert">${icon('alert')}<span>${esc(
                    modal.error
                  )}</span></div>`
                : ''
            }
            <div class="modal-actions">
              <button type="button" class="btn btn-secondary" data-action="modal-cancel" ${
                modal.busy ? 'disabled' : ''
              }>取消</button>
              <button type="submit" class="btn btn-primary" ${
                modal.busy ? 'disabled' : ''
              }>${modal.busy ? '保存中…' : '保存'}</button>
            </div>
          </form>
        </div>
      </div>`;
    } else if (modal.type === 'table-form') {
      const payload = state.project.data;
      const db =
        payload && Array.isArray(payload.databases)
          ? payload.databases.find((item) => item.id === modal.databaseId)
          : null;
      const groups = db && Array.isArray(db.groups) ? db.groups : [];
      const groupOptions = groups.length
        ? groups
            .map(
              (group) =>
                `<option value="${esc(group.id)}"${
                  group.id === modal.groupId ? ' selected' : ''
                }>${esc(group.name)}（${group.tableCount} 张表）</option>`
            )
            .join('')
        : '<option value="">全部数据表</option>';

      html = `<div class="modal-backdrop">
        <div class="modal-card modal-card--wide" role="dialog" aria-modal="true" aria-labelledby="modal-title" aria-describedby="modal-desc">
          <div class="modal-icon is-accent">${icon('plus')}</div>
          <h2 id="modal-title">新建表</h2>
          <p id="modal-desc">新表会加入当前项目的所有数据库，创建后表内暂无字段。原始 JSON 文件不会被修改。</p>
          <form class="modal-form" id="table-form" novalidate>
            <div class="edit-form-field">
              <label for="table-key-input">表名</label>
              <input id="table-key-input" class="modal-input" name="key" type="text" maxlength="64" value="${esc(
                modal.key
              )}" placeholder="例如：inspection_report" autocomplete="off" spellcheck="false" aria-invalid="${
                modal.error ? 'true' : 'false'
              }" ${modal.busy ? 'disabled' : ''} />
              <div class="modal-hint">必填，最长 64 个字符，只能包含字母、数字、下划线、连字符或 $。</div>
            </div>
            <div class="edit-form-field">
              <label for="table-name-input">显示名称（可选）</label>
              <input id="table-name-input" class="modal-input" name="name" type="text" maxlength="80" value="${esc(
                modal.name
              )}" placeholder="例如：巡检报表" autocomplete="off" spellcheck="false" ${
                modal.busy ? 'disabled' : ''
              } />
            </div>
            <div class="edit-form-field">
              <label for="table-group-select">所属分组</label>
              <select id="table-group-select" class="modal-input modal-select" name="groupId" ${
                modal.busy ? 'disabled' : ''
              }>${groupOptions}</select>
            </div>
            ${
              modal.error
                ? `<div class="modal-error" role="alert">${icon('alert')}<span>${esc(
                    modal.error
                  )}</span></div>`
                : ''
            }
            <div class="modal-actions">
              <button type="button" class="btn btn-secondary" data-action="modal-cancel" ${
                modal.busy ? 'disabled' : ''
              }>取消</button>
              <button type="submit" class="btn btn-primary" ${
                modal.busy ? 'disabled' : ''
              }>${modal.busy ? '创建中…' : '创建表'}</button>
            </div>
          </form>
        </div>
      </div>`;
    } else if (modal.type === 'delete-table') {
      const nameText = modal.tableName
        ? `（${esc(modal.tableName)}）`
        : '';
      const groupText = modal.groupName
        ? `，所属分组「${esc(modal.groupName)}」`
        : '';
      html = `<div class="modal-backdrop">
        <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="modal-title" aria-describedby="modal-desc">
          <div class="modal-icon">${icon('trash')}</div>
          <h2 id="modal-title">删除数据表？</h2>
          <p id="modal-desc">确定要从项目「<strong>${esc(
            modal.projectName
          )}</strong>」中删除数据表「<strong>${esc(
            modal.tableKey
          )}</strong>${nameText}」吗${groupText}？该表的字段、索引会一并移除，并同步影响该项目下的所有数据库；原始 JSON 文件不会被修改。</p>
          ${
            modal.error
              ? `<div class="modal-error" role="alert">${icon('alert')}<span>${esc(modal.error)}</span></div>`
              : ''
          }
          <div class="modal-actions">
            <button type="button" class="btn btn-secondary" data-action="modal-cancel" ${
              modal.busy ? 'disabled' : ''
            }>取消</button>
            <button type="button" class="btn btn-danger" data-action="modal-confirm-table-delete" ${
              modal.busy ? 'disabled' : ''
            }>${icon('trash')}${modal.busy ? '正在删除…' : '删除表'}</button>
          </div>
        </div>
      </div>`;
    }

    root.innerHTML = html;
    document.body.classList.toggle('modal-open', Boolean(html));
  }

  function openDeleteModal(projectId, projectName) {
    state.modal = {
      type: 'delete-project',
      projectId,
      projectName,
      busy: false,
      error: '',
      returnFocus: document.activeElement instanceof HTMLElement ? document.activeElement : null,
    };
    renderModal();
    const cancel = document.querySelector('#modal-root [data-action="modal-cancel"]');
    if (cancel) cancel.focus({ preventScroll: true });
  }

  function closeModal({ restoreFocus = true } = {}) {
    const modal = state.modal;
    if (!modal || modal.busy) return;
    state.modal = null;
    renderModal();
    if (restoreFocus && modal.returnFocus && modal.returnFocus.isConnected) {
      modal.returnFocus.focus({ preventScroll: true });
    }
  }

  async function confirmDeleteProject() {
    const modal = state.modal;
    if (!modal || modal.busy) return;
    const { projectId, projectName } = modal;
    state.modal = { ...modal, busy: true, error: '' };
    renderModal();
    const confirmButton = document.querySelector('#modal-root [data-action="modal-confirm-delete"]');
    if (confirmButton) confirmButton.focus({ preventScroll: true });

    try {
      await apiDelete(`/api/projects/${encodeURIComponent(projectId)}`);
      state.modal = null;
      renderModal();
      if (state.rename && state.rename.projectId === projectId) state.rename = null;
      state.projectCache.delete(projectId);
      if (state.project.id === projectId) {
        state.project = { status: 'idle', id: null, data: null, error: '', notFound: false };
      }
      state.home.projects = (state.home.projects || []).filter((p) => p.id !== projectId);
      showToast(`已移除项目「${projectName}」`);

      if (state.route.name === 'home') {
        render();
        const fallback = document.querySelector('[data-action="trigger-import"]');
        if (fallback) fallback.focus({ preventScroll: true });
      } else if (state.route.pid === projectId) {
        navigate('/', { replace: true });
      } else {
        render();
      }
    } catch (error) {
      state.modal = { ...modal, busy: false, error: error && error.message ? error.message : '移除失败。' };
      renderModal();
      const cancel = document.querySelector('#modal-root [data-action="modal-cancel"]');
      if (cancel) cancel.focus({ preventScroll: true });
    }
  }

  // ---------------------------------------------------------------------------
  // Database CRUD on the project overview page (name is the only editable field)
  // ---------------------------------------------------------------------------

  function applyProjectPayload(payload) {
    if (!payload || !payload.project) return;
    const projectId = payload.project.id;
    state.projectCache.set(projectId, payload);
    if (state.project.id === projectId) {
      state.project = { status: 'ready', id: projectId, data: payload, error: '', notFound: false };
    }
    const databases = (payload.databases || []).map((db) => ({
      id: db.id,
      name: db.name,
      engine: db.engine,
      engineKey: db.engineKey,
      host: db.host,
      port: db.port,
      database: db.database,
      endpoint: db.endpoint,
      tableCount: db.tableCount,
      fieldCount: db.fieldCount,
      groupCount: db.groupCount,
    }));
    state.home.projects = (state.home.projects || []).map((project) =>
      project.id === projectId
        ? { ...project, ...payload.project, databaseCount: databases.length, databases }
        : project
    );
  }

  function focusDatabaseNameInput(select = false) {
    const input = document.getElementById('database-name-input');
    if (!input) return;
    input.focus({ preventScroll: true });
    if (select && typeof input.select === 'function') {
      input.select();
      return;
    }
    if (typeof input.setSelectionRange === 'function') {
      const end = input.value.length;
      input.setSelectionRange(end, end);
    }
  }

  function openDatabaseFormModal(mode, projectId, databaseId, value) {
    if (!projectId) return;
    state.modal = {
      type: 'database-form',
      mode: mode === 'edit' ? 'edit' : 'add',
      projectId,
      databaseId: databaseId || null,
      value: value || '',
      busy: false,
      error: '',
      returnFocus: document.activeElement instanceof HTMLElement ? document.activeElement : null,
    };
    renderModal();
    focusDatabaseNameInput(mode === 'edit');
  }

  function openDeleteDatabaseModal(projectId, databaseId, databaseName) {
    if (!projectId || !databaseId) return;
    const payload = state.project.data;
    const projectName =
      payload && payload.project && payload.project.id === projectId
        ? payload.project.name
        : '当前项目';
    state.modal = {
      type: 'delete-database',
      projectId,
      databaseId,
      databaseName: databaseName || '未命名数据库',
      projectName,
      busy: false,
      error: '',
      returnFocus: document.activeElement instanceof HTMLElement ? document.activeElement : null,
    };
    renderModal();
    const cancel = document.querySelector('#modal-root [data-action="modal-cancel"]');
    if (cancel) cancel.focus({ preventScroll: true });
  }

  async function submitDatabaseForm() {
    const modal = state.modal;
    if (!modal || modal.type !== 'database-form' || modal.busy) return;
    const { mode, projectId, databaseId } = modal;
    const isEdit = mode === 'edit';
    const name = String(modal.value == null ? '' : modal.value).trim();

    if (!name) {
      state.modal = { ...modal, error: '数据库名称不能为空。' };
      renderModal();
      focusDatabaseNameInput();
      return;
    }
    if (Array.from(name).length > 80) {
      state.modal = { ...modal, error: '数据库名称不能超过 80 个字符。' };
      renderModal();
      focusDatabaseNameInput();
      return;
    }

    state.modal = { ...modal, busy: true, error: '' };
    renderModal();

    const baseUrl = `/api/projects/${encodeURIComponent(projectId)}/databases`;
    const url = isEdit ? `${baseUrl}/${encodeURIComponent(databaseId)}` : baseUrl;
    try {
      const data = await apiJson(isEdit ? 'PATCH' : 'POST', url, { name });
      state.modal = null;
      renderModal();
      applyProjectPayload(data);

      if (state.route.name === 'project' && state.route.pid === projectId) {
        render();
      } else if (state.route.pid === projectId) {
        navigate(projectUrl(projectId), { replace: true });
      } else {
        render();
      }
      showToast(isEdit ? '数据库名称已更新' : `已添加数据库「${name}」`);

      if (isEdit) {
        const buttons = Array.from(
          document.querySelectorAll('.project-db-item [data-action="edit-database"]')
        );
        const target = buttons.find((button) => button.dataset.database === databaseId);
        if (target) target.focus({ preventScroll: true });
      } else {
        const addButton = document.querySelector('.db-add-btn');
        if (addButton) addButton.focus({ preventScroll: true });
      }
    } catch (error) {
      state.modal = {
        ...modal,
        busy: false,
        error: error && error.message ? error.message : '保存失败，请稍后重试。',
      };
      renderModal();
      focusDatabaseNameInput();
    }
  }

  async function confirmDeleteDatabase() {
    const modal = state.modal;
    if (!modal || modal.type !== 'delete-database' || modal.busy) return;
    const { projectId, databaseId, databaseName } = modal;
    state.modal = { ...modal, busy: true, error: '' };
    renderModal();
    const confirmButton = document.querySelector(
      '#modal-root [data-action="modal-confirm-database-delete"]'
    );
    if (confirmButton) confirmButton.focus({ preventScroll: true });

    try {
      const data = await apiDelete(
        `/api/projects/${encodeURIComponent(projectId)}/databases/${encodeURIComponent(databaseId)}`
      );
      state.modal = null;
      renderModal();
      applyProjectPayload(data);

      if (state.route.name === 'project' && state.route.pid === projectId) {
        render();
      } else if (state.route.pid === projectId) {
        navigate(projectUrl(projectId), { replace: true });
      } else {
        render();
      }
      showToast(`已删除数据库「${databaseName}」`);
      const addButton = document.querySelector('.db-add-btn');
      if (addButton) addButton.focus({ preventScroll: true });
    } catch (error) {
      state.modal = {
        ...modal,
        busy: false,
        error: error && error.message ? error.message : '删除失败，请稍后重试。',
      };
      renderModal();
      const cancel = document.querySelector('#modal-root [data-action="modal-cancel"]');
      if (cancel) cancel.focus({ preventScroll: true });
    }
  }

  // ---------------------------------------------------------------------------
  // Database information editing (database overview page)
  // ---------------------------------------------------------------------------

  function focusModalField(id, select = false) {
    const field = document.getElementById(id);
    if (!field) return;
    field.focus({ preventScroll: true });
    if (select && typeof field.select === 'function') field.select();
  }

  function clearModalInputError(input) {
    const modal = state.modal;
    if (!modal || !modal.error) return;
    modal.error = '';
    const errorBox = document.querySelector('#modal-root .modal-error');
    if (errorBox) errorBox.remove();
    if (input) input.setAttribute('aria-invalid', 'false');
  }

  function openDatabaseInfoModal() {
    const db = currentDb();
    const projectId = currentProjectId();
    if (!db || !projectId) return;
    state.modal = {
      type: 'database-info',
      projectId,
      databaseId: db.id,
      name: db.name || '',
      engineKey: db.engineKey || 'generic',
      engineLabel: db.engine || '',
      host: db.host || '',
      port: db.port != null ? String(db.port) : '',
      database: db.database || '',
      driver: db.driver || '',
      busy: false,
      error: '',
      returnFocus: document.activeElement instanceof HTMLElement ? document.activeElement : null,
    };
    renderModal();
    focusModalField('db-info-name', true);
  }

  async function submitDatabaseInfo() {
    const modal = state.modal;
    if (!modal || modal.type !== 'database-info' || modal.busy) return;
    const { projectId, databaseId, engineKey } = modal;
    const isGeneric = engineKey === 'generic';
    const name = String(modal.name == null ? '' : modal.name).trim();
    const host = isGeneric ? '' : String(modal.host == null ? '' : modal.host).trim();
    const portText = isGeneric ? '' : String(modal.port == null ? '' : modal.port).trim();
    const database = isGeneric ? '' : String(modal.database == null ? '' : modal.database).trim();
    const driver = isGeneric ? '' : String(modal.driver == null ? '' : modal.driver).trim();

    let error = '';
    let focusId = 'db-info-name';
    if (!name) {
      error = '数据库名称不能为空。';
    } else if (Array.from(name).length > 80) {
      error = '数据库名称不能超过 80 个字符。';
    } else if (!isGeneric && portText && (!/^\d+$/.test(portText) || Number(portText) < 1 || Number(portText) > 65535)) {
      error = '端口必须是 1-65535 之间的整数，或留空。';
      focusId = 'db-info-port';
    }

    if (error) {
      state.modal = { ...modal, error };
      renderModal();
      focusModalField(focusId);
      return;
    }

    state.modal = { ...modal, busy: true, error: '' };
    renderModal();

    try {
      const data = await apiJson(
        'PATCH',
        `/api/projects/${encodeURIComponent(projectId)}/databases/${encodeURIComponent(databaseId)}/info`,
        {
          name,
          engineKey,
          host,
          port: portText === '' ? null : portText,
          database,
          driver,
        }
      );
      state.modal = null;
      renderModal();
      applyProjectPayload(data);

      if (
        state.route.name === 'detail' &&
        state.route.pid === projectId &&
        state.route.dbId === databaseId
      ) {
        render();
      } else if (state.route.pid === projectId) {
        navigate(dbUrl(projectId, databaseId));
      } else {
        render();
      }
      showToast('数据库信息已更新');
      const editButton = document.querySelector('[data-action="edit-database-info"]');
      if (editButton) editButton.focus({ preventScroll: true });
    } catch (requestError) {
      state.modal = {
        ...modal,
        busy: false,
        error:
          requestError && requestError.message
            ? requestError.message
            : '保存失败，请稍后重试。',
      };
      renderModal();
      focusModalField('db-info-name');
    }
  }

  // ---------------------------------------------------------------------------
  // Table creation / deletion from the sidebar tree (project-level schema)
  // ---------------------------------------------------------------------------

  function openTableFormModal(databaseId) {
    const payload = state.project.data;
    const projectId = currentProjectId();
    if (!payload || !projectId || !Array.isArray(payload.databases)) return;
    const db = payload.databases.find((item) => item.id === databaseId) || currentDb();
    if (!db) return;
    const groups = db.groups || [];
    const active = currentTable();
    let defaultGroup = groups[0] ? groups[0].id : '';
    if (active && groups.some((group) => group.id === active.groupId)) {
      defaultGroup = active.groupId;
    }
    state.modal = {
      type: 'table-form',
      projectId,
      databaseId: db.id,
      key: '',
      name: '',
      groupId: defaultGroup,
      busy: false,
      error: '',
      returnFocus: document.activeElement instanceof HTMLElement ? document.activeElement : null,
    };
    renderModal();
    focusModalField('table-key-input');
  }

  async function submitTableForm() {
    const modal = state.modal;
    if (!modal || modal.type !== 'table-form' || modal.busy) return;
    const { projectId, databaseId } = modal;
    const key = String(modal.key == null ? '' : modal.key).trim();
    const name = String(modal.name == null ? '' : modal.name).trim();
    const db = currentDb();
    const groups = db ? db.groups || [] : [];
    let groupId = String(modal.groupId || '');
    if (groups.length && !groups.some((group) => group.id === groupId)) {
      groupId = groups[0].id;
    }

    let error = '';
    let focusId = 'table-key-input';
    if (!key) {
      error = '表名不能为空。';
    } else if (Array.from(key).length > 64) {
      error = '表名不能超过 64 个字符。';
    } else if (!/^[\p{L}\p{N}_\-$]+$/u.test(key)) {
      error = '表名只能包含字母、数字、下划线、连字符或 $（不能包含空格或特殊符号）。';
    } else if (Array.from(name).length > 80) {
      error = '显示名称不能超过 80 个字符。';
      focusId = 'table-name-input';
    }

    if (error) {
      state.modal = { ...modal, groupId, error };
      renderModal();
      focusModalField(focusId);
      return;
    }

    state.modal = { ...modal, groupId, busy: true, error: '' };
    renderModal();

    try {
      const data = await apiJson('POST', `/api/projects/${encodeURIComponent(projectId)}/tables`, {
        key,
        name,
        groupId,
      });
      state.modal = null;
      renderModal();
      applyProjectPayload(data);
      // Clear any search filter and make sure the target group is open so the
      // newly created table is visible in the tree.
      state.ui.search = '';
      state.ui.searchCollapsedGroups = new Set();
      state.ui.searchRootCollapsed = false;
      state.ui.rootCollapsed = false;
      state.ui.collapsedGroups.delete(groupId);
      showToast(`已创建表「${key}」`);
      if (state.route.name === 'detail' && state.route.pid === projectId) {
        navigate(tableUrl(projectId, databaseId, key));
      } else {
        render();
      }
    } catch (requestError) {
      state.modal = {
        ...modal,
        groupId,
        busy: false,
        error:
          requestError && requestError.message
            ? requestError.message
            : '创建失败，请稍后重试。',
      };
      renderModal();
      focusModalField('table-key-input');
    }
  }

  function openDeleteTableModal(projectId, databaseId, tableKey, tableName) {
    if (!projectId || !databaseId || !tableKey) return;
    const payload = state.project.data;
    const projectName =
      payload && payload.project && payload.project.id === projectId
        ? payload.project.name
        : '当前项目';
    const db =
      payload && Array.isArray(payload.databases)
        ? payload.databases.find((item) => item.id === databaseId)
        : null;
    let groupName = '';
    if (db) {
      for (const group of db.groups || []) {
        if ((group.tables || []).some((table) => table.key === tableKey)) {
          groupName = group.name;
          break;
        }
      }
    }
    state.modal = {
      type: 'delete-table',
      projectId,
      databaseId,
      tableKey,
      tableName: tableName || '',
      groupName,
      projectName,
      busy: false,
      error: '',
      returnFocus: document.activeElement instanceof HTMLElement ? document.activeElement : null,
    };
    renderModal();
    const cancel = document.querySelector('#modal-root [data-action="modal-cancel"]');
    if (cancel) cancel.focus({ preventScroll: true });
  }

  async function confirmDeleteTable() {
    const modal = state.modal;
    if (!modal || modal.type !== 'delete-table' || modal.busy) return;
    const { projectId, databaseId, tableKey } = modal;
    state.modal = { ...modal, busy: true, error: '' };
    renderModal();
    const confirmButton = document.querySelector(
      '#modal-root [data-action="modal-confirm-table-delete"]'
    );
    if (confirmButton) confirmButton.focus({ preventScroll: true });

    try {
      const data = await apiDelete(
        `/api/projects/${encodeURIComponent(projectId)}/tables/${encodeURIComponent(tableKey)}`
      );
      applyProjectPayload(data);
      state.modal = null;
      renderModal();
      showToast(`已删除表「${tableKey}」`);

      const wasActive =
        state.route.name === 'detail' &&
        state.route.pid === projectId &&
        state.route.tableKey === tableKey;
      if (wasActive) {
        navigate(dbUrl(projectId, databaseId), { replace: true });
      } else if (state.route.name === 'detail' && state.route.pid === projectId) {
        render();
        const addButton = document.querySelector('.sidebar-add-table');
        if (addButton) addButton.focus({ preventScroll: true });
      } else {
        render();
      }
    } catch (requestError) {
      state.modal = {
        ...modal,
        busy: false,
        error:
          requestError && requestError.message
            ? requestError.message
            : '删除失败，请稍后重试。',
      };
      renderModal();
      const cancel = document.querySelector('#modal-root [data-action="modal-cancel"]');
      if (cancel) cancel.focus({ preventScroll: true });
    }
  }

  // ---------------------------------------------------------------------------
  // Inline project editing: name + description (project overview page)
  // ---------------------------------------------------------------------------

  function focusEditField(id = 'rename-input', { select = false } = {}) {
    const input = document.getElementById(id);
    if (!input) return;
    input.focus({ preventScroll: true });
    if (select && typeof input.select === 'function') {
      input.select();
      return;
    }
    if (typeof input.setSelectionRange === 'function') {
      const end = input.value.length;
      input.setSelectionRange(end, end);
    }
  }

  function clearRenameError(input) {
    if (!state.rename || !state.rename.error) return;
    state.rename.error = '';
    const errorBox = document.querySelector('.rename-error');
    if (errorBox) errorBox.remove();
    if (input) input.setAttribute('aria-invalid', 'false');
  }

  function startRename(projectId, currentName, currentDescription = '') {
    if (state.rename && state.rename.busy) return;
    state.rename = {
      projectId,
      value: currentName || '',
      description: currentDescription || '',
      busy: false,
      error: '',
    };
    render();
    focusEditField('rename-input', { select: true });
  }

  function cancelRename() {
    const rename = state.rename;
    if (!rename || rename.busy) return;
    state.rename = null;
    render();
    const buttons = Array.from(document.querySelectorAll('.project-edit'));
    const editButton = buttons.find((button) => button.dataset.project === rename.projectId);
    if (editButton) editButton.focus({ preventScroll: true });
  }

  async function submitRename() {
    const rename = state.rename;
    if (!rename || rename.busy) return;
    const projectId = rename.projectId;
    const name = String(rename.value == null ? '' : rename.value).trim();
    const description = String(rename.description == null ? '' : rename.description).trim();

    if (!name) {
      state.rename = { ...rename, error: '项目名称不能为空。' };
      render();
      focusEditField('rename-input');
      return;
    }
    if (Array.from(name).length > 80) {
      state.rename = { ...rename, error: '项目名称不能超过 80 个字符。' };
      render();
      focusEditField('rename-input');
      return;
    }
    if (Array.from(description).length > 300) {
      state.rename = { ...rename, error: '项目描述不能超过 300 个字符。' };
      render();
      focusEditField('edit-description');
      return;
    }

    state.rename = { ...rename, busy: true, error: '' };
    render();

    try {
      const data = await apiJson('PATCH', `/api/projects/${encodeURIComponent(projectId)}`, {
        name,
        description,
      });
      const updated = data && data.project ? data.project : null;
      const savedName = updated && updated.name ? updated.name : name;
      const savedDescription =
        updated && typeof updated.description === 'string' ? updated.description : description;

      const payload = state.project.data;
      if (payload && payload.project && payload.project.id === projectId) {
        payload.project.name = savedName;
        payload.project.description = savedDescription;
        state.projectCache.set(projectId, payload);
      }
      state.home.projects = (state.home.projects || []).map((project) =>
        project.id === projectId
          ? { ...project, ...(updated || {}), name: savedName, description: savedDescription }
          : project
      );

      state.rename = null;
      render();
      showToast('项目信息已更新');
      const editButton = document.querySelector('.project-edit');
      if (editButton) editButton.focus({ preventScroll: true });
    } catch (error) {
      state.rename = {
        ...rename,
        busy: false,
        error: error && error.message ? error.message : '保存失败，请稍后重试。',
      };
      render();
      focusEditField('rename-input');
    }
  }

  // ---------------------------------------------------------------------------
  // Routing
  // ---------------------------------------------------------------------------

  function parseRoute(pathname = window.location.pathname) {
    const parts = pathname.split('/').filter(Boolean);
    if (parts.length === 0) return { name: 'home' };
    if (parts.length === 1 && parts[0] === 'index.html') return { name: 'home' };

    if (parts[0] === 'projects' && parts[1]) {
      const pid = safeDecode(parts[1]);
      if (parts.length === 2) return { name: 'project', pid };
      if (parts.length === 4 && parts[2] === 'databases' && parts[3]) {
        return { name: 'detail', pid, dbId: safeDecode(parts[3]), tableKey: null };
      }
      if (
        parts.length === 6 &&
        parts[2] === 'databases' &&
        parts[3] &&
        parts[4] === 'tables' &&
        parts[5]
      ) {
        return {
          name: 'detail',
          pid,
          dbId: safeDecode(parts[3]),
          tableKey: safeDecode(parts[5]),
        };
      }
    }
    return { name: 'notFound' };
  }

  function navigate(url, { replace = false } = {}) {
    const next = new URL(url, window.location.origin);
    if (next.origin !== window.location.origin) {
      window.location.href = next.href;
      return;
    }
    const current = window.location.pathname + window.location.search;
    const target = next.pathname + next.search;
    if (current === target) {
      setSidebarOpen(false);
      return;
    }

    const wrap = document.getElementById('tree-container');
    const currentRoute = state.route;
    const nextRoute = parseRoute(next.pathname);
    pendingTreeScroll =
      wrap &&
      currentRoute.name === 'detail' &&
      nextRoute.name === 'detail' &&
      nextRoute.pid === currentRoute.pid &&
      nextRoute.dbId === currentRoute.dbId
        ? wrap.scrollTop
        : null;

    if (replace) {
      window.history.replaceState(null, '', target);
    } else {
      window.history.pushState(null, '', target);
    }
    syncRoute();
  }

  function syncRoute() {
    const route = parseRoute();
    const previous = state.route;
    state.route = route;

    if (state.ui.sidebarOpen) state.ui.sidebarOpen = false;
    document.body.classList.remove('sidebar-open');
    if (state.rename && (route.name !== 'project' || state.rename.projectId !== route.pid)) {
      state.rename = null;
    }

    if (route.name === 'home') {
      if (state.home.status === 'idle') {
        loadHome();
        return;
      }
      render();
      if (previous.name !== 'home') window.scrollTo(0, 0);
      return;
    }

    if (route.name === 'notFound') {
      render();
      window.scrollTo(0, 0);
      return;
    }

    const previousDb =
      previous.name === 'detail' && previous.pid === route.pid ? previous.dbId : null;
    const nextDb = route.name === 'detail' ? route.dbId : null;

    if (state.project.id !== route.pid) {
      resetUiForDatabase();
      state.project = {
        status: 'idle',
        id: route.pid,
        data: state.projectCache.get(route.pid) || null,
        error: '',
        notFound: false,
      };
      if (state.project.data) state.project.status = 'ready';
    } else if (previousDb !== nextDb) {
      resetUiForDatabase();
    }

    if (route.name === 'detail') {
      const previousTable =
        previous.name === 'detail' &&
        previous.pid === route.pid &&
        previous.dbId === route.dbId
          ? previous.tableKey
          : null;
      if (route.tableKey !== previousTable) {
        state.ui.activeTab = 'fields';
        state.ui.fieldSearch = '';
      }
    }

    if (state.project.data) {
      state.project.status = 'ready';
      render();
      window.scrollTo(0, 0);
      return;
    }

    if (state.project.status === 'idle') {
      loadProject(route.pid);
      return;
    }

    render();
    if (
      previous.name !== route.name ||
      previous.pid !== route.pid ||
      previousDb !== nextDb
    ) {
      window.scrollTo(0, 0);
    }
  }

  // ---------------------------------------------------------------------------
  // API + loading
  // ---------------------------------------------------------------------------

  async function apiGet(url) {
    let response;
    try {
      response = await fetch(url, {
        headers: { Accept: 'application/json' },
        cache: 'no-store',
      });
    } catch (_error) {
      throw new ApiError('无法连接到本地服务，请确认 DBV 仍在运行。', 0);
    }

    let body = null;
    try {
      body = await response.json();
    } catch (_error) {
      body = null;
    }

    if (!response.ok) {
      const message =
        (body && typeof body.error === 'string' && body.error) ||
        `请求失败（HTTP ${response.status}）`;
      throw new ApiError(message, response.status);
    }
    if (!body) {
      throw new ApiError('服务返回了无法解析的数据。', response.status);
    }
    return body;
  }

  async function apiDelete(url) {
    let response;
    try {
      response = await fetch(url, {
        method: 'DELETE',
        headers: { Accept: 'application/json' },
      });
    } catch (_error) {
      throw new ApiError('无法连接到本地服务，请确认 DBV 仍在运行。', 0);
    }
    let body = null;
    try {
      body = await response.json();
    } catch (_error) {
      body = null;
    }
    if (!response.ok) {
      const message =
        (body && typeof body.error === 'string' && body.error) ||
        `请求失败（HTTP ${response.status}）`;
      throw new ApiError(message, response.status);
    }
    return body;
  }

  async function apiJson(method, url, payload) {
    let response;
    try {
      response = await fetch(url, {
        method,
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify(payload),
      });
    } catch (_error) {
      throw new ApiError('无法连接到本地服务，请确认 DBV 仍在运行。', 0);
    }
    let body = null;
    try {
      body = await response.json();
    } catch (_error) {
      body = null;
    }
    if (!response.ok) {
      const message =
        (body && typeof body.error === 'string' && body.error) ||
        `请求失败（HTTP ${response.status}）`;
      throw new ApiError(message, response.status);
    }
    if (!body) {
      throw new ApiError('服务返回了无法解析的数据。', response.status);
    }
    return body;
  }

  async function apiUploadProject(file) {
    const name = file && file.name ? file.name : '未命名项目.json';
    let response;
    try {
      response = await fetch(`/api/projects/import?filename=${encodeURIComponent(name)}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: file,
      });
    } catch (_error) {
      throw new ApiError('无法连接到本地服务，请确认 DBV 仍在运行。', 0);
    }

    let body = null;
    try {
      body = await response.json();
    } catch (_error) {
      body = null;
    }

    if (!response.ok) {
      let message = body && typeof body.error === 'string' ? body.error : '';
      if (!message && response.status === 413) {
        message = '文件过大，单个文件最大支持 32 MB。';
      }
      if (!message) message = `导入失败（HTTP ${response.status}）`;
      throw new ApiError(message, response.status);
    }
    if (!body) {
      throw new ApiError('服务返回了无法解析的数据。', response.status);
    }
    return body;
  }

  async function loadHome() {
    state.home = { status: 'loading', projects: state.home.projects, error: '' };
    render();
    try {
      const data = await apiGet('/api/projects');
      state.home = {
        status: 'ready',
        projects: Array.isArray(data.projects) ? data.projects : [],
        error: '',
      };
    } catch (error) {
      state.home = {
        status: 'error',
        projects: [],
        error: error && error.message ? error.message : '加载项目库失败。',
      };
    }
    if (state.route.name === 'home') render();
  }

  async function loadProject(id) {
    state.project = {
      status: 'loading',
      id,
      data: state.projectCache.get(id) || null,
      error: '',
      notFound: false,
    };
    render();
    try {
      const payload = await apiGet(`/api/projects/${encodeURIComponent(id)}`);
      state.projectCache.set(id, payload);
      if (state.project.id !== id) return;
      state.project = { status: 'ready', id, data: payload, error: '', notFound: false };
      if (state.route.pid === id) {
        render();
        window.scrollTo(0, 0);
      }
    } catch (error) {
      if (state.project.id !== id) return;
      if (error instanceof ApiError && error.status === 404) {
        state.project = {
          status: 'notFound',
          id,
          data: null,
          error: error.message,
          notFound: true,
        };
      } else {
        state.project = {
          status: 'error',
          id,
          data: null,
          error: error && error.message ? error.message : '加载项目失败。',
          notFound: false,
        };
      }
      if (state.route.pid === id) {
        render();
        window.scrollTo(0, 0);
      }
    }
  }

  // ---------------------------------------------------------------------------
  // Import workflow
  // ---------------------------------------------------------------------------

  function renderImportStatus() {
    const job = state.import;
    if (!job) return '';

    if (job.active) {
      const total = Math.max(1, job.total);
      const percent = Math.round((job.done / total) * 100);
      const step = Math.min(job.done + 1, job.total);
      return `<div class="import-banner is-active" role="status">
        <span class="spinner" aria-hidden="true"></span>
        <div class="import-banner-text">
          <strong>正在导入 ${step} / ${job.total}</strong>
          <span>${esc(job.currentName || '')}</span>
          <div class="import-progress" aria-hidden="true"><span style="width:${percent}%"></span></div>
        </div>
      </div>`;
    }

    if (!job.finished) return '';
    const hasErrors = job.errors.length > 0;
    const parts = [];
    parts.push(`新增 ${job.imported} 个项目`);
    if (job.duplicates > 0) parts.push(`跳过 ${job.duplicates} 个重复文件`);
    if (hasErrors) parts.push(`${job.errors.length} 个文件导入失败`);

    return `<div class="import-banner ${hasErrors ? 'is-warn' : 'is-success'}" role="status">
      <span class="import-banner-icon">${icon(hasErrors ? 'alert' : 'check')}</span>
      <div class="import-banner-text">
        <strong>导入完成 · ${esc(parts.join('，'))}</strong>
        ${
          hasErrors
            ? `<ul class="import-errors">${job.errors
                .map(
                  (item) =>
                    `<li><code>${esc(item.file)}</code>：${esc(item.message)}</li>`
                )
                .join('')}</ul>`
            : '<span>项目已保存到本地项目库，可在下方列表中查看。</span>'
        }
      </div>
      <button type="button" class="tool-btn" data-action="dismiss-import" title="关闭导入结果" aria-label="关闭导入结果">${icon('x')}</button>
    </div>`;
  }

  function updateImportStatus() {
    const container = document.getElementById('import-status');
    if (container) container.innerHTML = renderImportStatus();
  }

  async function importFiles(fileList) {
    const files = Array.from(fileList || []);
    if (!files.length) return;
    if (state.import && state.import.active) return;

    state.import = {
      active: true,
      total: files.length,
      done: 0,
      currentName: files[0].name || '未命名项目.json',
      imported: 0,
      duplicates: 0,
      errors: [],
      finished: false,
    };
    if (state.route.name === 'home' && state.home.status === 'ready') {
      render();
    } else {
      updateImportStatus();
    }

    for (let index = 0; index < files.length; index += 1) {
      const file = files[index];
      state.import.currentName = file.name || '未命名项目.json';
      state.import.done = index;
      updateImportStatus();
      try {
        const result = await apiUploadProject(file);
        if (result && result.created) state.import.imported += 1;
        else state.import.duplicates += 1;
      } catch (error) {
        state.import.errors.push({
          file: file.name || '未命名项目.json',
          message: error && error.message ? error.message : '导入失败',
        });
      }
      state.import.done = index + 1;
      updateImportStatus();
    }

    state.import.active = false;
    state.import.finished = true;
    state.import.currentName = '';

    let refreshFailed = false;
    try {
      const data = await apiGet('/api/projects');
      state.home = {
        status: 'ready',
        projects: Array.isArray(data.projects) ? data.projects : [],
        error: '',
      };
    } catch (_error) {
      // Keep whatever project list is already visible; the import banner still
      // reports the per-file results.
      refreshFailed = true;
    }

    if (state.route.name === 'home') render();

    const summary = state.import;
    if (refreshFailed) {
      showToast('导入流程已结束，但项目列表刷新失败，请重新加载页面。', { error: true });
    } else if (summary) {
      if (summary.errors.length > 0) {
        showToast('部分文件导入失败，请查看导入结果。', { error: true });
      } else if (summary.imported > 0) {
        showToast(`已导入 ${summary.imported} 个项目`);
      } else if (summary.duplicates > 0) {
        showToast('文件已存在，已跳过重复导入');
      }
    }
  }

  // ---------------------------------------------------------------------------
  // Shared render fragments
  // ---------------------------------------------------------------------------

  function brandLink() {
    return `<a class="brand" href="/" data-link aria-label="DBV 项目库">
      <span class="brand-mark" aria-hidden="true">${icon('database')}</span>
      <span class="brand-copy"><span class="brand-name">DBV</span><span class="brand-sub">数据库结构浏览器</span></span>
    </a>`;
  }

  function renderSiteHeader(projectCount = null) {
    const countPill =
      projectCount != null
        ? `<span class="header-count" title="本地已保存 ${projectCount} 个项目">${projectCount} 个项目</span>`
        : '';
    return `<header class="site-header">
      <div class="container header-inner">
        ${brandLink()}
        <div class="header-meta">
          <span class="status-dot" aria-hidden="true"></span>
          <span class="header-status-text">本地项目库</span>
          ${countPill}
        </div>
      </div>
    </header>`;
  }

  function renderSimpleTopbar(label) {
    return `<header class="topbar">
      <div class="topbar-inner">
        ${brandLink()}
        <span class="topbar-divider" aria-hidden="true"></span>
        <nav class="breadcrumbs" aria-label="面包屑导航">
          <a href="/" data-link>${icon('grid')}<span class="crumb-home-label">项目</span></a>
          <span class="sep">/</span>
          <span class="current" aria-current="page">${esc(label)}</span>
        </nav>
        <div class="topbar-actions">
          <a class="btn btn-secondary btn-sm" href="/" data-link aria-label="返回项目库">${icon('arrowLeft')}<span class="btn-label">项目库</span></a>
        </div>
      </div>
    </header>`;
  }

  /**
   * Topbar for project / database / table pages.
   * `db` may be null (project page or project-level not-found page).
   */
  function renderDetailTopbar(project, db = null, table = null, options = {}) {
    const pid = project.id;
    let crumbs;
    if (db) {
      crumbs = `<a class="crumb-project" href="${projectUrl(pid)}" data-link title="项目：${esc(
        project.name
      )}">${esc(project.name)}</a><span class="sep sep-project">/</span>`;
      if (table) {
        crumbs += `<a href="${dbUrl(pid, db.id)}" data-link>${esc(db.name)}</a><span class="sep">/</span><span class="current crumb-table" aria-current="page">${esc(
          table.key
        )}</span>`;
      } else if (options.extraCrumb) {
        crumbs += `<a href="${dbUrl(pid, db.id)}" data-link>${esc(
          db.name
        )}</a><span class="sep">/</span><span class="current" aria-current="page">${esc(
          options.extraCrumb
        )}</span>`;
      } else {
        crumbs += `<span class="current" aria-current="page">${esc(db.name)}</span>`;
      }
    } else if (options.extraCrumb) {
      crumbs = `<a class="crumb-project" href="${projectUrl(pid)}" data-link>${esc(
        project.name
      )}</a><span class="sep sep-project">/</span><span class="current" aria-current="page">${esc(
        options.extraCrumb
      )}</span>`;
    } else {
      crumbs = `<span class="current" aria-current="page">${esc(project.name)}</span>`;
    }

    // Project overview pages (db === null) intentionally hide the source file name.
    const sourcePill =
      db && project.sourceFile
        ? `<span class="source-pill" title="数据源：${esc(project.sourceFile)}">${icon(
            'file'
          )}<span>${esc(project.sourceFile)}</span></span>`
        : '';

    return `<header class="topbar">
      <div class="topbar-inner">
        ${brandLink()}
        <span class="topbar-divider" aria-hidden="true"></span>
        <nav class="breadcrumbs" aria-label="面包屑导航">
          <a href="/" data-link>${icon('grid')}<span class="crumb-home-label">项目</span></a>
          <span class="sep">/</span>
          ${crumbs}
        </nav>
        <div class="topbar-actions">
          ${sourcePill}
          <a class="btn btn-secondary btn-sm" href="/" data-link aria-label="返回项目库">${icon('arrowLeft')}<span class="btn-label">项目库</span></a>
        </div>
      </div>
    </header>`;
  }

  function stateCard({ iconName = 'alert', tone = 'danger', title, message, actions = '' }) {
    const toneClass = tone === 'danger' ? '' : ` tone-${tone}`;
    return `<div class="state-card">
      <div class="state-icon${toneClass}">${icon(iconName)}</div>
      <h1>${esc(title)}</h1>
      <p>${esc(message)}</p>
      ${actions ? `<div class="state-actions">${actions}</div>` : ''}
    </div>`;
  }

  function emptyState(iconName, title, text) {
    return `<div class="empty-state">
      <div class="empty-icon">${icon(iconName)}</div>
      <h3>${esc(title)}</h3>
      <p>${esc(text)}</p>
    </div>`;
  }

  // ---------------------------------------------------------------------------
  // Home: project library
  // ---------------------------------------------------------------------------

  function renderHomeSkeleton() {
    return `<div class="simple-shell">
      ${renderSiteHeader(null)}
      <main id="main-content" class="home-page home-skeleton" aria-busy="true">
        <section class="container home-head">
          <div class="home-head-copy">
            <div class="skeleton sk-line" style="width:150px;margin-bottom:14px"></div>
            <div class="skeleton sk-line" style="width:min(430px,82%);height:36px;border-radius:10px;margin-bottom:12px"></div>
            <div class="skeleton sk-line" style="width:min(580px,95%)"></div>
          </div>
          <div class="skeleton" style="width:118px;height:40px;border-radius:10px;flex:0 0 auto"></div>
        </section>
        <section class="container project-section">
          <div class="section-head section-head--compact">
            <div>
              <span class="skeleton sk-line" style="display:block;width:86px;margin-bottom:9px"></span>
              <span class="skeleton sk-line" style="display:block;width:150px;height:24px"></span>
            </div>
          </div>
          <div class="project-grid">
            <div class="skeleton project-card-sk"></div>
            <div class="skeleton project-card-sk"></div>
          </div>
        </section>
      </main>
    </div>`;
  }

  function renderProjectCard(project) {
    const databases = project.databases || [];
    const visibleDbs = databases.slice(0, 4);
    const moreDbs =
      databases.length > visibleDbs.length
        ? `<span class="project-db-more">+${databases.length - visibleDbs.length} 个数据库</span>`
        : '';
    const dbChips = visibleDbs
      .map(
        (db) => `<a class="project-db-chip ${engineClassFor(
          db.engineKey
        )}" href="${dbUrl(project.id, db.id)}" data-link title="直接进入数据库 ${esc(
          db.name
        )}">
          <span class="engine-dot" aria-hidden="true"></span>
          <span class="pdb-name">${esc(db.name)}</span>
          <span class="pdb-engine">${esc(db.engine)}</span>
          <span class="pdb-count">${formatCount(db.tableCount)} 表</span>
          ${icon('arrowRight')}
        </a>`
      )
      .join('');
    const dbLinks = databases.length
      ? `${dbChips}${moreDbs}`
      : '<span class="project-db-empty">暂无数据库</span>';

    return `<article class="project-card">
      <div class="project-card-head">
        <a class="project-card-title-link" href="${projectUrl(project.id)}" data-link>
          <span class="project-icon" aria-hidden="true">${icon('box')}</span>
          <span class="project-title">
            <span class="project-name">${esc(project.name)}</span>
            <span class="project-desc">${esc(project.description || '暂无项目描述')}</span>
          </span>
        </a>
        <div class="project-head-side">
          <button type="button" class="icon-btn project-delete" data-action="delete-project" data-project="${esc(
            project.id
          )}" data-name="${esc(project.name)}" title="移除项目" aria-label="移除项目 ${esc(
            project.name
          )}">${icon('trash')}</button>
        </div>
      </div>

      <div class="project-card-metrics">
        <span>${icon('database')}<strong>${formatCount(project.databaseCount)}</strong> 个数据库</span>
        <span>${icon('table')}<strong>${formatCount(project.tableCount)}</strong> 张表</span>
        <span>${icon('columns')}<strong>${formatCount(project.fieldCount)}</strong> 个字段</span>
        <span>${icon('folder')}<strong>${formatCount(project.groupCount)}</strong> 个分组</span>
      </div>

      <div class="project-db-links">${dbLinks}</div>

      <div class="project-card-foot">
        <span class="project-file" title="数据源：${esc(project.sourceFile)}">${icon('file')}<span>${esc(
          project.sourceFile
        )}</span></span>
        <span class="project-imported" title="导入时间">${icon('clock')}${esc(
          formatTimestamp(project.importedAt)
        )}</span>
        <a class="project-open" href="${projectUrl(project.id)}" data-link>查看项目 ${icon(
          'arrowRight'
        )}</a>
      </div>
    </article>`;
  }

  function renderHomeEmpty(importing) {
    return `<div class="home-empty">
      <div class="home-empty-icon">${icon('upload')}</div>
      <h3>还没有导入任何项目</h3>
      <p>点击「导入 JSON」选择一个或多个模型文件。每个文件会作为一个独立项目保存在本机，之后可以随时切换查看。</p>
      <button type="button" class="btn btn-primary btn-import" data-action="trigger-import" ${
        importing ? 'disabled' : ''
      }>${icon('upload')}选择 JSON 文件</button>
      <div class="home-empty-hint">支持一次选择多个文件 · 单个文件最大 32 MB · 数据仅保存在本机</div>
    </div>`;
  }

  function renderHome() {
    if (state.home.status === 'loading' || state.home.status === 'idle') {
      return renderHomeSkeleton();
    }

    if (state.home.status === 'error') {
      return `<div class="simple-shell">
        ${renderSiteHeader(null)}
        <main id="main-content" class="state-page">
          ${stateCard({
            iconName: 'alert',
            tone: 'danger',
            title: '项目库加载失败',
            message: state.home.error || '无法读取本地项目库，请稍后重试。',
            actions: `<button type="button" class="btn btn-primary" data-action="retry-home">${icon(
              'refresh'
            )}重新加载</button>`,
          })}
        </main>
      </div>`;
    }

    const projects = state.home.projects || [];
    const importing = Boolean(state.import && state.import.active);
    const totalDatabases = projects.reduce((sum, p) => sum + Number(p.databaseCount || 0), 0);
    const totalTables = projects.reduce((sum, p) => sum + Number(p.tableCount || 0), 0);

    const importButton = `<button type="button" class="btn btn-primary btn-import" data-action="trigger-import" ${
      importing ? 'disabled' : ''
    }>${
      importing
        ? '<span class="spinner spinner-sm" aria-hidden="true"></span>正在导入…'
        : `${icon('upload')}导入 JSON`
    }</button>`;

    return `<div class="home-shell">
      ${renderSiteHeader(projects.length)}
      <main id="main-content" class="home-page">
        <section class="container home-head">
          <div class="home-head-copy">
            <div class="eyebrow eyebrow-tight">
              <span class="eyebrow-line" aria-hidden="true"></span>
              <span>Project Library</span>
              <span class="eyebrow-sep">/</span>
              <span class="eyebrow-cn">项目库</span>
            </div>
            <h1>选择一个项目，查看数据库结构。</h1>
            <p class="home-lead">导入 JSON 模型文件，每个文件保存为一个独立项目。支持一次导入多个文件，所有项目仅保存在本机。</p>
          </div>
          <div class="home-head-actions">
            ${importButton}
            <input id="import-input" type="file" accept=".json,application/json" multiple hidden />
          </div>
        </section>

        <section class="container project-section" aria-labelledby="projects-title">
          <div class="section-head section-head--compact">
            <div>
              <span class="section-kicker">PROJECTS</span>
              <h2 id="projects-title">我的项目 <span class="count-badge">${projects.length}</span></h2>
            </div>
            <span class="section-note">${
              projects.length
                ? `共 ${projects.length} 个项目 · ${formatCount(totalDatabases)} 个数据库 · ${formatCount(
                    totalTables
                  )} 张数据表`
                : '导入的 JSON 文件会保存在本机项目库'
            }</span>
          </div>

          <div id="import-status">${renderImportStatus()}</div>

          ${
            projects.length
              ? `<div class="project-grid">${projects.map(renderProjectCard).join('')}</div>`
              : renderHomeEmpty(importing)
          }
        </section>

        <footer class="container home-footer">
          <span>DBV · 本地运行，导入的项目仅保存在本机</span>
          <span>支持导入多个 JSON 项目</span>
        </footer>
      </main>
    </div>`;
  }

  // ---------------------------------------------------------------------------
  // Project page
  // ---------------------------------------------------------------------------

  function renderProjectPage(payload) {
    const project = payload.project;
    const databases = payload.databases || [];
    const stats = [
      ['server', databases.length, '数据库'],
      ['table', project.tableCount, '数据表'],
      ['columns', project.fieldCount, '字段总数'],
      ['link', project.relationCount, '关联关系'],
    ]
      .map(
        ([iconName, value, label], index) => `<div class="stat-card">
          <div class="stat-top">
            <span class="stat-icon">${icon(iconName)}</span>
            <span class="stat-index">${pad2(index + 1)}</span>
          </div>
          <div class="stat-value">${formatCount(value)}</div>
          <div class="stat-label">${label}</div>
        </div>`
      )
      .join('');

    const cards = databases.length
      ? `<div class="db-grid project-db-grid">${databases
          .map((db) => dbCard(project.id, db))
          .join('')}</div>`
      : '<div class="inline-empty"><strong>暂无数据库</strong><span>点击右上角「新增数据库」添加一个数据库。</span></div>';

    const editing = Boolean(state.rename && state.rename.projectId === project.id);
    const titleArea = editing
      ? `<form class="rename-form" id="rename-form" novalidate>
          <div class="edit-form-field">
            <label for="rename-input">项目名称</label>
            <input id="rename-input" class="rename-input" name="name" type="text" maxlength="80" value="${esc(
              state.rename.value
            )}" placeholder="输入项目名称" autocomplete="off" spellcheck="false" aria-invalid="${
              state.rename.error ? 'true' : 'false'
            }" ${state.rename.busy ? 'disabled' : ''} />
          </div>
          <div class="edit-form-field">
            <label for="edit-description">项目描述</label>
            <input id="edit-description" class="rename-description" name="description" type="text" maxlength="300" value="${esc(
              state.rename.description
            )}" placeholder="可选：简要描述这个项目" autocomplete="off" spellcheck="false" ${
              state.rename.busy ? 'disabled' : ''
            } />
          </div>
          <div class="rename-form-foot">
            <div class="rename-hint">名称 1–80 个字符，描述最多 300 个字符 · Enter 保存，Esc 取消</div>
            <div class="rename-form-actions">
              <button type="submit" class="btn btn-primary btn-sm" ${
                state.rename.busy ? 'disabled' : ''
              }>${state.rename.busy ? '保存中…' : '保存'}</button>
              <button type="button" class="btn btn-secondary btn-sm" data-action="cancel-rename" ${
                state.rename.busy ? 'disabled' : ''
              }>取消</button>
            </div>
          </div>
          ${
            state.rename.error
              ? `<div class="rename-error" role="alert">${icon('alert')}<span>${esc(
                  state.rename.error
                )}</span></div>`
              : ''
          }
        </form>`
      : `<div class="project-title-line">
          <h1 class="project-title">${esc(project.name)}</h1>
          <button type="button" class="icon-btn project-edit" data-action="start-rename" data-project="${esc(
            project.id
          )}" data-name="${esc(project.name)}" data-description="${esc(
            project.description || ''
          )}" title="编辑项目名称与描述" aria-label="编辑项目名称与描述 ${esc(
            project.name
          )}">${icon('pencil')}</button>
        </div>
        <p class="overview-desc">${esc(project.description || '这个项目暂无描述。')}</p>`;

    return `<div class="project-shell">
      ${renderDetailTopbar(project)}
      <main id="main-content" class="content project-page" tabindex="-1">
        <div class="content-inner">
          <div class="page-kicker">
            <span>Project Overview</span><span class="sep">/</span><span class="kicker-cn">项目概览</span>
          </div>
          <div class="overview-head project-head">
            <div class="project-head-main">
              <div class="project-title-row">
                <span class="project-icon project-icon-lg" aria-hidden="true">${icon('box')}</span>
                <div class="project-title-text">${titleArea}</div>
              </div>
              <div class="meta-strip">
                <span class="meta-tag">${icon('clock')}导入于 ${esc(
                  formatTimestamp(project.importedAt)
                )}</span>
                ${
                  project.updatedAt
                    ? `<span class="meta-tag">${icon('calendar')}模型更新 ${esc(
                        formatDate(project.updatedAt)
                      )}</span>`
                    : ''
                }
              </div>
            </div>
            <div class="project-head-actions">
              <button type="button" class="btn btn-ghost btn-sm danger-text" data-action="delete-project" data-project="${esc(
                project.id
              )}" data-name="${esc(project.name)}">${icon('trash')}移除项目</button>
            </div>
          </div>

          <div class="stat-grid">${stats}</div>

          <section class="panel project-db-panel">
            <div class="panel-head">
              <h2 class="panel-title">${icon('database')}数据库</h2>
              <div class="panel-head-actions">
                <span class="panel-note">DATABASES · ${databases.length}</span>
                <button type="button" class="btn btn-secondary btn-sm db-add-btn" data-action="add-database" data-project="${esc(
                  project.id
                )}">${icon('plus')}新增数据库</button>
              </div>
            </div>
            ${cards}
          </section>
        </div>
      </main>
    </div>`;
  }

  function renderProjectSkeleton() {
    return `<div class="project-shell detail-skeleton" aria-busy="true">
      ${renderSimpleTopbar('项目概览')}
      <main class="content project-page" id="main-content">
        <div class="content-inner">
          <div class="skeleton sk-line sk-kicker"></div>
          <div class="skeleton sk-title"></div>
          <div class="skeleton sk-line sk-sub"></div>
          <div class="sk-stat-grid">
            <div class="skeleton sk-stat"></div>
            <div class="skeleton sk-stat"></div>
            <div class="skeleton sk-stat"></div>
            <div class="skeleton sk-stat"></div>
          </div>
          <div class="skeleton sk-panel tall"></div>
        </div>
      </main>
    </div>`;
  }

  // ---------------------------------------------------------------------------
  // Database overview + database cards
  // ---------------------------------------------------------------------------

  function dbCard(projectId, db) {
    const isGeneric = db.engineKey === 'generic';
    const host =
      db.host && db.host.trim()
        ? `<code>${esc(db.host)}</code>${
            db.port != null ? `<span class="colon">:</span><code>${esc(String(db.port))}</code>` : ''
          }`
        : `<span>${isGeneric ? '逻辑数据库 · 未绑定连接' : '未配置连接地址'}</span>`;
    const database = db.database
      ? `<span class="slash">/</span><span class="db-name">${esc(db.database)}</span>`
      : '';
    const driverText = isGeneric ? '手动添加的数据库' : db.driver || '未指定 JDBC 驱动';
    const metrics = [
      [db.tableCount, '数据表'],
      [db.fieldCount, '字段'],
      [db.indexCount, '索引'],
      [db.groupCount, '分组'],
    ]
      .map(
        ([value, label]) =>
          `<div class="db-metric"><strong>${formatCount(value)}</strong><span>${label}</span></div>`
      )
      .join('');

    return `<div class="project-db-item">
      <a class="db-card ${engineClassFor(db.engineKey)}" href="${dbUrl(
        projectId,
        db.id
      )}" data-link aria-label="进入数据库 ${esc(db.name)}">
        <div class="db-card-top">
          ${engineMark()}
          <span class="engine-pill"><span class="dot"></span>${esc(db.engine)}</span>
        </div>
        <div class="db-card-body">
          <h3>${esc(db.name)}</h3>
          <p class="db-endpoint">${host}${database}</p>
        </div>
        <div class="db-card-metrics">${metrics}</div>
        <div class="db-card-foot">
          <span class="db-driver" title="${esc(db.driver || '')}">${esc(driverText)}</span>
          <span class="db-cta">浏览数据库 ${icon('arrowRight')}</span>
        </div>
      </a>
      <div class="db-card-actions">
        <button type="button" class="icon-btn db-action-btn" data-action="edit-database" data-project="${esc(
          projectId
        )}" data-database="${esc(db.id)}" data-name="${esc(
          db.name
        )}" title="编辑数据库名称" aria-label="编辑数据库名称 ${esc(db.name)}">${icon('pencil')}</button>
        <button type="button" class="icon-btn db-action-btn db-delete-btn" data-action="delete-database" data-project="${esc(
          projectId
        )}" data-database="${esc(db.id)}" data-name="${esc(
          db.name
        )}" title="删除数据库" aria-label="删除数据库 ${esc(db.name)}">${icon('trash')}</button>
      </div>
    </div>`;
  }

  function renderRelationOverviewRow(projectId, db, relation) {
    return `<div class="rel-overview-row">
      <a class="rel-table-link" href="${tableUrl(projectId, db.id, relation.sourceTable)}" data-link>${esc(
        relation.sourceTable
      )}</a>
      <span class="rel-field">.${esc(relation.sourceField || '—')}</span>
      <span class="rel-arrow">${esc(relation.relation || '关联')}${icon('arrowRight')}</span>
      <a class="rel-table-link" href="${tableUrl(projectId, db.id, relation.targetTable)}" data-link>${esc(
        relation.targetTable
      )}</a>
      <span class="rel-field">.${esc(relation.targetField || '—')}</span>
    </div>`;
  }

  function renderGroupCard(projectId, db, group) {
    const first = (group.tables || [])[0];
    if (!first) return '';
    const preview = group.tables
      .slice(0, 3)
      .map((table) => `<span class="group-chip">${esc(table.key)}</span>`)
      .join('');
    const more =
      group.tables.length > 3
        ? `<span class="group-more">+${group.tables.length - 3}</span>`
        : '';
    return `<a class="group-card" href="${tableUrl(
      projectId,
      db.id,
      first.key
    )}" data-link aria-label="浏览分组 ${esc(group.name)} 的第一张表">
      <div class="group-card-top">
        <span class="group-name"><span class="group-dot" aria-hidden="true"></span>${esc(
          group.name
        )}</span>
        <span class="group-num">${group.tableCount} 张表 · ${formatCount(group.fieldCount)} 字段</span>
      </div>
      <div class="group-preview">${preview}${more}</div>
      <div class="group-card-foot"><span>从第一张表开始浏览</span>${icon('arrowRight')}</div>
    </a>`;
  }

  function renderOverview(projectId, db, project) {
    const stats = [
      ['table', db.tableCount, '数据表'],
      ['columns', db.fieldCount, '字段总数'],
      ['list', db.indexCount, '索引'],
      ['link', db.relationCount, '关联关系'],
    ]
      .map(
        ([iconName, value, label], index) => `<div class="stat-card">
          <div class="stat-top">
            <span class="stat-icon">${icon(iconName)}</span>
            <span class="stat-index">${pad2(index + 1)}</span>
          </div>
          <div class="stat-value">${formatCount(value)}</div>
          <div class="stat-label">${label}</div>
        </div>`
      )
      .join('');

    const groupsHtml = db.groups.length
      ? `<div class="groups-grid">${db.groups
          .map((group) => renderGroupCard(projectId, db, group))
          .join('')}</div>`
      : `<div class="inline-empty"><strong>暂无业务分组</strong>当前数据库中没有可浏览的数据分组。</div>`;

    const relationsHtml = db.relations.length
      ? `<div class="rel-overview-list">${db.relations
          .map((relation) => renderRelationOverviewRow(projectId, db, relation))
          .join('')}</div>`
      : `<div class="inline-empty"><strong>暂无关联关系</strong>模型关系图中没有定义表间关联。</div>`;

    const isGeneric = db.engineKey === 'generic';
    const overviewDescription = isGeneric
      ? '这是手动添加的逻辑数据库，展示当前项目的全部数据表结构，字段类型按模型定义展示。'
      : `从左侧目录选择一张数据表，查看它的字段定义、索引与关联关系。字段类型已按 ${esc(
          db.engine
        )} 引擎进行映射。`;
    const endpointText = db.endpoint || (isGeneric ? '未绑定数据库连接' : '未配置连接地址');
    const connNote = isGeneric
      ? `${icon('info')}<span>这是手动添加的逻辑数据库，仅用于组织结构视图，未绑定真实数据库连接。</span>`
      : `${icon(
          'lock'
        )}<span>用户名与密码只存在于服务端的模型解析过程中，不会写入页面，也不会通过接口发送到浏览器。</span>`;

    return `<div class="overview">
      <div class="page-kicker">
        <span>Database Overview</span><span class="sep">/</span><span class="kicker-cn">数据库概览</span>
      </div>
      <div class="overview-head">
        <div>
          <div class="overview-title-wrap">
            ${engineMark()}
            <div class="overview-title">
              <h1>${esc(db.name)}</h1>
              <div class="overview-sub">
                <span class="engine-pill"><span class="dot"></span>${esc(db.engine)}</span>
                <code>${esc(endpointText)}</code>
                ${db.database ? `<span>·</span><span>${esc(db.database)}</span>` : ''}
              </div>
            </div>
          </div>
          <p class="overview-desc">${overviewDescription}</p>
        </div>
        <div class="overview-actions">
          <button type="button" class="btn btn-secondary" data-action="edit-database-info">${icon(
            'pencil'
          )}编辑数据库信息</button>
          <button type="button" class="btn btn-primary" data-action="browse-first">浏览第一张表 ${icon(
            'arrowRight'
          )}</button>
        </div>
      </div>

      <div class="stat-grid">${stats}</div>

      <div class="overview-grid">
        <section class="panel">
          <div class="panel-head">
            <h2 class="panel-title">${icon('server')}${isGeneric ? '数据库信息' : '连接信息'}</h2>
            <span class="panel-note">${isGeneric ? 'DATABASE' : 'CONNECTION'}</span>
          </div>
          <div class="info-list">
            <div class="info-row"><span class="info-label">数据库引擎</span><span class="info-value"><span class="engine-pill"><span class="dot"></span>${esc(
              db.engine
            )}</span></span></div>
            <div class="info-row"><span class="info-label">连接地址</span><span class="info-value mono">${esc(
              db.endpoint || '—'
            )}</span></div>
            <div class="info-row"><span class="info-label">数据库名</span><span class="info-value mono">${esc(
              db.database || '—'
            )}</span></div>
            <div class="info-row"><span class="info-label">JDBC 驱动</span><span class="info-value mono">${esc(
              isGeneric ? '—' : db.driver || '未指定'
            )}</span></div>
          </div>
          <div class="conn-note">${connNote}</div>
        </section>

        <section class="panel">
          <div class="panel-head">
            <h2 class="panel-title">${icon('file')}模型信息</h2>
            <span class="panel-note">MODEL</span>
          </div>
          <div class="info-list">
            <div class="info-row"><span class="info-label">项目名称</span><span class="info-value">${esc(
              project.name
            )}</span></div>
            <div class="info-row"><span class="info-label">项目描述</span><span class="info-value">${esc(
              project.description || '—'
            )}</span></div>
            <div class="info-row"><span class="info-label">导入时间</span><span class="info-value mono">${esc(
              formatTimestamp(project.importedAt)
            )}</span></div>
            <div class="info-row"><span class="info-label">数据源文件</span><span class="info-value mono">${esc(
              project.sourceFile
            )}</span></div>
          </div>
        </section>
      </div>

      <div class="overview-stack">
        <section class="panel">
          <div class="panel-head">
            <h2 class="panel-title">${icon('folder')}业务分组</h2>
            <span class="panel-note">GROUPS · ${db.groupCount}</span>
          </div>
          ${groupsHtml}
        </section>

        <section class="panel">
          <div class="panel-head">
            <h2 class="panel-title">${icon('flow')}关联关系</h2>
            <span class="panel-note">RELATIONS · ${db.relationCount}</span>
          </div>
          ${relationsHtml}
        </section>
      </div>
    </div>`;
  }

  // ---------------------------------------------------------------------------
  // Sidebar + tree
  // ---------------------------------------------------------------------------

  function filterTree(db, rawQuery) {
    const query = normalize(rawQuery);
    const result = [];
    for (const group of db.groups || []) {
      const groupHit = query !== '' && normalize(group.name).includes(query);
      const tables = [];
      for (const table of group.tables || []) {
        if (!query) {
          tables.push({ table, fieldMatch: null });
          continue;
        }
        const tableHit = [table.key, table.name, table.comment].some((value) =>
          normalize(value).includes(query)
        );
        if (groupHit || tableHit) {
          tables.push({ table, fieldMatch: null });
          continue;
        }
        const field = (table.fields || []).find((candidate) =>
          [
            candidate.key,
            candidate.name,
            candidate.comment,
            candidate.displayType,
            candidate.baseType,
            candidate.domainKey,
            candidate.domainName,
          ].some((value) => normalize(value).includes(query))
        );
        if (field) tables.push({ table, fieldMatch: field });
      }
      if (!query || tables.length > 0) {
        result.push({ group, tables });
      }
    }
    return result;
  }

  function renderTree(projectId, db, activeKey) {
    const searching = isSearching();
    const query = state.ui.search.trim();
    const collapseSet = searching ? state.ui.searchCollapsedGroups : state.ui.collapsedGroups;
    const rootCollapsed = searching ? state.ui.searchRootCollapsed : state.ui.rootCollapsed;
    const groups = filterTree(db, query);
    const shownCount = groups.reduce((total, entry) => total + entry.tables.length, 0);

    const note = searching
      ? `<div class="tree-result-note">筛选结果 · ${shownCount} / ${db.tableCount} 张表</div>`
      : '';

    let children = '';
    if (!rootCollapsed) {
      if (groups.length === 0) {
        const empty = searching
          ? `${icon('search')}<strong>没有找到匹配的数据表</strong><span>试试更换关键词，或搜索字段名与数据类型。</span><br /><button type="button" data-action="clear-search">清除搜索</button>`
          : `${icon('table')}<strong>暂无数据表</strong><span>当前数据库中没有可浏览的数据表。</span>`;
        children = `<div class="tree-children"><div class="tree-empty">${empty}</div></div>`;
      } else {
        const groupHtml = groups
          .map(({ group, tables }) => {
            const open = !collapseSet.has(group.id);
            const tableHtml = tables
              .map(({ table, fieldMatch }) => {
                const active = table.key === activeKey;
                const secondary = fieldMatch
                  ? `字段 · ${fieldMatch.key}`
                  : table.name || '未命名数据表';
                return `<div class="tree-table-item">
                  <a class="tree-row tree-table-row${
                    active ? ' is-active' : ''
                  }" href="${tableUrl(projectId, db.id, table.key)}" data-link title="${esc(
                    `${table.key}${table.name ? ` · ${table.name}` : ''}`
                  )}"${active ? ' aria-current="page"' : ''}>
                    <span class="tree-table-icon">${icon('table')}</span>
                    <span class="tree-table-text">
                      <span class="tree-table-key">${esc(table.key)}</span>
                      <span class="tree-table-name${
                        fieldMatch ? ' is-match' : ''
                      }">${esc(secondary)}</span>
                    </span>
                    <span class="tree-field-count" title="${table.fieldCount} 个字段">${table.fieldCount}</span>
                  </a>
                  <button type="button" class="tree-table-delete" data-action="delete-table" data-database="${esc(
                    db.id
                  )}" data-table="${esc(table.key)}" data-name="${esc(
                    table.name || ''
                  )}" title="删除数据表" aria-label="删除数据表 ${esc(table.key)}">${icon('trash')}</button>
                </div>`;
              })
              .join('');

            return `<div class="tree-group">
              <button type="button" class="tree-row tree-group-row" data-action="toggle-group" data-group="${esc(
                group.id
              )}" aria-expanded="${open}">
                ${icon('chevronRight', `chevron${open ? ' is-open' : ''}`)}
                ${icon('folder', 'folder-icon')}
                <span class="tree-group-name">${esc(group.name)}</span>
                <span class="tree-group-count">${tables.length}</span>
              </button>
              ${
                open
                  ? `<div class="tree-children tree-tables">${tableHtml}</div>`
                  : ''
              }
            </div>`;
          })
          .join('');
        children = `<div class="tree-children">${groupHtml}</div>`;
      }
    }

    return `${note}<div class="tree">
      <div class="tree-root">
        <button type="button" class="tree-row tree-root-row" data-action="toggle-root" aria-expanded="${!rootCollapsed}">
          ${icon('chevronRight', `chevron${rootCollapsed ? '' : ' is-open'}`)}
          <span class="tree-root-icon">${icon('database')}</span>
          <span class="tree-root-text">
            <span class="tree-root-name">${esc(db.name)}</span>
            <span class="tree-root-meta">${
              searching
                ? `筛选出 ${shownCount} / ${db.tableCount} 张表`
                : `数据库 · 共 ${db.tableCount} 张表`
            }</span>
          </span>
          <span class="tree-group-count">${shownCount}</span>
        </button>
        ${children}
      </div>
    </div>`;
  }

  function renderSidebarHead(db) {
    return `<div class="sidebar-head">
      <div class="sidebar-kicker">SCHEMA TREE</div>
      <div class="sidebar-title-row">
        <h2 class="sidebar-title">数据表 <span class="count-badge">${db.tableCount}</span></h2>
        <div class="tree-tools">
          <button type="button" class="tool-btn" data-action="expand-all" title="展开全部分组" aria-label="展开全部分组">${icon(
            'chevronsDown'
          )}</button>
          <button type="button" class="tool-btn" data-action="collapse-all" title="折叠全部分组" aria-label="折叠全部分组">${icon(
            'chevronsUp'
          )}</button>
          <button type="button" class="tool-btn sidebar-close" data-action="close-sidebar" title="关闭目录" aria-label="关闭数据表目录">${icon(
            'x'
          )}</button>
        </div>
      </div>
      <div class="search-box${state.ui.search ? ' has-value' : ''}" id="tree-search-wrap">
        ${icon('search', 'search-icon')}
        <input id="tree-search" type="search" placeholder="搜索表名、字段或类型…" value="${esc(
          state.ui.search
        )}" autocomplete="off" spellcheck="false" aria-label="搜索数据表" />
        <button type="button" class="search-clear" data-action="clear-search" title="清除搜索" aria-label="清除搜索">${icon(
          'x'
        )}</button>
        <kbd class="search-kbd" aria-hidden="true">/</kbd>
      </div>
      <button type="button" class="btn btn-secondary btn-sm sidebar-add-table" data-action="add-table" data-database="${esc(
        db.id
      )}">${icon('plus')}新建表</button>
    </div>`;
  }

  function renderSidebarFoot(project) {
    return `<footer class="sidebar-foot">
      <div class="sidebar-foot-row">
        ${icon('database')}
        <strong>${esc(project.name)}</strong>
      </div>
      <div class="sidebar-foot-file" title="数据源：${esc(project.sourceFile)}">${esc(project.sourceFile)}</div>
    </footer>`;
  }

  // ---------------------------------------------------------------------------
  // Table view
  // ---------------------------------------------------------------------------

  function filterFields(fields, rawQuery) {
    const query = normalize(rawQuery);
    if (!query) return fields;
    return fields.filter((field) =>
      [
        field.key,
        field.name,
        field.comment,
        field.displayType,
        field.baseType,
        field.domainKey,
        field.domainName,
        field.defaultValue,
        field.primaryKey ? '主键 primary key' : '',
        field.notNull ? '非空 not null' : '',
        field.autoIncrement ? '自增 auto increment' : '',
      ].some((value) => normalize(value).includes(query))
    );
  }

  function typeTitle(field) {
    const parts = [];
    if (field.baseType) parts.push(`基础类型：${field.baseType}`);
    if (field.length) {
      parts.push(`长度：${field.length}${field.scale ? `，精度：${field.scale}` : ''}`);
    }
    if (field.typeOrigin === 'domain' && (field.domainKey || field.domainName)) {
      parts.push(
        `继承自数据域：${field.domainName || field.domainKey}${
          field.domainKey ? `（${field.domainKey}）` : ''
        }`
      );
    }
    return parts.join(' · ') || '未定义类型';
  }

  function typeNote(field) {
    if (field.typeOrigin === 'domain' && (field.domainKey || field.domainName)) {
      return `<span class="type-note is-domain">域 · ${esc(field.domainKey || field.domainName)}</span>`;
    }
    if (!field.displayType) {
      return `<span class="type-note">未定义类型</span>`;
    }
    return '';
  }

  function fieldBadges(field) {
    let badges = '';
    if (field.primaryKey) {
      badges += `<span class="badge badge-pk">${icon('key')}主键</span>`;
    }
    if (field.notNull) {
      badges += '<span class="badge badge-notnull">非空</span>';
    }
    if (field.autoIncrement) {
      badges += '<span class="badge badge-auto">自增</span>';
    }
    return badges ? `<div class="badge-row">${badges}</div>` : '<span class="dash">—</span>';
  }

  function renderFieldsRegion(table, rawQuery = state.ui.fieldSearch) {
    const query = normalize(rawQuery);
    const fields = filterFields(table.fields, rawQuery);
    if (fields.length === 0) {
      if (query) {
        return `<div class="inline-empty"><strong>没有匹配的字段</strong><span>没有找到包含「${esc(
          rawQuery.trim()
        )}」的字段。</span><br /><button type="button" data-action="clear-field-search">清除筛选</button></div>`;
      }
      return '<div class="inline-empty"><strong>暂无字段</strong><span>这张表还没有定义任何字段。</span></div>';
    }

    const rows = fields
      .map((field) => {
        const ordinal = table.fields.indexOf(field) + 1;
        const typeCode = field.displayType
          ? `<code class="type-code" title="${esc(typeTitle(field))}">${esc(field.displayType)}</code>`
          : `<code class="type-code is-undefined" title="${esc(typeTitle(field))}">未定义</code>`;
        const nameCell = field.name
          ? `<span>${esc(field.name)}</span>`
          : '<span class="dash">—</span>';
        const defaultValue = field.defaultValue
          ? `<code class="default-code">${esc(field.defaultValue)}</code>`
          : '<span class="dash">—</span>';
        const commentCell = field.comment
          ? `<span>${esc(field.comment)}</span>`
          : '<span class="dash">—</span>';
        return `<tr class="${field.primaryKey ? 'is-pk' : ''}">
          <td class="col-no" data-label="#">${pad2(ordinal)}</td>
          <td data-label="字段名">
            <div class="field-key-cell">
              <code>${esc(field.key)}</code>
              <button type="button" class="copy-inline" data-action="copy" data-copy="${esc(
                field.key
              )}" title="复制字段名" aria-label="复制字段名 ${esc(field.key)}">${icon('copy')}</button>
            </div>
          </td>
          <td data-label="中文名称">${nameCell}</td>
          <td data-label="数据类型"><div class="type-cell">${typeCode}${typeNote(field)}</div></td>
          <td data-label="约束">${fieldBadges(field)}</td>
          <td data-label="默认值">${defaultValue}</td>
          <td data-label="备注">${commentCell}</td>
        </tr>`;
      })
      .join('');

    return `<div class="table-scroll">
      <table class="data-table fields-table">
        <colgroup>
          <col class="col-ord" />
          <col class="col-field" />
          <col class="col-cn" />
          <col class="col-type" />
          <col class="col-rule" />
          <col class="col-default" />
          <col class="col-note" />
        </colgroup>
        <thead>
          <tr>
            <th scope="col">#</th>
            <th scope="col">字段名</th>
            <th scope="col">中文名称</th>
            <th scope="col">数据类型</th>
            <th scope="col">约束</th>
            <th scope="col">默认值</th>
            <th scope="col">备注</th>
          </tr>
        </thead>
        <tbody>${rows}</tbody>
      </table>
    </div>`;
  }

  function renderFieldsPanel(table) {
    const query = state.ui.fieldSearch;
    const filtered = filterFields(table.fields, query);
    const summary = query.trim()
      ? `筛选出 ${filtered.length} / ${table.fields.length} 个字段`
      : `共 ${table.fields.length} 个字段，主键 ${table.primaryKeyCount} 个`;

    return `<section class="panel fields-panel" id="tab-panel" role="tabpanel" aria-labelledby="tab-fields">
      <div class="panel-toolbar">
        <div class="toolbar-title">
          <h2>字段定义</h2>
          <p id="fields-summary">${summary}</p>
        </div>
        <div class="field-search${query ? ' has-value' : ''}" id="field-search-wrap">
          ${icon('search')}
          <input id="field-search" type="search" placeholder="筛选字段、类型或说明…" value="${esc(
            query
          )}" autocomplete="off" spellcheck="false" aria-label="筛选字段" />
          <button type="button" class="search-clear" data-action="clear-field-search" title="清除字段筛选" aria-label="清除字段筛选">${icon(
            'x'
          )}</button>
        </div>
      </div>
      <div id="fields-region">${renderFieldsRegion(table, query)}</div>
    </section>`;
  }

  function renderIndexesPanel(table) {
    const content = table.indexes.length
      ? `<div class="index-list">${table.indexes
          .map((index) => {
            const badge = index.unique
              ? '<span class="badge badge-unique">唯一索引</span>'
              : '<span class="badge badge-plain">普通索引</span>';
            const caption =
              index.caption && index.caption !== index.key
                ? `<span class="index-caption">${esc(index.caption)}</span>`
                : '';
            const fields = index.fields.length
              ? index.fields
                  .map((field) => {
                    const descending = field.order === 'D';
                    return `<span class="index-field-chip"><code>${esc(
                      field.key
                    )}</code><span class="index-order">${icon(
                      descending ? 'arrowDown' : 'arrowUp'
                    )}${descending ? '降序' : '升序'}</span></span>`;
                  })
                  .join('')
              : '<span class="dash">—</span>';
            return `<article class="index-card">
              <div class="index-card-head">
                <div class="index-id">
                  <span class="index-glyph">${icon('list')}</span>
                  <code class="index-name">${esc(index.key)}</code>
                  ${badge}
                  ${caption}
                </div>
                <span class="index-meta">${index.fields.length} 个字段</span>
              </div>
              <div class="index-fields">${fields}</div>
              ${index.comment ? `<p class="index-comment">${esc(index.comment)}</p>` : ''}
            </article>`;
          })
          .join('')}</div>`
      : emptyState('list', '暂无索引', '这张表暂未配置索引信息。主键字段可在「字段结构」中查看。');

    return `<section class="panel" id="tab-panel" role="tabpanel" aria-labelledby="tab-indexes">
      <div class="panel-head">
        <h2 class="panel-title">${icon('list')}索引定义</h2>
        <span class="panel-note">INDEXES · ${table.indexCount}</span>
      </div>
      ${content}
    </section>`;
  }

  function relSide(projectId, db, role, tableKey, tableName, field, isCurrent) {
    const nameLine =
      tableName && tableName !== tableKey ? `<small>${esc(tableName)}</small>` : '';
    return `<a class="rel-side${isCurrent ? ' is-current' : ''}" href="${tableUrl(
      projectId,
      db.id,
      tableKey
    )}" data-link title="查看数据表 ${esc(tableKey)}">
      <span class="rel-side-role">${role}${
        isCurrent ? '<span class="rel-current-tag">当前表</span>' : ''
      }</span>
      <span class="rel-side-table"><code>${esc(tableKey)}</code>${nameLine}</span>
      <span class="rel-side-field">${icon('key')}<code>${esc(field || '—')}</code></span>
    </a>`;
  }

  function renderRelationCard(projectId, db, relation, currentKey) {
    return `<article class="relation-card">
      <div class="relation-top">
        <span class="relation-top-label">${icon('flow')}字段关联</span>
        <span class="relation-diagram">${icon('layers')}关系图 · ${esc(
          relation.diagram || '未命名'
        )}</span>
      </div>
      <div class="relation-flow">
        ${relSide(
          projectId,
          db,
          '源表',
          relation.sourceTable,
          relation.sourceTableName,
          relation.sourceField,
          relation.sourceTable === currentKey
        )}
        <div class="relation-mid">
          <span class="relation-card-badge">${esc(relation.relation || '关联')}</span>
          <span class="relation-arrow">${icon('arrowRight')}</span>
        </div>
        ${relSide(
          projectId,
          db,
          '目标表',
          relation.targetTable,
          relation.targetTableName,
          relation.targetField,
          relation.targetTable === currentKey
        )}
      </div>
    </article>`;
  }

  function renderRelationsPanel(projectId, db, table, related) {
    const content = related.length
      ? `<div class="relation-list">${related
          .map((relation) => renderRelationCard(projectId, db, relation, table.key))
          .join('')}</div>`
      : emptyState('link', '暂无关联关系', '这张表在当前模型的关系图中没有与其他表建立关联。');

    return `<section class="panel" id="tab-panel" role="tabpanel" aria-labelledby="tab-relations">
      <div class="panel-head">
        <h2 class="panel-title">${icon('link')}关联关系</h2>
        <span class="panel-note">RELATIONS · ${related.length}</span>
      </div>
      ${content}
    </section>`;
  }

  function infoRow(label, value, mono = false) {
    return `<div class="info-row"><span class="info-label">${esc(label)}</span><span class="info-value${
      mono ? ' mono' : ''
    }">${value}</span></div>`;
  }

  function renderInfoPanel(db, table, related) {
    const pkFields = table.fields.filter((field) => field.primaryKey);
    const pkHtml = pkFields.length
      ? `<div class="pk-block"><div class="pk-block-title">主键字段</div><div class="pk-chips">${pkFields
          .map((field) => `<span class="pk-chip">${icon('key')}<code>${esc(field.key)}</code></span>`)
          .join('')}</div></div>`
      : '<div class="pk-block"><div class="pk-block-title">主键字段</div><span class="dash">未设置主键字段</span></div>';

    const properties = table.properties || [];
    const propsHtml = properties.length
      ? `<div class="props-list">${properties
          .map(
            (item) =>
              `<div class="props-row"><span class="props-key">${esc(
                item.key
              )}</span><span class="props-val">${esc(item.value)}</span></div>`
          )
          .join('')}</div>`
      : '<div class="inline-empty"><strong>暂无附加属性</strong><span>这张表没有额外的属性配置。</span></div>';

    return `<div class="info-tab-grid">
      <section class="panel" id="tab-panel" role="tabpanel" aria-labelledby="tab-info">
        <div class="panel-head">
          <h2 class="panel-title">${icon('table')}基础信息</h2>
          <span class="panel-note">TABLE</span>
        </div>
        <div class="panel-body">
          <div class="info-list">
            ${infoRow('物理表名', esc(table.key), true)}
            ${infoRow('中文名称', esc(table.name || '未命名'))}
            ${infoRow('所属分组', esc(table.groupName))}
            ${infoRow('表注释', esc(table.comment || '暂无注释'))}
            ${infoRow('模型 ID', esc(table.id || '—'), true)}
          </div>
        </div>
      </section>

      <section class="panel">
        <div class="panel-head">
          <h2 class="panel-title">${icon('key')}主键与统计</h2>
          <span class="panel-note">KEYS &amp; STATS</span>
        </div>
        <div class="panel-body">
          <div class="info-list">
            ${infoRow('字段数量', `${table.fieldCount} 个`)}
            ${infoRow('主键字段', `${pkFields.length} 个`)}
            ${infoRow('索引数量', `${table.indexCount} 个`)}
            ${infoRow('关联关系', `${related.length} 条`)}
          </div>
          ${pkHtml}
        </div>
      </section>

      <section class="panel props-panel">
        <div class="panel-head">
          <h2 class="panel-title">${icon('info')}附加属性</h2>
          <span class="panel-note">PROPERTIES · ${properties.length}</span>
        </div>
        ${propsHtml}
      </section>
    </div>`;
  }

  function renderActiveTab(projectId, db, table, related) {
    switch (state.ui.activeTab) {
      case 'indexes':
        return renderIndexesPanel(table);
      case 'relations':
        return renderRelationsPanel(projectId, db, table, related);
      case 'info':
        return renderInfoPanel(db, table, related);
      case 'fields':
      default:
        return renderFieldsPanel(table);
    }
  }

  function renderTableView(projectId, db, table) {
    const related = relatedRelations(db, table.key);
    const activeTab = state.ui.activeTab;
    const title = table.name || table.key;
    const comment = table.comment ? `<span class="table-comment">${esc(table.comment)}</span>` : '';

    const tabs = [
      { id: 'fields', label: '字段结构', count: table.fields.length },
      { id: 'indexes', label: '索引', count: table.indexes.length },
      { id: 'relations', label: '关联关系', count: related.length },
      { id: 'info', label: '表信息', count: null },
    ];
    const tabsHtml = tabs
      .map((tab) => {
        const active = activeTab === tab.id;
        const count = tab.count !== null ? `<span class="tab-count">${tab.count}</span>` : '';
        return `<button type="button" class="tab${active ? ' is-active' : ''}" id="tab-${
          tab.id
        }" role="tab" aria-selected="${active}" aria-controls="tab-panel" tabindex="${
          active ? 0 : -1
        }" data-action="select-tab" data-tab="${tab.id}">${tab.label}${count}</button>`;
      })
      .join('');

    return `<div class="table-view">
      <div class="table-head">
        <div class="page-kicker">
          <span>Table Structure</span><span class="sep">/</span><span class="kicker-cn">${esc(
            table.groupName
          )}</span><span class="sep">/</span><span class="kicker-cn">数据表</span>
        </div>
        <div class="table-title-row">
          <div>
            <h1 class="table-title">${esc(title)}</h1>
            <div class="table-identity">
              <button type="button" class="code-chip" data-action="copy" data-copy="${esc(
                table.key
              )}" title="复制表名" aria-label="复制表名 ${esc(table.key)}">${icon(
                'table'
              )}<code>${esc(table.key)}</code>${icon('copy')}</button>
              ${comment}
            </div>
          </div>
          <div class="table-actions">
            <button type="button" class="btn btn-secondary" data-action="copy" data-copy="${esc(
              table.key
            )}" aria-label="复制表名" title="复制表名">${icon('copy')}复制表名</button>
          </div>
        </div>
        <div class="meta-strip">
          <span class="meta-tag is-group">${icon('folder')}${esc(table.groupName)}</span>
          <span class="meta-tag">${icon('columns')}<strong>${table.fieldCount}</strong> 个字段</span>
          <span class="meta-tag">${icon('key')}<strong>${table.primaryKeyCount}</strong> 个主键字段</span>
          <span class="meta-tag">${icon('list')}<strong>${table.indexCount}</strong> 个索引</span>
          <span class="meta-tag">${icon('link')}<strong>${related.length}</strong> 条关联</span>
        </div>
      </div>
      <div class="tabs" role="tablist" aria-label="数据表结构">${tabsHtml}</div>
      ${renderActiveTab(projectId, db, table, related)}
    </div>`;
  }

  // ---------------------------------------------------------------------------
  // Detail shells, errors, skeleton
  // ---------------------------------------------------------------------------

  function renderDetailShell(payload, db, table) {
    const project = payload.project;
    const projectId = project.id;
    const activeKey = table ? table.key : null;

    return `<div class="detail-shell">
      ${renderDetailTopbar(project, db, table)}
      <div class="detail-layout">
        <div class="sidebar-overlay" data-action="close-sidebar" aria-hidden="true"></div>
        <aside class="sidebar" id="sidebar" aria-label="数据表目录">
          ${renderSidebarHead(db)}
          <nav class="sidebar-tree-wrap" id="tree-container" aria-label="${esc(
            db.name
          )} 数据表目录">${renderTree(projectId, db, activeKey)}</nav>
          ${renderSidebarFoot(project)}
        </aside>
        <main class="content ${engineClassFor(db.engineKey)}" id="main-content" tabindex="-1">
          <div class="mobile-bar">
            <button type="button" class="btn btn-secondary btn-sm mobile-tree-btn" data-action="toggle-sidebar" aria-controls="sidebar" aria-expanded="false">${icon(
              'menu'
            )}数据表目录 <span class="count-badge">${db.tableCount}</span></button>
            <span class="mobile-current">${table ? esc(table.key) : '数据库概览'}</span>
          </div>
          <div class="content-inner">
            ${table ? renderTableView(projectId, db, table) : renderOverview(projectId, db, project)}
          </div>
        </main>
      </div>
    </div>`;
  }

  function renderDetailSkeleton() {
    const rows = [
      ['', '82%'],
      ['', '64%'],
      ['is-child', '78%'],
      ['is-child', '70%'],
      ['is-child', '86%'],
      ['', '58%'],
      ['is-child', '74%'],
      ['is-child', '80%'],
    ]
      .map(
        ([rowClass, width]) =>
          `<div class="sk-tree-row ${rowClass}"><span class="skeleton sk-box"></span><span class="skeleton sk-line" style="width:${width}"></span></div>`
      )
      .join('');

    return `<div class="detail-shell detail-skeleton" aria-busy="true">
      <header class="topbar">
        <div class="topbar-inner">
          ${brandLink()}
          <span class="topbar-divider" aria-hidden="true"></span>
          <div class="breadcrumbs"><span class="skeleton sk-line" style="width:190px"></span></div>
          <div class="topbar-actions"><span class="skeleton sk-pill" style="width:112px"></span></div>
        </div>
      </header>
      <div class="detail-layout">
        <aside class="sidebar" aria-hidden="true">
          <div class="skeleton sk-line sk-side-title"></div>
          <div class="skeleton sk-search"></div>
          ${rows}
        </aside>
        <main class="content" id="main-content">
          <div class="content-inner">
            <div class="skeleton sk-line sk-kicker"></div>
            <div class="skeleton sk-title"></div>
            <div class="skeleton sk-line sk-sub"></div>
            <div class="sk-stat-grid">
              <div class="skeleton sk-stat"></div>
              <div class="skeleton sk-stat"></div>
              <div class="skeleton sk-stat"></div>
              <div class="skeleton sk-stat"></div>
            </div>
            <div class="skeleton sk-panel"></div>
            <div class="skeleton sk-panel tall"></div>
          </div>
        </main>
      </div>
    </div>`;
  }

  function renderProjectNotFound() {
    const message =
      state.project.error || '该项目不存在，可能已从本地项目库中移除。';
    return `<div class="simple-shell">
      ${renderSimpleTopbar('项目不存在')}
      <main id="main-content" class="state-page">
        ${stateCard({
          iconName: 'box',
          tone: 'warning',
          title: '项目不存在',
          message,
          actions: `<a class="btn btn-primary" href="/" data-link>${icon('grid')}返回项目库</a>`,
        })}
      </main>
    </div>`;
  }

  function renderProjectError() {
    return `<div class="simple-shell">
      ${renderSimpleTopbar('加载失败')}
      <main id="main-content" class="state-page">
        ${stateCard({
          iconName: 'alert',
          tone: 'danger',
          title: '项目加载失败',
          message: state.project.error || '加载项目数据时发生错误，请稍后重试。',
          actions: `<button type="button" class="btn btn-primary" data-action="retry-project">${icon(
            'refresh'
          )}重新加载</button><a class="btn btn-secondary" href="/" data-link>${icon(
            'grid'
          )}返回项目库</a>`,
        })}
      </main>
    </div>`;
  }

  function renderDatabaseNotFound(payload) {
    const project = payload.project;
    const dbId = state.route.dbId || '';
    return `<div class="simple-shell">
      ${renderDetailTopbar(project, null, null, { extraCrumb: '数据库未找到' })}
      <main id="main-content" class="state-page">
        ${stateCard({
          iconName: 'database',
          tone: 'warning',
          title: '数据库不存在',
          message: `项目「${project.name}」中没有 ID 为「${dbId}」的数据库连接。`,
          actions: `<a class="btn btn-primary" href="${projectUrl(project.id)}" data-link>${icon(
            'grid'
          )}返回项目概览</a><a class="btn btn-secondary" href="/" data-link>返回项目库</a>`,
        })}
      </main>
    </div>`;
  }

  function renderTableNotFound(payload, db, tableKey) {
    const project = payload.project;
    return `<div class="simple-shell">
      ${renderDetailTopbar(project, db, null, { extraCrumb: '未找到' })}
      <main id="main-content" class="state-page">
        ${stateCard({
          iconName: 'table',
          tone: 'warning',
          title: '数据表不存在',
          message: `数据库「${db.name}」中没有名为「${tableKey}」的数据表，它可能已从模型文件中移除。`,
          actions: `<a class="btn btn-primary" href="${dbUrl(
            project.id,
            db.id
          )}" data-link>${icon('grid')}返回数据库概览</a><a class="btn btn-secondary" href="${projectUrl(
            project.id
          )}" data-link>返回项目概览</a>`,
        })}
      </main>
    </div>`;
  }

  function renderNotFoundPage() {
    return `<div class="simple-shell">
      ${renderSimpleTopbar('页面未找到')}
      <main id="main-content" class="state-page">
        ${stateCard({
          iconName: 'alert',
          tone: 'warning',
          title: '页面不存在',
          message: '你访问的地址不存在，或者已经被移动。',
          actions: `<a class="btn btn-primary" href="/" data-link>${icon('grid')}返回项目库</a>`,
        })}
      </main>
    </div>`;
  }

  // ---------------------------------------------------------------------------
  // Master render
  // ---------------------------------------------------------------------------

  function render() {
    const app = document.getElementById('app');
    if (!app) return;
    const route = state.route;

    if (route.name === 'home') {
      app.innerHTML = renderHome();
      document.title = 'DBV · 数据库结构浏览器';
      return;
    }

    if (route.name === 'notFound') {
      app.innerHTML = renderNotFoundPage();
      document.title = '页面未找到 · DBV';
      return;
    }

    if (route.name !== 'project' && route.name !== 'detail') {
      app.innerHTML = '';
      return;
    }

    if (state.project.status === 'loading') {
      app.innerHTML = route.name === 'detail' ? renderDetailSkeleton() : renderProjectSkeleton();
      document.title = '正在加载项目… · DBV';
      return;
    }

    if (state.project.status === 'notFound') {
      app.innerHTML = renderProjectNotFound();
      document.title = '项目不存在 · DBV';
      return;
    }

    if (state.project.status === 'error' || !state.project.data) {
      app.innerHTML = renderProjectError();
      document.title = '项目加载失败 · DBV';
      return;
    }

    const payload = state.project.data;
    const project = payload.project;

    if (route.name === 'project') {
      app.innerHTML = renderProjectPage(payload);
      document.title = `${project.name} · DBV`;
      return;
    }

    const db = (payload.databases || []).find((item) => item.id === route.dbId);
    if (!db) {
      app.innerHTML = renderDatabaseNotFound(payload);
      document.title = '数据库不存在 · DBV';
      return;
    }

    const table = route.tableKey ? findTable(db, route.tableKey) : null;
    if (route.tableKey && !table) {
      app.innerHTML = renderTableNotFound(payload, db, route.tableKey);
      document.title = '数据表不存在 · DBV';
      return;
    }

    app.innerHTML = renderDetailShell(payload, db, table);
    document.title = table
      ? `${table.name || table.key} · ${db.name} · ${project.name} · DBV`
      : `${db.name} · ${project.name} · DBV`;

    if (pendingTreeScroll !== null) {
      const wrap = document.getElementById('tree-container');
      if (wrap) wrap.scrollTop = pendingTreeScroll;
      pendingTreeScroll = null;
    }
    syncSidebarClasses();
  }

  // ---------------------------------------------------------------------------
  // Partial DOM updates (keep input focus while typing / filtering)
  // ---------------------------------------------------------------------------

  function syncSidebarClasses() {
    const sidebar = document.getElementById('sidebar');
    const overlay = document.querySelector('.sidebar-overlay');
    const toggle = document.querySelector('[data-action="toggle-sidebar"]');
    const open = Boolean(state.ui.sidebarOpen && sidebar);
    if (sidebar) sidebar.classList.toggle('is-open', open);
    if (overlay) overlay.classList.toggle('is-open', open);
    if (toggle) toggle.setAttribute('aria-expanded', String(open));
    document.body.classList.toggle('sidebar-open', open);
  }

  function setSidebarOpen(open, { restoreFocus = false } = {}) {
    state.ui.sidebarOpen = Boolean(open);
    syncSidebarClasses();
    if (open) {
      const search = document.getElementById('tree-search');
      if (search) search.focus({ preventScroll: true });
    } else if (restoreFocus) {
      const toggle = document.querySelector('.mobile-tree-btn');
      if (toggle) toggle.focus({ preventScroll: true });
    }
  }

  function syncTreeSearchWrap() {
    const wrap = document.getElementById('tree-search-wrap');
    if (wrap) wrap.classList.toggle('has-value', state.ui.search.length > 0);
  }

  function updateTree({ focus = null, groupId = null, resetScroll = false } = {}) {
    const db = currentDb();
    const wrap = document.getElementById('tree-container');
    const projectId = currentProjectId();
    if (!db || !wrap || !projectId) return;

    const previousScroll = wrap.scrollTop;
    wrap.innerHTML = renderTree(projectId, db, state.route.tableKey || null);
    wrap.scrollTop = resetScroll ? 0 : previousScroll;
    syncTreeSearchWrap();

    if (focus === 'root') {
      const root = wrap.querySelector('.tree-root-row');
      if (root) root.focus({ preventScroll: true });
    } else if (focus === 'group') {
      const buttons = Array.from(wrap.querySelectorAll('.tree-group-row'));
      const target = buttons.find((button) => button.dataset.group === groupId);
      if (target) target.focus({ preventScroll: true });
    }
  }

  function clearTreeSearch() {
    state.ui.search = '';
    state.ui.searchCollapsedGroups = new Set();
    state.ui.searchRootCollapsed = false;
    const input = document.getElementById('tree-search');
    if (input) input.value = '';
    updateTree({ resetScroll: true });
    if (input) input.focus({ preventScroll: true });
  }

  function updateFieldsRegion() {
    const table = currentTable();
    const region = document.getElementById('fields-region');
    if (!table || !region) return;
    const query = state.ui.fieldSearch;
    region.innerHTML = renderFieldsRegion(table, query);

    const summary = document.getElementById('fields-summary');
    if (summary) {
      summary.textContent = query.trim()
        ? `筛选出 ${filterFields(table.fields, query).length} / ${table.fields.length} 个字段`
        : `共 ${table.fields.length} 个字段，主键 ${table.primaryKeyCount} 个`;
    }
    const wrap = document.getElementById('field-search-wrap');
    if (wrap) wrap.classList.toggle('has-value', query.length > 0);
  }

  function clearFieldSearch() {
    state.ui.fieldSearch = '';
    const input = document.getElementById('field-search');
    if (input) input.value = '';
    updateFieldsRegion();
    if (input) input.focus({ preventScroll: true });
  }

  function updateTableTab() {
    const payload = state.project.data;
    const db = currentDb();
    const table = currentTable();
    const inner = document.querySelector('#main-content .content-inner');
    const projectId = currentProjectId();
    if (!payload || !db || !table || !inner || !projectId) return;

    inner.innerHTML = renderTableView(projectId, db, table);

    const tabs = inner.querySelector('.tabs');
    if (tabs) {
      const topbar = document.querySelector('.topbar');
      const offset = (topbar ? topbar.getBoundingClientRect().height : 0) + 12;
      const target = tabs.getBoundingClientRect().top + window.scrollY - offset;
      window.scrollTo(0, Math.max(0, target));
    }
    const activeTab = inner.querySelector('.tab.is-active');
    if (activeTab) activeTab.focus({ preventScroll: true });
  }

  // ---------------------------------------------------------------------------
  // Toast + clipboard
  // ---------------------------------------------------------------------------

  function showToast(message, { error = false } = {}) {
    const root = document.getElementById('toast-root');
    if (!root) return;
    const toast = document.createElement('div');
    toast.className = `toast${error ? ' is-error' : ''}`;
    toast.innerHTML = `${icon(error ? 'alert' : 'check')}<span>${esc(message)}</span>`;
    root.appendChild(toast);
    while (root.children.length > 3) root.firstElementChild.remove();
    window.setTimeout(() => {
      toast.classList.add('is-leaving');
      window.setTimeout(() => toast.remove(), 220);
    }, 2200);
  }

  async function copyText(text) {
    try {
      if (navigator.clipboard && window.isSecureContext) {
        await navigator.clipboard.writeText(text);
        return true;
      }
    } catch (_error) {
      // Fall through to the legacy path.
    }
    try {
      const textarea = document.createElement('textarea');
      textarea.value = text;
      textarea.setAttribute('readonly', '');
      textarea.style.position = 'fixed';
      textarea.style.top = '0';
      textarea.style.left = '0';
      textarea.style.opacity = '0';
      document.body.appendChild(textarea);
      textarea.focus();
      textarea.select();
      const ok = document.execCommand('copy');
      textarea.remove();
      return ok;
    } catch (_error) {
      return false;
    }
  }

  async function handleCopy(button) {
    const text = button.dataset.copy || '';
    if (!text) return;
    const ok = await copyText(text);
    if (ok) {
      const display = text.length > 34 ? `${text.slice(0, 33)}…` : text;
      showToast(`已复制 ${display}`);
    } else {
      showToast('复制失败，请手动选择文本后复制。', { error: true });
    }
  }

  // ---------------------------------------------------------------------------
  // Events
  // ---------------------------------------------------------------------------

  function handleClick(event) {
    if (event.target && event.target.classList && event.target.classList.contains('modal-backdrop')) {
      closeModal();
      return;
    }

    const link = event.target.closest('a[data-link]');
    if (
      link &&
      event.button === 0 &&
      !event.metaKey &&
      !event.ctrlKey &&
      !event.shiftKey &&
      !event.altKey
    ) {
      event.preventDefault();
      navigate(link.getAttribute('href'));
      return;
    }

    const target = event.target.closest('[data-action]');
    if (!target) return;
    const action = target.dataset.action;

    switch (action) {
      case 'trigger-import': {
        if (state.import && state.import.active) break;
        const input = document.getElementById('import-input');
        if (input) input.click();
        break;
      }

      case 'dismiss-import':
        state.import = null;
        updateImportStatus();
        break;

      case 'start-rename': {
        const projectId = target.dataset.project || '';
        const currentName = target.dataset.name || '';
        const currentDescription = target.dataset.description || '';
        if (projectId) startRename(projectId, currentName, currentDescription);
        break;
      }

      case 'cancel-rename':
        cancelRename();
        break;

      case 'add-database': {
        const projectId = target.dataset.project || currentProjectId();
        openDatabaseFormModal('add', projectId, null, '');
        break;
      }

      case 'edit-database': {
        const projectId = target.dataset.project || currentProjectId();
        const databaseId = target.dataset.database || '';
        const databaseName = target.dataset.name || '';
        if (databaseId) openDatabaseFormModal('edit', projectId, databaseId, databaseName);
        break;
      }

      case 'delete-database': {
        const projectId = target.dataset.project || currentProjectId();
        const databaseId = target.dataset.database || '';
        const databaseName = target.dataset.name || '未命名数据库';
        if (databaseId) openDeleteDatabaseModal(projectId, databaseId, databaseName);
        break;
      }

      case 'delete-project': {
        const projectId = target.dataset.project || '';
        const projectName = target.dataset.name || '未命名项目';
        if (projectId) openDeleteModal(projectId, projectName);
        break;
      }

      case 'modal-cancel':
        closeModal();
        break;

      case 'modal-confirm-delete':
        confirmDeleteProject();
        break;

      case 'modal-confirm-database-delete':
        confirmDeleteDatabase();
        break;

      case 'edit-database-info':
        openDatabaseInfoModal();
        break;

      case 'add-table': {
        const db = currentDb();
        const databaseId = target.dataset.database || (db ? db.id : '');
        if (databaseId) openTableFormModal(databaseId);
        break;
      }

      case 'delete-table': {
        const projectId = target.dataset.project || currentProjectId();
        const databaseId = target.dataset.database || (currentDb() ? currentDb().id : '');
        const tableKey = target.dataset.table || '';
        const tableName = target.dataset.name || '';
        if (databaseId && tableKey) {
          openDeleteTableModal(projectId, databaseId, tableKey, tableName);
        }
        break;
      }

      case 'modal-confirm-table-delete':
        confirmDeleteTable();
        break;

      case 'toggle-sidebar':
        setSidebarOpen(!state.ui.sidebarOpen);
        break;

      case 'close-sidebar':
        setSidebarOpen(false, { restoreFocus: true });
        break;

      case 'retry-home':
        state.home.status = 'idle';
        state.home.error = '';
        loadHome();
        break;

      case 'retry-project':
        if (state.route.pid) loadProject(state.route.pid);
        break;

      case 'browse-first': {
        const db = currentDb();
        const projectId = currentProjectId();
        if (!db || !projectId) break;
        const first = db.groups.flatMap((group) => group.tables || [])[0];
        if (first) navigate(tableUrl(projectId, db.id, first.key));
        break;
      }

      case 'toggle-root': {
        if (isSearching()) {
          state.ui.searchRootCollapsed = !state.ui.searchRootCollapsed;
        } else {
          state.ui.rootCollapsed = !state.ui.rootCollapsed;
        }
        updateTree({ focus: 'root' });
        break;
      }

      case 'toggle-group': {
        const groupId = target.dataset.group || '';
        const set = isSearching()
          ? state.ui.searchCollapsedGroups
          : state.ui.collapsedGroups;
        if (set.has(groupId)) set.delete(groupId);
        else set.add(groupId);
        updateTree({ focus: 'group', groupId });
        break;
      }

      case 'expand-all': {
        const set = isSearching()
          ? state.ui.searchCollapsedGroups
          : state.ui.collapsedGroups;
        set.clear();
        updateTree();
        break;
      }

      case 'collapse-all': {
        const db = currentDb();
        if (!db) break;
        const set = isSearching()
          ? state.ui.searchCollapsedGroups
          : state.ui.collapsedGroups;
        set.clear();
        for (const group of db.groups) set.add(group.id);
        updateTree();
        break;
      }

      case 'clear-search':
        clearTreeSearch();
        break;

      case 'clear-field-search':
        clearFieldSearch();
        break;

      case 'select-tab': {
        const tab = target.dataset.tab;
        if (!tab || tab === state.ui.activeTab) break;
        state.ui.activeTab = tab;
        state.ui.fieldSearch = '';
        updateTableTab();
        break;
      }

      case 'copy':
        handleCopy(target);
        break;

      default:
        break;
    }
  }

  function handleInput(event) {
    const target = event.target;
    if (!target) return;

    if (target.id === 'tree-search') {
      state.ui.search = target.value;
      state.ui.searchCollapsedGroups = new Set();
      state.ui.searchRootCollapsed = false;
      updateTree({ resetScroll: true });
      return;
    }

    if (target.id === 'field-search') {
      state.ui.fieldSearch = target.value;
      updateFieldsRegion();
      return;
    }

    if (target.id === 'rename-input' && state.rename) {
      state.rename.value = target.value;
      clearRenameError(target);
      return;
    }

    if (target.id === 'edit-description' && state.rename) {
      state.rename.description = target.value;
      clearRenameError(target);
      return;
    }

    if (
      target.id === 'database-name-input' &&
      state.modal &&
      state.modal.type === 'database-form'
    ) {
      state.modal.value = target.value;
      if (state.modal.error) {
        state.modal.error = '';
        const errorBox = document.querySelector('#modal-root .modal-error');
        if (errorBox) errorBox.remove();
        target.setAttribute('aria-invalid', 'false');
      }
      return;
    }

    if (
      state.modal &&
      (state.modal.type === 'database-info' || state.modal.type === 'table-form')
    ) {
      const fields = {
        'db-info-name': 'name',
        'db-info-host': 'host',
        'db-info-port': 'port',
        'db-info-database': 'database',
        'db-info-driver': 'driver',
        'table-key-input': 'key',
        'table-name-input': 'name',
      };
      const field = fields[target.id];
      if (field) {
        state.modal[field] = target.value;
        clearModalInputError(target);
      }
    }
  }

  function handleSubmit(event) {
    if (!event.target) return;
    if (event.target.id === 'rename-form') {
      event.preventDefault();
      submitRename();
      return;
    }
    if (event.target.id === 'database-form') {
      event.preventDefault();
      submitDatabaseForm();
      return;
    }
    if (event.target.id === 'database-info-form') {
      event.preventDefault();
      submitDatabaseInfo();
      return;
    }
    if (event.target.id === 'table-form') {
      event.preventDefault();
      submitTableForm();
    }
  }

  function handleChange(event) {
    const target = event.target;
    if (!target) return;

    if (target.id === 'import-input') {
      const files = Array.from(target.files || []);
      target.value = '';
      if (files.length) importFiles(files);
      return;
    }

    if (target.id === 'table-group-select' && state.modal && state.modal.type === 'table-form') {
      state.modal.groupId = target.value;
      clearModalInputError(target);
      return;
    }

    if (target.id === 'db-info-engine' && state.modal && state.modal.type === 'database-info') {
      const key = target.value;
      const known = ENGINE_OPTIONS.find((option) => option.key === key);
      const option = engineOption(key, state.modal.engineLabel);
      state.modal.engineKey = key;
      state.modal.engineLabel = option.label;
      if (key === 'generic') {
        state.modal.host = '';
        state.modal.port = '';
        state.modal.database = '';
        state.modal.driver = '';
      } else if (known) {
        state.modal.driver = known.driver;
      }
      clearModalInputError(target);
      renderModal();
      focusModalField('db-info-engine');
    }
  }

  function trapModalFocus(event) {
    const card = document.querySelector('#modal-root .modal-card');
    if (!card) return;
    const focusable = Array.from(
      card.querySelectorAll('button:not([disabled]), [href], input:not([disabled])')
    ).filter((element) => element.offsetParent !== null);
    if (!focusable.length) {
      event.preventDefault();
      return;
    }
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    const activeInside = card.contains(document.activeElement);
    if (event.shiftKey) {
      if (!activeInside || document.activeElement === first) {
        event.preventDefault();
        last.focus();
      }
    } else if (!activeInside || document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  function handleKeydown(event) {
    const target = event.target;
    const tag = target && target.tagName ? target.tagName.toLowerCase() : '';
    const typing =
      tag === 'input' ||
      tag === 'textarea' ||
      tag === 'select' ||
      Boolean(target && target.isContentEditable);

    // Modal takes priority over every other shortcut.
    if (state.modal) {
      if (event.key === 'Escape') {
        event.preventDefault();
        closeModal();
      } else if (event.key === 'Tab') {
        trapModalFocus(event);
      }
      return;
    }

    if (event.key === 'Escape' && state.rename) {
      event.preventDefault();
      cancelRename();
      return;
    }

    if (event.key === 'Escape') {
      if (state.ui.sidebarOpen) {
        event.preventDefault();
        setSidebarOpen(false, { restoreFocus: true });
        return;
      }
      if (target && target.id === 'tree-search' && target.value) {
        event.preventDefault();
        clearTreeSearch();
        return;
      }
      if (target && target.id === 'field-search' && target.value) {
        event.preventDefault();
        clearFieldSearch();
        return;
      }
    }

    if (event.key === '/' && !typing && !event.metaKey && !event.ctrlKey && !event.altKey) {
      const search = document.getElementById('tree-search');
      if (search) {
        event.preventDefault();
        search.focus();
        search.select();
      }
      return;
    }

    if (target && target.closest && target.closest('.tab')) {
      const order = ['fields', 'indexes', 'relations', 'info'];
      let index = Math.max(0, order.indexOf(state.ui.activeTab));
      let handled = false;
      if (event.key === 'ArrowRight') {
        index = (index + 1) % order.length;
        handled = true;
      } else if (event.key === 'ArrowLeft') {
        index = (index - 1 + order.length) % order.length;
        handled = true;
      } else if (event.key === 'Home') {
        index = 0;
        handled = true;
      } else if (event.key === 'End') {
        index = order.length - 1;
        handled = true;
      }
      if (handled) {
        event.preventDefault();
        if (order[index] !== state.ui.activeTab) {
          state.ui.activeTab = order[index];
          state.ui.fieldSearch = '';
          updateTableTab();
        }
      }
    }
  }

  function init() {
    window.addEventListener('popstate', () => {
      pendingTreeScroll = null;
      syncRoute();
    });
    window.addEventListener('resize', () => {
      if (state.ui.sidebarOpen && window.innerWidth > 1180) {
        setSidebarOpen(false);
      }
    });
    document.addEventListener('click', handleClick);
    document.addEventListener('input', handleInput);
    document.addEventListener('change', handleChange);
    document.addEventListener('submit', handleSubmit);
    document.addEventListener('keydown', handleKeydown);
    syncRoute();
  }

  init();
})();
