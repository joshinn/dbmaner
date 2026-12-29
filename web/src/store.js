import { reactive } from 'vue';
import { apiDelete, apiGet, apiJson, apiUploadProject, errorMessage } from './api';
import { toastError, toastSuccess } from './toast';
import { charLength, findTableGroup } from './utils';

export const store = reactive({
  home: { status: 'idle', projects: [], error: '' },
  project: { status: 'idle', id: null, data: null, error: '', notFound: false },
  projectCache: new Map(),
  importJob: null,
  modal: null,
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
});

export function resetUiForDatabase() {
  store.ui.sidebarOpen = false;
  store.ui.collapsedGroups = new Set();
  store.ui.rootCollapsed = false;
  store.ui.search = '';
  store.ui.searchCollapsedGroups = new Set();
  store.ui.searchRootCollapsed = false;
  store.ui.activeTab = 'fields';
  store.ui.fieldSearch = '';
}

export function isSearching() {
  return store.ui.search.trim().length > 0;
}

export function currentProjectId() {
  return store.project.data?.project?.id || '';
}

export function currentDb(dbId) {
  if (!store.project.data) return null;
  return (store.project.data.databases || []).find((db) => db.id === dbId) || null;
}

export function applyProjectPayload(payload) {
  if (!payload || !payload.project) return;
  const projectId = payload.project.id;
  store.projectCache.set(projectId, payload);
  if (store.project.id === projectId) {
    store.project = { status: 'ready', id: projectId, data: payload, error: '', notFound: false };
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
  store.home.projects = (store.home.projects || []).map((project) =>
    project.id === projectId
      ? { ...project, ...payload.project, databaseCount: databases.length, databases }
      : project
  );
}

export async function loadHome() {
  store.home = { status: 'loading', projects: store.home.projects, error: '' };
  try {
    const data = await apiGet('/api/projects');
    store.home = {
      status: 'ready',
      projects: Array.isArray(data.projects) ? data.projects : [],
      error: '',
    };
  } catch (error) {
    store.home = {
      status: 'error',
      projects: [],
      error: errorMessage(error, '加载项目库失败。'),
    };
  }
}

export async function loadProject(id) {
  store.project = {
    status: 'loading',
    id,
    data: store.projectCache.get(id) || null,
    error: '',
    notFound: false,
  };
  try {
    const payload = await apiGet(`/api/projects/${encodeURIComponent(id)}`);
    store.projectCache.set(id, payload);
    if (store.project.id !== id) return;
    store.project = { status: 'ready', id, data: payload, error: '', notFound: false };
  } catch (error) {
    if (store.project.id !== id) return;
    store.project = {
      status: error?.status === 404 ? 'notFound' : 'error',
      id,
      data: null,
      error: errorMessage(error, '加载项目失败。'),
      notFound: false,
    };
  }
}

export async function importFiles(fileList) {
  const files = Array.from(fileList || []);
  if (!files.length || store.importJob?.active) return;

  store.importJob = {
    active: true,
    total: files.length,
    done: 0,
    currentName: files[0].name || '未命名项目.json',
    imported: 0,
    duplicates: 0,
    errors: [],
    finished: false,
  };

  for (let index = 0; index < files.length; index += 1) {
    const file = files[index];
    store.importJob.currentName = file.name || '未命名项目.json';
    store.importJob.done = index;
    try {
      const result = await apiUploadProject(file);
      if (result?.created) store.importJob.imported += 1;
      else store.importJob.duplicates += 1;
    } catch (error) {
      store.importJob.errors.push({
        file: file.name || '未命名项目.json',
        message: errorMessage(error, '导入失败'),
      });
    }
    store.importJob.done = index + 1;
  }

  store.importJob.active = false;
  store.importJob.finished = true;
  store.importJob.currentName = '';

  let refreshFailed = false;
  try {
    const data = await apiGet('/api/projects');
    store.home = {
      status: 'ready',
      projects: Array.isArray(data.projects) ? data.projects : [],
      error: '',
    };
  } catch (_error) {
    refreshFailed = true;
  }

  const summary = store.importJob;
  if (refreshFailed) {
    toastError('导入流程已结束，但项目列表刷新失败，请重新加载页面。');
  } else if (summary.errors.length > 0) {
    toastError('部分文件导入失败，请查看导入结果。');
  } else if (summary.imported > 0) {
    toastSuccess(`已导入 ${summary.imported} 个项目`);
  } else if (summary.duplicates > 0) {
    toastSuccess('文件已存在，已跳过重复导入');
  }
}

export function dismissImport() {
  store.importJob = null;
}

// ---------------------------------------------------------------------------
// Modals
// ---------------------------------------------------------------------------

export function openDeleteProjectModal(projectId, projectName) {
  store.modal = {
    type: 'delete-project',
    projectId,
    projectName,
    busy: false,
    error: '',
  };
}

export function openDatabaseFormModal(mode, projectId, databaseId, value) {
  if (!projectId) return;
  store.modal = {
    type: 'database-form',
    mode: mode === 'edit' ? 'edit' : 'add',
    projectId,
    databaseId: databaseId || null,
    value: value || '',
    busy: false,
    error: '',
  };
}

export function openDeleteDatabaseModal(projectId, databaseId, databaseName, projectName) {
  if (!projectId || !databaseId) return;
  store.modal = {
    type: 'delete-database',
    projectId,
    databaseId,
    databaseName: databaseName || '未命名数据库',
    projectName: projectName || '当前项目',
    busy: false,
    error: '',
  };
}

export function openDatabaseInfoModal(db) {
  if (!db) return;
  store.modal = {
    type: 'database-info',
    projectId: currentProjectId(),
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
  };
}

export function openTableFormModal(db, activeTable) {
  if (!db) return;
  const groups = db.groups || [];
  let groupId = groups[0] ? groups[0].id : '';
  if (activeTable && groups.some((group) => group.id === activeTable.groupId)) {
    groupId = activeTable.groupId;
  }
  store.modal = {
    type: 'table-form',
    projectId: currentProjectId(),
    databaseId: db.id,
    key: '',
    name: '',
    groupId,
    busy: false,
    error: '',
  };
}

export function openDeleteTableModal(projectId, databaseId, db, tableKey, tableName, projectName) {
  if (!projectId || !databaseId || !tableKey) return;
  const group = findTableGroup(db, tableKey);
  store.modal = {
    type: 'delete-table',
    projectId,
    databaseId,
    tableKey,
    tableName: tableName || '',
    groupName: group?.name || '',
    projectName: projectName || '当前项目',
    busy: false,
    error: '',
  };
}

export function closeModal() {
  if (!store.modal || store.modal.busy) return;
  store.modal = null;
}

export async function confirmDeleteProject(onDeleted) {
  const modal = store.modal;
  if (!modal || modal.busy) return;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    await apiDelete(`/api/projects/${encodeURIComponent(modal.projectId)}`);
    store.modal = null;
    if (store.rename?.projectId === modal.projectId) store.rename = null;
    store.projectCache.delete(modal.projectId);
    if (store.project.id === modal.projectId) {
      store.project = { status: 'idle', id: null, data: null, error: '', notFound: false };
    }
    store.home.projects = (store.home.projects || []).filter((p) => p.id !== modal.projectId);
    toastSuccess(`已移除项目「${modal.projectName}」`);
    if (onDeleted) onDeleted(modal.projectId);
  } catch (error) {
    store.modal = { ...modal, busy: false, error: errorMessage(error, '移除失败。') };
  }
}

export async function submitDatabaseForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'database-form' || modal.busy) return;
  const { mode, projectId, databaseId } = modal;
  const isEdit = mode === 'edit';
  const name = String(modal.value == null ? '' : modal.value).trim();

  if (!name) {
    store.modal = { ...modal, error: '数据库名称不能为空。' };
    return;
  }
  if (charLength(name) > 80) {
    store.modal = { ...modal, error: '数据库名称不能超过 80 个字符。' };
    return;
  }

  store.modal = { ...modal, busy: true, error: '' };
  const baseUrl = `/api/projects/${encodeURIComponent(projectId)}/databases`;
  const url = isEdit ? `${baseUrl}/${encodeURIComponent(databaseId)}` : baseUrl;
  try {
    const data = await apiJson(isEdit ? 'PATCH' : 'POST', url, { name });
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess(isEdit ? '数据库名称已更新' : `已添加数据库「${name}」`);
    if (onDone) onDone({ isEdit, projectId, databaseId });
  } catch (error) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(error, '保存失败，请稍后重试。'),
    };
  }
}

export async function confirmDeleteDatabase(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'delete-database' || modal.busy) return;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiDelete(
      `/api/projects/${encodeURIComponent(modal.projectId)}/databases/${encodeURIComponent(
        modal.databaseId
      )}`
    );
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess(`已删除数据库「${modal.databaseName}」`);
    if (onDone) onDone(modal.projectId);
  } catch (error) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(error, '删除失败，请稍后重试。'),
    };
  }
}

export async function submitDatabaseInfo(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'database-info' || modal.busy) return;
  const { projectId, databaseId, engineKey } = modal;
  const isGeneric = engineKey === 'generic';
  const name = String(modal.name == null ? '' : modal.name).trim();
  const host = isGeneric ? '' : String(modal.host == null ? '' : modal.host).trim();
  const portText = isGeneric ? '' : String(modal.port == null ? '' : modal.port).trim();
  const database = isGeneric ? '' : String(modal.database == null ? '' : modal.database).trim();
  const driver = isGeneric ? '' : String(modal.driver == null ? '' : modal.driver).trim();

  let error = '';
  if (!name) error = '数据库名称不能为空。';
  else if (charLength(name) > 80) error = '数据库名称不能超过 80 个字符。';
  else if (
    !isGeneric &&
    portText &&
    (!/^\d+$/.test(portText) || Number(portText) < 1 || Number(portText) > 65535)
  ) {
    error = '端口必须是 1-65535 之间的整数，或留空。';
  }
  if (error) {
    store.modal = { ...modal, error };
    return;
  }

  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson(
      'PATCH',
      `/api/projects/${encodeURIComponent(projectId)}/databases/${encodeURIComponent(
        databaseId
      )}/info`,
      {
        name,
        engineKey,
        host,
        port: portText === '' ? null : portText,
        database,
        driver,
      }
    );
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess('数据库信息已更新');
    if (onDone) onDone({ projectId, databaseId });
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '保存失败，请稍后重试。'),
    };
  }
}

export async function submitTableForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'table-form' || modal.busy) return;
  const { projectId, databaseId } = modal;
  const key = String(modal.key == null ? '' : modal.key).trim();
  const name = String(modal.name == null ? '' : modal.name).trim();
  const db = currentDb(databaseId);
  const groups = db ? db.groups || [] : [];
  let groupId = String(modal.groupId || '');
  if (groups.length && !groups.some((group) => group.id === groupId)) {
    groupId = groups[0].id;
  }

  let error = '';
  if (!key) error = '表名不能为空。';
  else if (charLength(key) > 64) error = '表名不能超过 64 个字符。';
  else if (!/^[\p{L}\p{N}_\-$]+$/u.test(key)) {
    error = '表名只能包含字母、数字、下划线、连字符或 $（不能包含空格或特殊符号）。';
  } else if (charLength(name) > 80) {
    error = '显示名称不能超过 80 个字符。';
  }

  if (error) {
    store.modal = { ...modal, groupId, error };
    return;
  }

  store.modal = { ...modal, groupId, busy: true, error: '' };
  try {
    const data = await apiJson('POST', `/api/projects/${encodeURIComponent(projectId)}/tables`, {
      key,
      name,
      groupId,
    });
    store.modal = null;
    applyProjectPayload(data);
    store.ui.search = '';
    store.ui.searchCollapsedGroups = new Set();
    store.ui.searchRootCollapsed = false;
    store.ui.rootCollapsed = false;
    store.ui.collapsedGroups.delete(groupId);
    toastSuccess(`已创建表「${key}」`);
    if (onDone) onDone({ projectId, databaseId, key, groupId });
  } catch (requestError) {
    store.modal = {
      ...modal,
      groupId,
      busy: false,
      error: errorMessage(requestError, '创建失败，请稍后重试。'),
    };
  }
}

export async function confirmDeleteTable(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'delete-table' || modal.busy) return;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiDelete(
      `/api/projects/${encodeURIComponent(modal.projectId)}/tables/${encodeURIComponent(
        modal.tableKey
      )}`
    );
    applyProjectPayload(data);
    store.modal = null;
    toastSuccess(`已删除表「${modal.tableKey}」`);
    if (onDone) onDone(modal);
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '删除失败，请稍后重试。'),
    };
  }
}

// ---------------------------------------------------------------------------
// Inline project editing
// ---------------------------------------------------------------------------

export function startRename(project) {
  if (store.rename?.busy) return;
  store.rename = {
    projectId: project.id,
    value: project.name || '',
    description: project.description || '',
    busy: false,
    error: '',
  };
}

export function cancelRename() {
  if (!store.rename || store.rename.busy) return;
  store.rename = null;
}

export async function submitRename() {
  const rename = store.rename;
  if (!rename || rename.busy) return;
  const projectId = rename.projectId;
  const name = String(rename.value == null ? '' : rename.value).trim();
  const description = String(rename.description == null ? '' : rename.description).trim();

  if (!name) {
    store.rename = { ...rename, error: '项目名称不能为空。' };
    return;
  }
  if (charLength(name) > 80) {
    store.rename = { ...rename, error: '项目名称不能超过 80 个字符。' };
    return;
  }
  if (charLength(description) > 300) {
    store.rename = { ...rename, error: '项目描述不能超过 300 个字符。' };
    return;
  }

  store.rename = { ...rename, busy: true, error: '' };
  try {
    const data = await apiJson('PATCH', `/api/projects/${encodeURIComponent(projectId)}`, {
      name,
      description,
    });
    const updated = data?.project || null;
    const savedName = updated?.name || name;
    const savedDescription = typeof updated?.description === 'string' ? updated.description : description;

    const payload = store.project.data;
    if (payload?.project?.id === projectId) {
      payload.project.name = savedName;
      payload.project.description = savedDescription;
      store.projectCache.set(projectId, payload);
    }
    store.home.projects = (store.home.projects || []).map((project) =>
      project.id === projectId
        ? { ...project, ...(updated || {}), name: savedName, description: savedDescription }
        : project
    );
    store.rename = null;
    toastSuccess('项目信息已更新');
  } catch (error) {
    store.rename = {
      ...rename,
      busy: false,
      error: errorMessage(error, '保存失败，请稍后重试。'),
    };
  }
}
