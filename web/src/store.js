import { reactive } from 'vue';
import { apiDelete, apiGet, apiJson, apiUploadProject, errorMessage } from './api';
import { toastError, toastSuccess } from './toast';
import { charLength, findTableGroup, LIMITS } from './utils';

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

export function openGroupFormModal(projectId) {
  if (!projectId) return;
  store.modal = {
    type: 'group-form',
    mode: 'add',
    projectId,
    groupId: null,
    name: '',
    busy: false,
    error: '',
  };
}

export function openGroupEditModal(projectId, group) {
  if (!projectId || !group?.id) return;
  store.modal = {
    type: 'group-form',
    mode: 'edit',
    projectId,
    groupId: group.id,
    name: group.name || '',
    busy: false,
    error: '',
  };
}

export async function submitGroupForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'group-form' || modal.busy) return;
  const { projectId, groupId } = modal;
  const mode = modal.mode === 'edit' ? 'edit' : 'add';
  const name = String(modal.name == null ? '' : modal.name).trim();
  if (!name) {
    store.modal = { ...modal, error: '分组名称不能为空。' };
    return;
  }
  if (charLength(name) > LIMITS.groupName) {
    store.modal = { ...modal, error: `分组名称不能超过 ${LIMITS.groupName} 个字符。` };
    return;
  }

  const existingIds = new Set();
  for (const db of store.project.data?.databases || []) {
    for (const group of db.groups || []) existingIds.add(group.id);
  }

  const url =
    mode === 'edit'
      ? `/api/projects/${encodeURIComponent(projectId)}/groups/${encodeURIComponent(groupId)}`
      : `/api/projects/${encodeURIComponent(projectId)}/groups`;

  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson(mode === 'edit' ? 'PATCH' : 'POST', url, { name });
    store.modal = null;
    applyProjectPayload(data);
    if (mode !== 'edit') {
      for (const db of store.project.data?.databases || []) {
        for (const group of db.groups || []) {
          if (!existingIds.has(group.id)) store.ui.collapsedGroups.delete(group.id);
        }
      }
    }
    toastSuccess(mode === 'edit' ? '分组名称已更新' : `已创建分组「${name}」`);
    if (onDone) onDone({ projectId, groupId, name, mode });
  } catch (error) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(
        error,
        mode === 'edit' ? '保存失败，请稍后重试。' : '创建失败，请稍后重试。'
      ),
    };
  }
}

export function openProjectFormModal() {
  store.modal = {
    type: 'project-form',
    name: '',
    description: '',
    busy: false,
    error: '',
  };
}

export async function submitProjectForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'project-form' || modal.busy) return;
  const name = String(modal.name == null ? '' : modal.name).trim();
  const description = String(modal.description == null ? '' : modal.description).trim();
  if (!name) {
    store.modal = { ...modal, error: '项目名称不能为空。' };
    return;
  }
  if (charLength(name) > LIMITS.projectName) {
    store.modal = { ...modal, error: `项目名称不能超过 ${LIMITS.projectName} 个字符。` };
    return;
  }
  if (charLength(description) > LIMITS.projectDescription) {
    store.modal = { ...modal, error: `项目描述不能超过 ${LIMITS.projectDescription} 个字符。` };
    return;
  }

  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson('POST', '/api/projects', { name, description });
    const summary = data?.project || null;
    store.modal = null;
    if (summary && summary.id) {
      const existing = (store.home.projects || []).filter((project) => project.id !== summary.id);
      store.home = { status: 'ready', projects: [summary, ...existing], error: '' };
    } else {
      await loadHome();
    }
    toastSuccess(`已创建项目「${name}」`);
    if (onDone) onDone({ project: summary });
  } catch (error) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(error, '创建失败，请稍后重试。'),
    };
  }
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

export function openAddDatabaseModal(projectId) {
  if (!projectId) return;
  store.modal = {
    type: 'database-info',
    mode: 'add',
    projectId,
    databaseId: null,
    name: '',
    engineKey: 'generic',
    engineLabel: '逻辑模型',
    host: '',
    port: '',
    database: '',
    driver: '',
    busy: false,
    error: '',
  };
}

export function openDatabaseInfoModal(db) {
  if (!db) return;
  store.modal = {
    type: 'database-info',
    mode: 'edit',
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

export function openTableEditModal(projectId, databaseId, db, table) {
  if (!projectId || !db || !table) return;
  const groups = db.groups || [];
  let groupId = table.groupId || '';
  if (!groups.some((group) => group.id === groupId)) {
    groupId = groups[0] ? groups[0].id : '';
  }
  store.modal = {
    type: 'table-edit',
    projectId,
    databaseId,
    tableKey: table.key,
    key: table.key || '',
    name: table.name || '',
    groupId,
    comment: table.comment || '',
    properties: (table.properties || []).map((item) => ({
      key: item.key || '',
      value: item.value || '',
    })),
    busy: false,
    error: '',
  };
}

export function openFieldFormModal(projectId, databaseId, table, field) {
  if (!projectId || !table) return;
  const editing = Boolean(field);
  store.modal = {
    type: 'field-form',
    mode: editing ? 'edit' : 'add',
    projectId,
    databaseId,
    tableKey: table.key,
    originalFieldKey: editing ? field.key : '',
    key: editing ? field.key || '' : '',
    name: editing ? field.name || '' : '',
    comment: editing ? field.comment || '' : '',
    dataType: editing ? field.baseType || '' : '',
    length: editing ? field.length || '' : '',
    scale: editing ? field.scale || '' : '',
    primaryKey: editing ? Boolean(field.primaryKey) : false,
    notNull: editing ? Boolean(field.notNull) : false,
    autoIncrement: editing ? Boolean(field.autoIncrement) : false,
    defaultValue: editing ? field.defaultValue || '' : '',
    typeOrigin: editing ? field.typeOrigin || '' : '',
    domainId: editing ? field.domainId || '' : '',
    domainKey: editing ? field.domainKey || '' : '',
    domainName: editing ? field.domainName || '' : '',
    dictId: editing ? field.dictId || '' : '',
    dictKey: editing ? field.dictKey || '' : '',
    dictName: editing ? field.dictName || '' : '',
    busy: false,
    error: '',
  };
}

function relationGroupIdForTable(db, tableKey) {
  for (const group of db?.groups || []) {
    if ((group.tables || []).some((item) => item.key === tableKey)) return group.id;
  }
  return '';
}

export function openRelationFormModal(projectId, databaseId, db, table, relation) {
  if (!projectId || !db || !table) return;
  const editing = Boolean(relation);
  const firstField = (table.fields || [])[0]?.key || '';
  const defaultDiagram =
    relation?.diagram || (db.relations || [])[0]?.diagram || '默认关系图';
  const tableGroupId = relationGroupIdForTable(db, table.key);
  const fallbackGroupId =
    tableGroupId ||
    (db.groups || []).find((group) => (group.tables || []).length > 0)?.id ||
    '';
  const sourceTable = editing ? relation.sourceTable : table.key;
  const targetTable = editing ? relation.targetTable : '';
  store.modal = {
    type: 'relation-form',
    mode: editing ? 'edit' : 'add',
    projectId,
    databaseId,
    relationId: editing ? relation.id : '',
    relation: editing ? relation.relation || '1:n' : '1:n',
    diagram: defaultDiagram,
    sourceGroupId: editing
      ? relationGroupIdForTable(db, relation.sourceTable) || fallbackGroupId
      : fallbackGroupId,
    sourceTable,
    sourceField: editing ? relation.sourceField : firstField,
    targetGroupId: editing
      ? relationGroupIdForTable(db, relation.targetTable) || fallbackGroupId
      : fallbackGroupId,
    targetTable,
    targetField: editing ? relation.targetField : '',
    busy: false,
    error: '',
  };
}

export function openDeleteRelationModal(projectId, databaseId, relation) {
  if (!projectId || !relation?.id) return;
  store.modal = {
    type: 'delete-relation',
    projectId,
    databaseId,
    relationId: relation.id,
    relationType: relation.relation || '',
    diagram: relation.diagram || '',
    sourceTable: relation.sourceTable || '',
    sourceField: relation.sourceField || '',
    targetTable: relation.targetTable || '',
    targetField: relation.targetField || '',
    busy: false,
    error: '',
  };
}

export function openDeleteFieldModal(projectId, databaseId, tableKey, field) {
  if (!projectId || !tableKey || !field) return;
  store.modal = {
    type: 'delete-field',
    projectId,
    databaseId,
    tableKey,
    fieldKey: field.key,
    fieldName: field.name || '',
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
  if (charLength(name) > LIMITS.databaseName) {
    store.modal = { ...modal, error: `数据库名称不能超过 ${LIMITS.databaseName} 个字符。` };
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
  const mode = modal.mode === 'add' ? 'add' : 'edit';
  const isGeneric = engineKey === 'generic';
  const name = String(modal.name == null ? '' : modal.name).trim();
  const host = isGeneric ? '' : String(modal.host == null ? '' : modal.host).trim();
  const portText = isGeneric ? '' : String(modal.port == null ? '' : modal.port).trim();
  const database = isGeneric ? '' : String(modal.database == null ? '' : modal.database).trim();
  const driver = isGeneric ? '' : String(modal.driver == null ? '' : modal.driver).trim();

  let error = '';
  if (!name) error = '数据库名称不能为空。';
  else if (charLength(name) > LIMITS.databaseName) error = `数据库名称不能超过 ${LIMITS.databaseName} 个字符。`;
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
  const url =
    mode === 'add'
      ? `/api/projects/${encodeURIComponent(projectId)}/databases`
      : `/api/projects/${encodeURIComponent(projectId)}/databases/${encodeURIComponent(
          databaseId
        )}/info`;
  try {
    const data = await apiJson(mode === 'add' ? 'POST' : 'PATCH', url, {
      name,
      engineKey,
      host,
      port: portText === '' ? null : portText,
      database,
      driver,
    });
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess(mode === 'add' ? `已添加数据库「${name}」` : '数据库信息已更新');
    if (onDone) onDone({ projectId, databaseId, mode });
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(
        requestError,
        mode === 'add' ? '添加失败，请稍后重试。' : '保存失败，请稍后重试。'
      ),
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
  else if (charLength(key) > LIMITS.tableKey) error = `表名不能超过 ${LIMITS.tableKey} 个字符。`;
  else if (!/^[\p{L}\p{N}_\-$]+$/u.test(key)) {
    error = '表名只能包含字母、数字、下划线、连字符或 $（不能包含空格或特殊符号）。';
  } else if (charLength(name) > LIMITS.tableName) {
    error = `显示名称不能超过 ${LIMITS.tableName} 个字符。`;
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

export async function submitTableEdit(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'table-edit' || modal.busy) return;
  const { projectId, databaseId, tableKey: originalKey } = modal;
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
  else if (charLength(key) > LIMITS.tableKey) error = `表名不能超过 ${LIMITS.tableKey} 个字符。`;
  else if (!/^[\p{L}\p{N}_\-$]+$/u.test(key)) {
    error = '表名只能包含字母、数字、下划线、连字符或 $（不能包含空格或特殊符号）。';
  } else if (charLength(name) > LIMITS.tableName) {
    error = `显示名称不能超过 ${LIMITS.tableName} 个字符。`;
  } else if (charLength(String(modal.comment || '').trim()) > LIMITS.fieldComment) {
    error = `表注释不能超过 ${LIMITS.fieldComment} 个字符。`;
  }
  const properties = [];
  const seenProps = new Set();
  if (!error) {
    for (const item of modal.properties || []) {
      const propKey = String(item?.key || '').trim();
      if (!propKey) continue;
      if (charLength(propKey) > LIMITS.fieldKey) {
        error = `属性名不能超过 ${LIMITS.fieldKey} 个字符。`;
        break;
      }
      if (seenProps.has(propKey.toLowerCase())) {
        error = `属性名「${propKey}」重复。`;
        break;
      }
      seenProps.add(propKey.toLowerCase());
      const propValue = String(item?.value || '');
      if (charLength(propValue.trim()) > LIMITS.fieldComment) {
        error = `属性值不能超过 ${LIMITS.fieldComment} 个字符。`;
        break;
      }
      properties.push({ key: propKey, value: propValue.trim() });
    }
  }

  if (error) {
    store.modal = { ...modal, groupId, error };
    return;
  }

  store.modal = { ...modal, groupId, busy: true, error: '' };
  try {
    const data = await apiJson(
      'PATCH',
      `/api/projects/${encodeURIComponent(projectId)}/tables/${encodeURIComponent(originalKey)}`,
      { key, name, groupId, comment: String(modal.comment || '').trim(), properties }
    );
    store.modal = null;
    applyProjectPayload(data);
    store.ui.search = '';
    store.ui.searchCollapsedGroups = new Set();
    store.ui.searchRootCollapsed = false;
    store.ui.rootCollapsed = false;
    store.ui.collapsedGroups.delete(groupId);
    toastSuccess('数据表信息已更新');
    if (onDone) onDone({ projectId, databaseId, oldKey: originalKey, key, groupId });
  } catch (requestError) {
    store.modal = {
      ...modal,
      groupId,
      busy: false,
      error: errorMessage(requestError, '保存失败，请稍后重试。'),
    };
  }
}

export async function submitFieldForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'field-form' || modal.busy) return;
  const { projectId, tableKey, originalFieldKey, mode } = modal;
  const key = String(modal.key == null ? '' : modal.key).trim();
  const name = String(modal.name == null ? '' : modal.name).trim();
  const comment = String(modal.comment == null ? '' : modal.comment).trim();
  const dataType = String(modal.dataType == null ? '' : modal.dataType).trim();
  const length = String(modal.length == null ? '' : modal.length).trim();
  const scale = String(modal.scale == null ? '' : modal.scale).trim();
  const defaultValue = String(modal.defaultValue == null ? '' : modal.defaultValue).trim();

  let error = '';
  if (!key) error = '字段名不能为空。';
  else if (charLength(key) > LIMITS.fieldKey) error = `字段名不能超过 ${LIMITS.fieldKey} 个字符。`;
  else if (!/^[\p{L}\p{N}_\-$]+$/u.test(key)) {
    error = '字段名只能包含字母、数字、下划线、连字符或 $（不能包含空格或特殊符号）。';
  } else if (charLength(name) > LIMITS.fieldName) error = `中文名称不能超过 ${LIMITS.fieldName} 个字符。`;
  else if (charLength(dataType) > LIMITS.fieldType) error = `数据类型不能超过 ${LIMITS.fieldType} 个字符。`;
  else if (charLength(length) > LIMITS.fieldLength) error = `长度不能超过 ${LIMITS.fieldLength} 个字符。`;
  else if (charLength(scale) > LIMITS.fieldLength) error = `精度不能超过 ${LIMITS.fieldLength} 个字符。`;
  else if (charLength(comment) > LIMITS.fieldComment) error = `备注不能超过 ${LIMITS.fieldComment} 个字符。`;
  else if (charLength(defaultValue) > LIMITS.fieldDefault) error = `默认值不能超过 ${LIMITS.fieldDefault} 个字符。`;

  if (error) {
    store.modal = { ...modal, error };
    return;
  }

  const baseUrl = `/api/projects/${encodeURIComponent(projectId)}/tables/${encodeURIComponent(
    tableKey
  )}/fields`;
  const url =
    mode === 'edit'
      ? `${baseUrl}/${encodeURIComponent(originalFieldKey)}`
      : baseUrl;
  const body = {
    key,
    name,
    comment,
    dataType,
    length,
    scale,
    primaryKey: Boolean(modal.primaryKey),
    notNull: Boolean(modal.notNull),
    autoIncrement: Boolean(modal.autoIncrement),
    defaultValue,
    domainKey: String(modal.domainId || ''),
    dictKey: String(modal.dictId || ''),
  };

  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson(mode === 'edit' ? 'PATCH' : 'POST', url, body);
    store.modal = null;
    applyProjectPayload(data);
    if (mode !== 'edit') {
      store.ui.activeTab = 'fields';
      store.ui.fieldSearch = '';
    }
    toastSuccess(mode === 'edit' ? '字段已更新' : `已添加字段「${key}」`);
    if (onDone) onDone({ projectId, tableKey, key });
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '保存失败，请稍后重试。'),
    };
  }
}

export async function submitRelationForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'relation-form' || modal.busy) return;
  const { projectId, relationId, mode } = modal;
  const relation = String(modal.relation == null ? '' : modal.relation).trim();
  const diagram = String(modal.diagram == null ? '' : modal.diagram).trim();
  const sourceTable = String(modal.sourceTable == null ? '' : modal.sourceTable).trim();
  const sourceField = String(modal.sourceField == null ? '' : modal.sourceField).trim();
  const targetTable = String(modal.targetTable == null ? '' : modal.targetTable).trim();
  const targetField = String(modal.targetField == null ? '' : modal.targetField).trim();

  let error = '';
  if (!relation) error = '请选择关联类型。';
  else if (charLength(relation) > LIMITS.relationLabel) error = `关联类型不能超过 ${LIMITS.relationLabel} 个字符。`;
  else if (charLength(diagram) > LIMITS.relationDiagram) error = `关系图名称不能超过 ${LIMITS.relationDiagram} 个字符。`;
  else if (!sourceTable || !sourceField) error = '请选择源表和源字段。';
  else if (!targetTable || !targetField) error = '请选择目标表和目标字段。';

  if (error) {
    store.modal = { ...modal, error };
    return;
  }

  const baseUrl = `/api/projects/${encodeURIComponent(projectId)}/relations`;
  const url =
    mode === 'edit'
      ? `${baseUrl}/${encodeURIComponent(relationId)}`
      : baseUrl;

  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson(mode === 'edit' ? 'PATCH' : 'POST', url, {
      relation,
      diagram,
      sourceTable,
      sourceField,
      targetTable,
      targetField,
    });
    store.modal = null;
    applyProjectPayload(data);
    store.ui.activeTab = 'relations';
    toastSuccess(mode === 'edit' ? '关联关系已更新' : '已添加关联关系');
    if (onDone) onDone({ projectId, relationId, mode });
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '保存失败，请稍后重试。'),
    };
  }
}

export async function confirmDeleteRelation(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'delete-relation' || modal.busy) return;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiDelete(
      `/api/projects/${encodeURIComponent(modal.projectId)}/relations/${encodeURIComponent(
        modal.relationId
      )}`
    );
    store.modal = null;
    applyProjectPayload(data);
    store.ui.activeTab = 'relations';
    toastSuccess('已删除关联关系');
    if (onDone) onDone(modal);
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '删除失败，请稍后重试。'),
    };
  }
}

export async function confirmDeleteField(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'delete-field' || modal.busy) return;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiDelete(
      `/api/projects/${encodeURIComponent(modal.projectId)}/tables/${encodeURIComponent(
        modal.tableKey
      )}/fields/${encodeURIComponent(modal.fieldKey)}`
    );
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess(`已删除字段「${modal.fieldKey}」`);
    if (onDone) onDone(modal);
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '删除失败，请稍后重试。'),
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
  if (charLength(name) > LIMITS.projectName) {
    store.rename = { ...rename, error: `项目名称不能超过 ${LIMITS.projectName} 个字符。` };
    return;
  }
  if (charLength(description) > LIMITS.projectDescription) {
    store.rename = { ...rename, error: `项目描述不能超过 ${LIMITS.projectDescription} 个字符。` };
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

// ---------------------------------------------------------------------------
// P0 modeling features: indexes, dictionaries, domains, data types, views
// ---------------------------------------------------------------------------

export function projectModelData() {
  const payload = store.project.data || {};
  return {
    dictionaries: payload.dictionaries || [],
    domains: payload.domains || [],
    dataTypes: payload.dataTypes || [],
    views: payload.views || [],
    typeSupports: payload.typeSupports || [],
  };
}

export function openIndexFormModal(projectId, databaseId, table, index) {
  if (!projectId || !table) return;
  const editing = Boolean(index);
  store.modal = {
    type: 'index-form',
    mode: editing ? 'edit' : 'add',
    projectId,
    databaseId,
    tableKey: table.key,
    originalIndexKey: editing ? index.key : '',
    key: editing ? index.key || '' : '',
    caption: editing ? index.caption || '' : '',
    unique: editing ? Boolean(index.unique) : false,
    comment: editing ? index.comment || '' : '',
    fields: editing
      ? (index.fields || []).map((field) => ({ key: field.key, order: field.order === 'D' ? 'D' : 'A' }))
      : [],
    busy: false,
    error: '',
  };
}

export async function submitIndexForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'index-form' || modal.busy) return;
  const { projectId, tableKey, originalIndexKey, mode } = modal;
  const key = String(modal.key == null ? '' : modal.key).trim();
  const caption = String(modal.caption == null ? '' : modal.caption).trim();
  const comment = String(modal.comment == null ? '' : modal.comment).trim();
  const fields = (modal.fields || [])
    .map((field) => ({
      key: String(field?.key || '').trim(),
      order: field?.order === 'D' ? 'D' : 'A',
    }))
    .filter((field) => field.key);

  let error = '';
  if (!key) error = '索引名不能为空。';
  else if (charLength(key) > LIMITS.fieldKey) error = `索引名不能超过 ${LIMITS.fieldKey} 个字符。`;
  else if (!/^[\p{L}\p{N}_\-$]+$/u.test(key)) {
    error = '索引名只能包含字母、数字、下划线、连字符或 $。';
  } else if (charLength(caption) > LIMITS.tableName) {
    error = `索引显示名称不能超过 ${LIMITS.tableName} 个字符。`;
  } else if (charLength(comment) > LIMITS.fieldComment) {
    error = `索引备注不能超过 ${LIMITS.fieldComment} 个字符。`;
  } else if (!fields.length) {
    error = '索引至少需要包含一个字段。';
  } else if (new Set(fields.map((field) => field.key.toLowerCase())).size !== fields.length) {
    error = '索引字段不能重复。';
  }
  if (error) {
    store.modal = { ...modal, error };
    return;
  }

  const baseUrl = `/api/projects/${encodeURIComponent(projectId)}/tables/${encodeURIComponent(
    tableKey
  )}/indexes`;
  const url = mode === 'edit' ? `${baseUrl}/${encodeURIComponent(originalIndexKey)}` : baseUrl;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson(mode === 'edit' ? 'PATCH' : 'POST', url, {
      key,
      caption,
      unique: Boolean(modal.unique),
      comment,
      fields,
    });
    store.modal = null;
    applyProjectPayload(data);
    store.ui.activeTab = 'indexes';
    toastSuccess(mode === 'edit' ? '索引已更新' : `已添加索引「${key}」`);
    if (onDone) onDone({ projectId, tableKey, mode });
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '保存失败，请稍后重试。'),
    };
  }
}

export function openDeleteIndexModal(projectId, databaseId, tableKey, index) {
  if (!projectId || !tableKey || !index) return;
  store.modal = {
    type: 'delete-index',
    projectId,
    databaseId,
    tableKey,
    indexKey: index.key,
    busy: false,
    error: '',
  };
}

export async function confirmDeleteIndex(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'delete-index' || modal.busy) return;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiDelete(
      `/api/projects/${encodeURIComponent(modal.projectId)}/tables/${encodeURIComponent(
        modal.tableKey
      )}/indexes/${encodeURIComponent(modal.indexKey)}`
    );
    store.modal = null;
    applyProjectPayload(data);
    store.ui.activeTab = 'indexes';
    toastSuccess(`已删除索引「${modal.indexKey}」`);
    if (onDone) onDone(modal);
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '删除失败，请稍后重试。'),
    };
  }
}

export function openAssetFormModal(kind, projectId, asset) {
  if (!projectId || !kind) return;
  const editing = Boolean(asset);
  const base = {
    projectId,
    mode: editing ? 'edit' : 'add',
    assetId: editing ? asset.id || asset.defKey || '' : '',
    busy: false,
    error: '',
  };
  if (kind === 'dict') {
    store.modal = {
      ...base,
      type: 'dict-form',
      defKey: editing ? asset.defKey || '' : '',
      defName: editing ? asset.defName || '' : '',
      intro: editing ? asset.intro || '' : '',
      items: editing
        ? (asset.items || []).map((item) => ({
            id: item.id || '',
            defKey: item.defKey || '',
            defName: item.defName || '',
            parentKey: item.parentKey || '',
            sort: item.sort || '',
            intro: item.intro || '',
            enabled: item.enabled !== false,
            attr1: item.attr1 || '',
            attr2: item.attr2 || '',
            attr3: item.attr3 || '',
          }))
        : [],
    };
  } else if (kind === 'domain') {
    store.modal = {
      ...base,
      type: 'domain-form',
      defKey: editing ? asset.defKey || '' : '',
      defName: editing ? asset.defName || '' : '',
      applyFor: editing ? asset.applyFor || '' : '',
      len: editing ? String(asset.len == null ? '' : asset.len) : '',
      scale: editing ? String(asset.scale == null ? '' : asset.scale) : '',
    };
  } else if (kind === 'datatype') {
    const types = {};
    for (const [key, value] of Object.entries(editing ? asset.engineTypes || {} : {})) {
      types[key] = value == null ? '' : String(value);
    }
    store.modal = {
      ...base,
      type: 'datatype-form',
      defKey: editing ? asset.defKey || '' : '',
      defName: editing ? asset.defName || '' : '',
      types,
    };
  } else if (kind === 'view') {
    store.modal = {
      ...base,
      type: 'view-form',
      defKey: editing ? asset.defKey || '' : '',
      defName: editing ? asset.defName || '' : '',
      comment: editing ? asset.comment || '' : '',
      fields: editing
        ? (asset.fields || []).map((field) => ({
            defKey: field.defKey || '',
            defName: field.defName || '',
            comment: field.comment || '',
            refEntity: field.refEntity || '',
            refEntityField: field.refEntityField || '',
          }))
        : [],
    };
  }
}

export function openDeleteAssetModal(kind, projectId, assetId, assetName) {
  if (!kind || !projectId || !assetId) return;
  const labels = { dict: '数据字典', domain: '数据域', datatype: '基础数据类型', view: '多表透视' };
  store.modal = {
    type: 'delete-asset',
    kind,
    projectId,
    assetId,
    assetName: assetName || assetId,
    label: labels[kind] || '模型数据',
    busy: false,
    error: '',
  };
}

const ASSET_ENDPOINTS = { dict: 'dicts', domain: 'domains', datatype: 'data-types', view: 'views' };

export async function submitDictForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'dict-form' || modal.busy) return;
  const defKey = String(modal.defKey || '').trim();
  const defName = String(modal.defName || '').trim();
  const intro = String(modal.intro || '').trim();
  const items = (modal.items || []).map((item) => ({
    id: item.id || '',
    defKey: String(item.defKey || '').trim(),
    defName: String(item.defName || '').trim(),
    parentKey: String(item.parentKey || '').trim(),
    sort: String(item.sort || '').trim(),
    intro: String(item.intro || '').trim(),
    enabled: item.enabled !== false,
    attr1: item.attr1 || '',
    attr2: item.attr2 || '',
    attr3: item.attr3 || '',
  }));
  let error = '';
  if (!defKey) error = '字典代码不能为空。';
  else if (charLength(defKey) > LIMITS.fieldKey) error = `字典代码不能超过 ${LIMITS.fieldKey} 个字符。`;
  else if (charLength(defName) > LIMITS.fieldName) error = `字典名称不能超过 ${LIMITS.fieldName} 个字符。`;
  else if (charLength(intro) > LIMITS.fieldComment) error = `字典说明不能超过 ${LIMITS.fieldComment} 个字符。`;
  else {
    const seen = new Set();
    for (const item of items) {
      if (!item.defKey) {
        error = '字典条目代码不能为空。';
        break;
      }
      if (charLength(item.defKey) > LIMITS.fieldKey) {
        error = `字典条目代码不能超过 ${LIMITS.fieldKey} 个字符。`;
        break;
      }
      if (seen.has(item.defKey.toLowerCase())) {
        error = `字典条目代码「${item.defKey}」重复。`;
        break;
      }
      seen.add(item.defKey.toLowerCase());
    }
  }
  if (error) {
    store.modal = { ...modal, error };
    return;
  }
  const baseUrl = `/api/projects/${encodeURIComponent(modal.projectId)}/dicts`;
  const url = modal.mode === 'edit' ? `${baseUrl}/${encodeURIComponent(modal.assetId)}` : baseUrl;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson(modal.mode === 'edit' ? 'PATCH' : 'POST', url, {
      defKey,
      defName,
      intro,
      items,
    });
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess(modal.mode === 'edit' ? '数据字典已更新' : `已创建数据字典「${defKey}」`);
    if (onDone) onDone({ kind: 'dict' });
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '保存失败，请稍后重试。'),
    };
  }
}

export async function submitDomainForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'domain-form' || modal.busy) return;
  const defKey = String(modal.defKey || '').trim();
  const defName = String(modal.defName || '').trim();
  const applyFor = String(modal.applyFor || '').trim();
  const len = String(modal.len || '').trim();
  const scale = String(modal.scale || '').trim();
  let error = '';
  if (!defKey) error = '数据域代码不能为空。';
  else if (charLength(defKey) > LIMITS.fieldKey) error = `数据域代码不能超过 ${LIMITS.fieldKey} 个字符。`;
  else if (!defName) error = '数据域名称不能为空。';
  else if (charLength(defName) > LIMITS.fieldName) error = `数据域名称不能超过 ${LIMITS.fieldName} 个字符。`;
  else if (charLength(len) > LIMITS.fieldLength) error = `长度不能超过 ${LIMITS.fieldLength} 个字符。`;
  else if (charLength(scale) > LIMITS.fieldLength) error = `精度不能超过 ${LIMITS.fieldLength} 个字符。`;
  if (error) {
    store.modal = { ...modal, error };
    return;
  }
  const baseUrl = `/api/projects/${encodeURIComponent(modal.projectId)}/domains`;
  const url = modal.mode === 'edit' ? `${baseUrl}/${encodeURIComponent(modal.assetId)}` : baseUrl;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson(modal.mode === 'edit' ? 'PATCH' : 'POST', url, {
      defKey,
      defName,
      applyFor,
      len,
      scale,
    });
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess(modal.mode === 'edit' ? '数据域已更新' : `已创建数据域「${defKey}」`);
    if (onDone) onDone({ kind: 'domain' });
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '保存失败，请稍后重试。'),
    };
  }
}

export async function submitDataTypeForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'datatype-form' || modal.busy) return;
  const defKey = String(modal.defKey || '').trim();
  const defName = String(modal.defName || '').trim();
  const types = {};
  for (const [key, value] of Object.entries(modal.types || {})) {
    types[key] = String(value == null ? '' : value).trim();
  }
  let error = '';
  if (!defKey) error = '类型代码不能为空。';
  else if (charLength(defKey) > LIMITS.fieldKey) error = `类型代码不能超过 ${LIMITS.fieldKey} 个字符。`;
  else if (charLength(defName) > LIMITS.fieldName) error = `类型名称不能超过 ${LIMITS.fieldName} 个字符。`;
  else {
    for (const value of Object.values(types)) {
      if (charLength(value) > LIMITS.fieldType) {
        error = `物理类型不能超过 ${LIMITS.fieldType} 个字符。`;
        break;
      }
    }
  }
  if (error) {
    store.modal = { ...modal, error };
    return;
  }
  const baseUrl = `/api/projects/${encodeURIComponent(modal.projectId)}/data-types`;
  const url = modal.mode === 'edit' ? `${baseUrl}/${encodeURIComponent(modal.assetId)}` : baseUrl;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson(modal.mode === 'edit' ? 'PATCH' : 'POST', url, {
      defKey,
      defName,
      types,
    });
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess(modal.mode === 'edit' ? '数据类型已更新' : `已创建数据类型「${defKey}」`);
    if (onDone) onDone({ kind: 'datatype' });
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '保存失败，请稍后重试。'),
    };
  }
}

export async function submitViewForm(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'view-form' || modal.busy) return;
  const defKey = String(modal.defKey || '').trim();
  const defName = String(modal.defName || '').trim();
  const comment = String(modal.comment || '').trim();
  const fields = (modal.fields || []).map((field) => ({
    defKey: String(field.defKey || '').trim(),
    defName: String(field.defName || '').trim(),
    comment: String(field.comment || '').trim(),
    refEntity: String(field.refEntity || '').trim(),
    refEntityField: String(field.refEntityField || '').trim(),
  }));
  let error = '';
  if (!defKey) error = '多表透视代码不能为空。';
  else if (charLength(defKey) > LIMITS.fieldKey) error = `多表透视代码不能超过 ${LIMITS.fieldKey} 个字符。`;
  else if (charLength(defName) > LIMITS.fieldName) error = `多表透视名称不能超过 ${LIMITS.fieldName} 个字符。`;
  else if (charLength(comment) > LIMITS.fieldComment) error = `说明不能超过 ${LIMITS.fieldComment} 个字符。`;
  else if (!fields.length) error = '至少需要配置一个字段。';
  else {
    const seen = new Set();
    for (const field of fields) {
      if (!field.defKey) {
        error = '多表透视字段代码不能为空。';
        break;
      }
      if (seen.has(field.defKey.toLowerCase())) {
        error = `多表透视字段代码「${field.defKey}」重复。`;
        break;
      }
      seen.add(field.defKey.toLowerCase());
      if (!field.refEntity || !field.refEntityField) {
        error = `字段「${field.defKey}」需要选择来源表与来源字段。`;
        break;
      }
    }
  }
  if (error) {
    store.modal = { ...modal, error };
    return;
  }
  const baseUrl = `/api/projects/${encodeURIComponent(modal.projectId)}/views`;
  const url = modal.mode === 'edit' ? `${baseUrl}/${encodeURIComponent(modal.assetId)}` : baseUrl;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiJson(modal.mode === 'edit' ? 'PATCH' : 'POST', url, {
      defKey,
      defName,
      comment,
      fields,
    });
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess(modal.mode === 'edit' ? '多表透视已更新' : `已创建多表透视「${defKey}」`);
    if (onDone) onDone({ kind: 'view' });
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '保存失败，请稍后重试。'),
    };
  }
}

export async function confirmDeleteAsset(onDone) {
  const modal = store.modal;
  if (!modal || modal.type !== 'delete-asset' || modal.busy) return;
  const endpoint = ASSET_ENDPOINTS[modal.kind];
  if (!endpoint) return;
  store.modal = { ...modal, busy: true, error: '' };
  try {
    const data = await apiDelete(
      `/api/projects/${encodeURIComponent(modal.projectId)}/${endpoint}/${encodeURIComponent(
        modal.assetId
      )}`
    );
    store.modal = null;
    applyProjectPayload(data);
    toastSuccess(`已删除${modal.label}「${modal.assetName}」`);
    if (onDone) onDone(modal);
  } catch (requestError) {
    store.modal = {
      ...modal,
      busy: false,
      error: errorMessage(requestError, '删除失败，请稍后重试。'),
    };
  }
}
