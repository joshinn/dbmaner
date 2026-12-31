<script setup>
import { computed, nextTick, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter, onBeforeRouteLeave } from 'vue-router';
import {
  ArrowRightOutlined,
  ContainerOutlined,
  CalendarOutlined,
  ClockCircleOutlined,
  DatabaseOutlined,
  DeleteOutlined,
  DownloadOutlined,
  EditOutlined,
  PlusOutlined,
  ReloadOutlined,
  AlertOutlined,
  ExclamationCircleOutlined,
} from '@ant-design/icons-vue';
import AppHeader from '../components/AppHeader.vue';
import GlobalSyncLoading from '../components/GlobalSyncLoading.vue';
import StatCards from '../components/StatCards.vue';
import SyncControls from '../components/SyncControls.vue';
import {
  cancelRename,
  loadHome,
  loadProject,
  openAddDatabaseModal,
  openDatabaseFormModal,
  openDeleteDatabaseModal,
  openDeleteProjectModal,
  startRename,
  store,
  submitRename,
} from '../store';
import { apiDownload, apiJson, errorMessage } from '../api';
import { toastError, toastSuccess } from '../toast';
import { dbUrl, formatCount, formatDate, formatTimestamp, LIMITS } from '../utils';

const route = useRoute();
const router = useRouter();
const nameInput = ref(null);

const pid = computed(() => String(route.params.pid || ''));
const payload = computed(() => store.project.data);
const project = computed(() => payload.value?.project || null);
const databases = computed(() => payload.value?.databases || []);
const editing = computed(() => Boolean(store.rename && store.rename.projectId === pid.value));
const exporting = ref(false);

const stats = computed(() => [
  { icon: 'server', value: databases.value.length, label: '数据库' },
  { icon: 'table', value: project.value?.tableCount || 0, label: '数据表' },
  { icon: 'columns', value: project.value?.fieldCount || 0, label: '字段总数' },
  { icon: 'link', value: project.value?.relationCount || 0, label: '关联关系' },
]);

async function ensureProject() {
  if (store.project.id !== pid.value || store.project.status === 'idle') {
    await loadProject(pid.value);
  }
}

onMounted(ensureProject);
watch(pid, ensureProject);

watch(
  [project, () => store.project.status],
  () => {
    if (project.value) document.title = `${project.value.name} · dbManer`;
    else if (store.project.status === 'notFound') document.title = '项目不存在 · dbManer';
    else if (store.project.status === 'error') document.title = '项目加载失败 · dbManer';
    else document.title = '正在加载项目… · dbManer';
  },
  { immediate: true }
);

watch(editing, async (value) => {
  if (value) {
    await nextTick();
    nameInput.value?.focus?.();
  }
});

function beginEdit() {
  if (project.value) startRename(project.value);
}

function endpointText(db) {
  if (db.host && db.host.trim()) {
    return `${db.host}${db.port != null ? `:${db.port}` : ''}${db.database ? ` / ${db.database}` : ''}`;
  }
  return db.engineKey === 'generic' ? '逻辑数据库 · 未绑定连接' : '未配置连接地址';
}

// 项目概览页的「同步」只同步当前这一个项目：
//   远端新增 / 更新 / 删除 → 拉取到本地；本地新增 / 修改 / 删除 → 上传到 Git；
//   双方均有修改 → 仅标记冲突，随后自动弹出冲突处理弹窗。
const syncingProject = ref(false);

// 同步进行中禁止离开当前页面，防止用户跳转到其他页面。
onBeforeRouteLeave(() => !syncingProject.value);

async function handleSync() {
  const projectId = pid.value;
  if (!projectId || syncingProject.value) return;
  syncingProject.value = true;
  try {
    const plan = await apiJson('POST', '/api/sync/compare', {});
    const remoteItem = (plan.remoteChanges || []).find((item) => item.projectId === projectId);
    const localItem = (plan.localChanges || []).find((item) => item.projectId === projectId);
    const syncIds = remoteItem ? [projectId] : [];
    const uploadIds = localItem ? [projectId] : [];
    if (!syncIds.length && !uploadIds.length) {
      toastSuccess('当前项目已是最新');
      await loadProject(projectId);
      return;
    }
    const result = await apiJson('POST', '/api/sync/apply', { sync: syncIds, uploads: uploadIds });
    const hasConflict = (result.conflicts || []).some((item) => item.projectId === projectId);
    if (hasConflict) {
      toastError('当前项目与远端存在冲突，请处理');
    } else if (uploadIds.length) {
      toastSuccess('已上传当前项目到 Git 仓库');
    } else {
      toastSuccess('已同步当前项目');
    }
    await loadProject(projectId);
    await loadHome();
  } catch (error) {
    toastError(errorMessage(error, '同步失败，请稍后重试。'));
  } finally {
    syncingProject.value = false;
  }
}

// Sync conflict handling (auto popup when the project is in conflict).
const syncConflict = computed(() => payload.value?.syncConflict || null);
const conflictKindLabel = computed(() => {
  const labels = {
    'both-modified': '本地与远端均有修改',
    'remote-deleted': '远端已删除，本地有修改',
    'local-deleted': '本地已删除，远端有修改',
    'no-base': '本地与远端内容不同',
  };
  return labels[syncConflict.value?.kind] || '本地与远端存在冲突';
});
const conflictModalOpen = ref(false);
const conflictChoice = ref('local');
const conflictBusy = ref(false);
const conflictError = ref('');

function openConflictModal() {
  conflictError.value = '';
  conflictChoice.value = 'local';
  conflictModalOpen.value = true;
}

watch(
  syncConflict,
  (meta) => {
    if (meta) openConflictModal();
    else {
      conflictModalOpen.value = false;
      conflictError.value = '';
    }
  },
  { immediate: true }
);

function formatConflictTime(value) {
  if (!value) return '';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString('zh-CN', { hour12: false });
}

async function resolveConflict() {
  if (!syncConflict.value || conflictBusy.value) return;
  const choice = conflictChoice.value;
  if (choice === 'custom') {
    conflictModalOpen.value = false;
    router.push(`/projects/${encodeURIComponent(pid.value)}/conflict`);
    return;
  }
  conflictBusy.value = true;
  conflictError.value = '';
  try {
    await apiJson(
      'POST',
      `/api/projects/${encodeURIComponent(pid.value)}/conflict/resolve`,
      { choice }
    );
    conflictModalOpen.value = false;
    toastSuccess(choice === 'local' ? '已保留本地版本并同步到 Git' : '已采用远端版本');
    await loadProject(pid.value);
    await loadHome();
  } catch (error) {
    conflictError.value = errorMessage(error, '冲突处理失败，请稍后重试。');
    await loadProject(pid.value);
  } finally {
    conflictBusy.value = false;
  }
}

function exportTimestamp(date) {
  return [
    date.getFullYear(),
    String(date.getMonth() + 1).padStart(2, '0'),
    String(date.getDate()).padStart(2, '0'),
    String(date.getHours()).padStart(2, '0'),
    String(date.getMinutes()).padStart(2, '0'),
    String(date.getSeconds()).padStart(2, '0'),
  ].join('');
}

function exportFileName(name) {
  const safe = String(name || '项目')
    .replace(/[\\/:*?"<>|]/g, '_')
    .replace(/[. ]+$/g, '')
    .trim();
  return `${safe || '项目'}_${exportTimestamp(new Date())}.json`;
}

async function exportProject() {
  if (!project.value || exporting.value) return;
  exporting.value = true;
  try {
    const blob = await apiDownload(`/api/projects/${encodeURIComponent(project.value.id)}/export`);
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    const filename = exportFileName(project.value.name);
    link.href = url;
    link.download = filename;
    document.body.appendChild(link);
    link.click();
    link.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    toastSuccess(`已导出 ${filename}`);
  } catch (error) {
    toastError(errorMessage(error, '导出失败，请稍后重试。'));
  } finally {
    exporting.value = false;
  }
}

function onDatabaseDeleted(targetPid) {
  if (route.params.pid === targetPid) router.replace('/');
}
</script>

<template>
  <div class="project-shell">
    <AppHeader
      mode="detail"
      :project="project"
      :extra-crumb="store.project.status === 'notFound' ? '项目不存在' : store.project.status === 'error' ? '加载失败' : ''"
    />

    <main id="main-content" class="content project-page">
      <div class="content-inner">
        <div
          v-if="syncConflict && !conflictModalOpen"
          class="sync-conflict-banner"
          role="alert"
        >
          <ExclamationCircleOutlined />
          <span>该项目与 Git 仓库存在同步冲突（{{ conflictKindLabel }}），请先处理冲突。</span>
          <a-button size="small" danger @click="openConflictModal">处理冲突</a-button>
        </div>
        <a-skeleton v-if="store.project.status === 'loading' || store.project.status === 'idle'" active :rows="8" />

        <div v-else-if="store.project.status === 'notFound'" class="state-card">
          <div class="state-icon tone-warning"><ContainerOutlined /></div>
          <h1>项目不存在</h1>
          <p>{{ store.project.error || '该项目不存在，可能已从本地项目库中移除。' }}</p>
          <div class="state-actions">
            <a-button type="primary" @click="router.push('/')">返回项目库</a-button>
          </div>
        </div>

        <div v-else-if="store.project.status === 'error' || !project" class="state-card">
          <div class="state-icon"><AlertOutlined /></div>
          <h1>项目加载失败</h1>
          <p>{{ store.project.error || '加载项目数据时发生错误，请稍后重试。' }}</p>
          <div class="state-actions">
            <a-button type="primary" @click="loadProject(pid)">
              <template #icon><ReloadOutlined /></template>
              重新加载
            </a-button>
            <a-button @click="router.push('/')">返回项目库</a-button>
          </div>
        </div>

        <template v-else>
          <div class="page-kicker">
            <span>Project Overview</span><span class="sep">/</span><span class="kicker-cn">项目概览</span>
          </div>
          <div class="overview-head project-head">
            <div class="project-head-main">
              <div class="project-title-row">
                <span class="project-icon project-icon-lg"><ContainerOutlined /></span>
                <div class="project-title-text">
                  <a-form v-if="editing" layout="vertical" class="rename-form" @submit.prevent="submitRename" @keydown.esc.prevent="cancelRename">
                    <a-form-item label="项目名称" required>
                      <a-input
                        ref="nameInput"
                        v-model:value="store.rename.value"
                        :maxlength="LIMITS.projectName"
                        placeholder="输入项目名称"
                        :disabled="store.rename.busy"
                        @input="store.rename.error = ''"
                      />
                    </a-form-item>
                    <a-form-item label="项目描述">
                      <a-input
                        v-model:value="store.rename.description"
                        :maxlength="LIMITS.projectDescription"
                        placeholder="可选：简要描述这个项目"
                        :disabled="store.rename.busy"
                        @input="store.rename.error = ''"
                      />
                    </a-form-item>
                    <div class="rename-form-foot">
                      <div class="rename-hint">名称 1–{{ LIMITS.projectName }} 个字符，描述最多 {{ LIMITS.projectDescription }} 个字符 · Enter 保存，Esc 取消</div>
                      <a-space>
                        <a-button type="primary" size="small" html-type="submit" :loading="store.rename.busy">保存</a-button>
                        <a-button size="small" :disabled="store.rename.busy" @click="cancelRename">取消</a-button>
                      </a-space>
                    </div>
                    <div v-if="store.rename.error" class="rename-error">
                      <AlertOutlined /><span>{{ store.rename.error }}</span>
                    </div>
                  </a-form>
                  <template v-else>
                    <div class="project-title-line">
                      <h1 class="project-title">{{ project.name }}</h1>
                      <a-tooltip title="编辑项目名称与描述">
                        <a-button type="text" :aria-label="`编辑项目名称与描述 ${project.name}`" @click="beginEdit">
                          <template #icon><EditOutlined /></template>
                        </a-button>
                      </a-tooltip>
                    </div>
                    <p class="overview-desc">{{ project.description || '这个项目暂无描述。' }}</p>
                  </template>
                </div>
              </div>
              <div class="meta-strip">
                <span class="meta-tag"><ClockCircleOutlined />导入于 {{ formatTimestamp(project.importedAt) }}</span>
                <span v-if="project.updatedAt" class="meta-tag">
                  <CalendarOutlined />模型更新 {{ formatDate(project.updatedAt) }}
                </span>
              </div>
            </div>
            <div class="project-head-actions">
              <SyncControls
                target="project"
                :project-id="pid"
                :busy="syncingProject"
                @sync="handleSync"
              />
              <a-button :loading="exporting" @click="exportProject">
                <template #icon><DownloadOutlined /></template>
                导出
              </a-button>
              <a-button danger type="text" @click="openDeleteProjectModal(project.id, project.name)">
                <template #icon><DeleteOutlined /></template>
                移除项目
              </a-button>
            </div>
          </div>

          <StatCards :items="stats" />

          <section class="panel project-db-panel">
            <div class="panel-head">
              <h2 class="panel-title"><DatabaseOutlined />数据库</h2>
              <div class="panel-head-actions">
                <span class="panel-note">DATABASES · {{ databases.length }}</span>
                <a-button size="small" @click="openAddDatabaseModal(project.id)">
                  <template #icon><PlusOutlined /></template>
                  新增数据库
                </a-button>
              </div>
            </div>

            <div v-if="databases.length" class="db-grid project-db-grid">
              <div v-for="db in databases" :key="db.id" class="project-db-item">
                <router-link
                  class="db-card"
                  :class="`engine--${db.engineKey || 'generic'}`"
                  :to="dbUrl(project.id, db.id)"
                  :aria-label="`进入数据库 ${db.name}`"
                >
                  <div class="db-card-top">
                    <span class="engine-mark"><DatabaseOutlined /></span>
                    <span class="engine-pill"><span class="dot"></span>{{ db.engine }}</span>
                  </div>
                  <div class="db-card-body">
                    <h3>{{ db.name }}</h3>
                    <p class="db-endpoint">{{ endpointText(db) }}</p>
                  </div>
                  <div class="db-card-metrics">
                    <div class="db-metric"><strong>{{ formatCount(db.tableCount) }}</strong><span>数据表</span></div>
                    <div class="db-metric"><strong>{{ formatCount(db.fieldCount) }}</strong><span>字段</span></div>
                    <div class="db-metric"><strong>{{ formatCount(db.indexCount) }}</strong><span>索引</span></div>
                    <div class="db-metric"><strong>{{ formatCount(db.groupCount) }}</strong><span>分组</span></div>
                  </div>
                  <div class="db-card-foot">
                    <span class="db-driver" :title="db.driver || ''">
                      {{ db.engineKey === 'generic' ? '手动添加的数据库' : db.driver || '未指定 JDBC 驱动' }}
                    </span>
                    <span class="db-cta">浏览数据库 <ArrowRightOutlined /></span>
                  </div>
                </router-link>
                <div class="db-card-actions">
                  <a-tooltip title="编辑数据库名称">
                    <a-button
                      size="small"
                      :aria-label="`编辑数据库名称 ${db.name}`"
                      @click="openDatabaseFormModal('edit', project.id, db.id, db.name)"
                    >
                      <template #icon><EditOutlined /></template>
                    </a-button>
                  </a-tooltip>
                  <a-tooltip title="删除数据库">
                    <a-button
                      size="small"
                      danger
                      :aria-label="`删除数据库 ${db.name}`"
                      @click="openDeleteDatabaseModal(project.id, db.id, db.name, project.name)"
                    >
                      <template #icon><DeleteOutlined /></template>
                    </a-button>
                  </a-tooltip>
                </div>
              </div>
            </div>
            <div v-else class="inline-empty">
              <strong>暂无数据库</strong>
              <span>点击右上角「新增数据库」添加一个数据库。</span>
            </div>
          </section>
        </template>
      </div>
    </main>

    <GlobalSyncLoading
      :open="syncingProject"
      title="正在同步"
      message="正在与 Git 仓库同步当前项目，请稍候…"
    />

    <a-modal
      v-model:open="conflictModalOpen"
      :title="null"
      :footer="null"
      :width="560"
      :mask-closable="!conflictBusy"
      :closable="!conflictBusy"
      centered
    >
      <div v-if="syncConflict" class="sync-settings-modal conflict-modal">
        <h2 class="dbmaner-modal-title">同步冲突</h2>
        <p class="dbmaner-modal-desc">
          项目「{{ project?.name || syncConflict.name }}」在本地与 Git 仓库中的内容不一致，请选择处理方式。
        </p>
        <div class="conflict-info">
          <div><span>冲突类型</span><strong>{{ conflictKindLabel }}</strong></div>
          <div v-if="syncConflict.remoteAuthor">
            <span>远端提交者</span><strong>{{ syncConflict.remoteAuthor }}</strong>
          </div>
          <div v-if="syncConflict.remoteTime">
            <span>远端提交时间</span><strong>{{ formatConflictTime(syncConflict.remoteTime) }}</strong>
          </div>
          <div v-if="syncConflict.remoteMessage">
            <span>远端提交说明</span><strong>{{ syncConflict.remoteMessage }}</strong>
          </div>
        </div>
        <a-radio-group
          v-model:value="conflictChoice"
          :disabled="conflictBusy"
          class="conflict-choice"
        >
          <a-radio value="local">保留本地版本（覆盖 Git 仓库中的该项目）</a-radio>
          <a-radio value="remote">采用远端版本（覆盖本地项目内容）</a-radio>
          <a-radio value="custom">自定义（逐项选择使用本地还是远端）</a-radio>
        </a-radio-group>
        <div class="sync-settings-hint">
          {{
            conflictChoice === 'custom'
              ? '点击确定后进入自定义解决冲突页面，逐项选择每个冲突使用本地或远端，确认后自动同步到 Git 仓库。'
              : '处理完成后会自动提交并同步到 Git 仓库。'
          }}
        </div>
        <div v-if="conflictError" class="sync-settings-error">{{ conflictError }}</div>
        <div class="sync-settings-actions">
          <a-button :disabled="conflictBusy" @click="conflictModalOpen = false">稍后处理</a-button>
          <a-button type="primary" :loading="conflictBusy" @click="resolveConflict">确定</a-button>
        </div>
      </div>
    </a-modal>
  </div>
</template>
