// State container and project-library loading/import actions.

import { reactive } from 'vue';
import { apiGet, apiUploadProject, errorMessage } from '../api';
import { toastError, toastSuccess } from '../toast';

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
