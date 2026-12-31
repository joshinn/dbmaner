<script setup>
import { computed, onMounted, ref } from 'vue';
import { onBeforeRouteLeave } from 'vue-router';
import {
  ArrowRightOutlined,
  ContainerOutlined,
  ClockCircleOutlined,
  CloudUploadOutlined,
  ColumnWidthOutlined,
  DatabaseOutlined,
  DeleteOutlined,
  FileTextOutlined,
  FolderOutlined,
  PlusOutlined,
  ReloadOutlined,
  TableOutlined,
  AlertOutlined,
  ExclamationCircleOutlined,
} from '@ant-design/icons-vue';
import AppHeader from '../components/AppHeader.vue';
import GlobalSyncLoading from '../components/GlobalSyncLoading.vue';
import ImportBanner from '../components/ImportBanner.vue';
import SyncControls from '../components/SyncControls.vue';
import {
  importFiles,
  loadHome,
  openDeleteProjectModal,
  openProjectFormModal,
  store,
} from '../store';
import { apiJson, errorMessage } from '../api';
import { toastError, toastSuccess } from '../toast';
import { dbUrl, formatCount, formatTimestamp, projectUrl } from '../utils';

const fileInput = ref(null);
const projects = computed(() => store.home.projects || []);
const importing = computed(() => Boolean(store.importJob?.active));
const totalDatabases = computed(() =>
  projects.value.reduce((sum, p) => sum + Number(p.databaseCount || 0), 0)
);
const totalTables = computed(() =>
  projects.value.reduce((sum, p) => sum + Number(p.tableCount || 0), 0)
);

onMounted(() => {
  if (store.home.status === 'idle') loadHome();
});

function triggerImport() {
  if (importing.value) return;
  fileInput.value?.click();
}

function onFilesChange(event) {
  const files = Array.from(event.target.files || []);
  event.target.value = '';
  if (files.length) importFiles(files);
}

// 首页同步：拉取远端并对比，弹窗让用户选择要同步到本地 / 上传到 Git 的项目。
const syncBusy = ref(false);
const syncDialogOpen = ref(false);
const syncApplying = ref(false);
const syncDialogError = ref('');
const syncRemoteItems = ref([]);
const syncLocalItems = ref([]);

const REMOTE_KIND_LABELS = {
  new: '远端新增',
  updated: '远端更新',
  deleted: '远端已删除',
  conflict: '有冲突',
};
const LOCAL_KIND_LABELS = {
  'local-new': '本地新增',
  'local-updated': '本地修改',
  'local-deleted': '本地删除',
};
const CONFLICT_TYPE_LABELS = {
  'both-modified': '本地与远端均有修改',
  'remote-deleted': '远端已删除，本地有修改',
  'local-deleted': '本地已删除，远端有修改',
  'no-base': '本地与远端内容不同',
};

function remoteKindLabel(kind) {
  return REMOTE_KIND_LABELS[kind] || kind;
}

function localKindLabel(kind) {
  return LOCAL_KIND_LABELS[kind] || kind;
}

function conflictTypeLabel(kind) {
  return CONFLICT_TYPE_LABELS[kind] || '本地与远端存在冲突';
}

function formatRemoteTime(value) {
  if (!value) return '';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString('zh-CN', { hour12: false });
}

// 同步进行中禁止离开首页，防止用户跳转到其他页面。
onBeforeRouteLeave(() => !(syncBusy.value || syncApplying.value));

async function handleSync() {
  if (syncBusy.value || syncApplying.value) return;
  syncBusy.value = true;
  try {
    const result = await apiJson('POST', '/api/sync/compare', {});
    const remote = Array.isArray(result.remoteChanges) ? result.remoteChanges : [];
    const local = Array.isArray(result.localChanges) ? result.localChanges : [];
    if (!remote.length && !local.length) {
      toastSuccess('项目库已是最新');
      return;
    }
    syncRemoteItems.value = remote.map((item) => ({
      ...item,
      selected: Boolean(item.defaultSelected),
    }));
    syncLocalItems.value = local.map((item) => ({
      ...item,
      selected: Boolean(item.defaultSelected),
    }));
    syncDialogError.value = '';
    syncDialogOpen.value = true;
  } catch (error) {
    toastError(errorMessage(error, '同步失败，请稍后重试。'));
  } finally {
    syncBusy.value = false;
  }
}

async function confirmSync() {
  if (syncApplying.value) return;
  const syncIds = syncRemoteItems.value
    .filter((item) => item.selected)
    .map((item) => item.projectId);
  const uploads = syncLocalItems.value
    .filter((item) => item.selected)
    .map((item) => item.projectId);
  if (!syncIds.length && !uploads.length) {
    syncDialogError.value = '请至少选择一个要同步的项目。';
    return;
  }
  syncApplying.value = true;
  syncDialogError.value = '';
  try {
    const result = await apiJson('POST', '/api/sync/apply', { sync: syncIds, uploads });
    syncDialogOpen.value = false;
    await loadHome();
    const parts = [];
    const synced = (result.synced || []).length;
    const uploaded = (result.uploaded || []).length;
    const conflicts = (result.conflicts || []).length;
    if (synced) parts.push(`同步 ${synced} 个项目`);
    if (uploaded) parts.push(`上传 ${uploaded} 个项目`);
    if (conflicts) parts.push(`${conflicts} 个项目存在冲突`);
    toastSuccess(parts.length ? `同步完成：${parts.join('，')}` : '同步完成');
  } catch (error) {
    syncDialogError.value = errorMessage(error, '同步失败，请稍后重试。');
    await loadHome();
  } finally {
    syncApplying.value = false;
  }
}
</script>

<template>
  <div class="home-shell">
    <AppHeader mode="site" :project-count="store.home.status === 'ready' ? projects.length : null" />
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
          <p class="home-lead">
            导入 JSON 模型文件，每个文件保存为一个独立项目。支持一次导入多个文件，所有项目仅保存在本机。
          </p>
        </div>
        <div class="home-head-actions">
          <a-button @click="openProjectFormModal">
            <template #icon><PlusOutlined /></template>
            新建项目
          </a-button>
          <a-button :loading="importing" @click="triggerImport">
            <template #icon><CloudUploadOutlined v-if="!importing" /></template>
            {{ importing ? '正在导入…' : '导入 JSON' }}
          </a-button>
          <SyncControls target="global" @sync="handleSync" />
          <input
            ref="fileInput"
            type="file"
            accept=".json,application/json"
            multiple
            hidden
            @change="onFilesChange"
          />
        </div>
      </section>

      <section class="container project-section" aria-labelledby="projects-title">
        <div class="section-head section-head--compact">
          <div>
            <span class="section-kicker">PROJECTS</span>
            <h2 id="projects-title">
              我的项目 <span class="count-badge">{{ projects.length }}</span>
            </h2>
          </div>
          <span class="section-note">
            {{
              projects.length
                ? `共 ${projects.length} 个项目 · ${formatCount(totalDatabases)} 个数据库 · ${formatCount(totalTables)} 张数据表`
                : '导入的 JSON 文件会保存在本机项目库'
            }}
          </span>
        </div>

        <ImportBanner />

        <a-skeleton v-if="store.home.status === 'loading' || store.home.status === 'idle'" active :rows="4" />

        <div v-else-if="store.home.status === 'error'" class="state-card">
          <div class="state-icon"><AlertOutlined /></div>
          <h1>项目库加载失败</h1>
          <p>{{ store.home.error || '无法读取本地项目库，请稍后重试。' }}</p>
          <div class="state-actions">
            <a-button type="primary" @click="loadHome">
              <template #icon><ReloadOutlined /></template>
              重新加载
            </a-button>
          </div>
        </div>

        <div v-else-if="projects.length" class="project-grid">
          <article v-for="project in projects" :key="project.id" class="project-card">
            <div class="project-card-head">
              <router-link class="project-card-title-link" :to="projectUrl(project.id)">
                <span class="project-icon"><ContainerOutlined /></span>
                <span class="project-title">
                  <span class="project-name-row">
                    <span class="project-name">{{ project.name }}</span>
                    <span
                      v-if="project.syncState === 'conflict'"
                      class="project-conflict-badge"
                      title="该项目与 Git 仓库存在同步冲突，进入项目处理"
                    >
                      有冲突
                    </span>
                  </span>
                  <span class="project-desc">{{ project.description || '暂无项目描述' }}</span>
                </span>
              </router-link>
              <a-tooltip title="移除项目">
                <a-button
                  type="text"
                  danger
                  :aria-label="`移除项目 ${project.name}`"
                  @click="openDeleteProjectModal(project.id, project.name)"
                >
                  <template #icon><DeleteOutlined /></template>
                </a-button>
              </a-tooltip>
            </div>

            <div class="project-card-metrics">
              <span><DatabaseOutlined /><strong>{{ formatCount(project.databaseCount) }}</strong> 个数据库</span>
              <span><TableOutlined /><strong>{{ formatCount(project.tableCount) }}</strong> 张表</span>
              <span><ColumnWidthOutlined /><strong>{{ formatCount(project.fieldCount) }}</strong> 个字段</span>
              <span><FolderOutlined /><strong>{{ formatCount(project.groupCount) }}</strong> 个分组</span>
            </div>

            <div class="project-db-links">
              <template v-if="project.databases?.length">
                <router-link
                  v-for="db in project.databases.slice(0, 3)"
                  :key="db.id"
                  class="project-db-chip"
                  :class="`engine--${db.engineKey || 'generic'}`"
                  :to="dbUrl(project.id, db.id)"
                  :title="`直接进入数据库 ${db.name}`"
                >
                  <span class="engine-dot" aria-hidden="true"></span>
                  <span class="pdb-name">{{ db.name }}</span>
                  <span class="pdb-engine">{{ db.engine }}</span>
                  <span class="pdb-count">{{ formatCount(db.tableCount) }} 表</span>
                  <ArrowRightOutlined />
                </router-link>
                <span v-if="project.databases.length > 3" class="project-db-more">
                  +{{ project.databases.length - 3 }} 个数据库
                </span>
              </template>
              <span v-else class="project-db-empty">暂无数据库</span>
            </div>

            <div class="project-card-foot">
              <span
                v-if="project.sourceFile"
                class="project-file"
                :title="`数据源：${project.sourceFile}`"
              >
                <FileTextOutlined /><span>{{ project.sourceFile }}</span>
              </span>
              <div class="project-card-foot-row">
                <span
                  class="project-imported"
                  :title="project.sourceFile ? '导入时间' : '创建时间'"
                  :aria-label="project.sourceFile ? '导入时间' : '创建时间'"
                >
                  <ClockCircleOutlined />{{ formatTimestamp(project.importedAt) }}
                </span>
                <router-link class="project-open" :to="projectUrl(project.id)">
                  查看项目 <ArrowRightOutlined />
                </router-link>
              </div>
            </div>
          </article>
        </div>

        <div v-else class="home-empty">
          <div class="home-empty-icon"><CloudUploadOutlined /></div>
          <h3>还没有导入任何项目</h3>
          <p>
            点击「导入 JSON」选择一个或多个模型文件。每个文件会作为一个独立项目保存在本机，之后可以随时切换查看。
          </p>
          <a-button type="primary" size="large" :disabled="importing" @click="triggerImport">
            <template #icon><CloudUploadOutlined /></template>
            选择 JSON 文件
          </a-button>
          <div class="home-empty-hint">支持一次选择多个文件 · 单个文件最大 32 MB · 数据仅保存在本机</div>
        </div>
      </section>

      <footer class="container home-footer">
        <span>dbManer · 本地运行，导入的项目仅保存在本机</span>
        <span>支持导入多个 JSON 项目</span>
      </footer>
    </main>

    <GlobalSyncLoading
      :open="syncBusy || syncApplying"
      :title="syncApplying ? '正在应用同步结果' : '正在同步'"
      :message="
        syncApplying
          ? '正在同步项目并上传到 Git 仓库，请稍候…'
          : '正在拉取 Git 仓库并与本地项目对比，请稍候…'
      "
    />

    <a-modal
      v-model:open="syncDialogOpen"
      :title="null"
      :footer="null"
      :width="680"
      :destroy-on-close="true"
      :mask-closable="!syncApplying"
      :closable="!syncApplying"
      centered
    >
      <div class="sync-dialog">
        <h2 class="dbmaner-modal-title">同步项目</h2>
        <p class="dbmaner-modal-desc">
          已拉取 Git 仓库数据并与本地项目对比。请选择需要同步到本地的项目；本地有未上传的修改时，也会列出供选择上传。
        </p>

        <div v-if="syncRemoteItems.length" class="sync-section">
          <div class="sync-section-title">远端有差异的项目（勾选后同步到本地）</div>
          <div class="sync-list">
            <label
              v-for="item in syncRemoteItems"
              :key="item.projectId"
              class="sync-row"
              :class="{ 'is-conflict': item.conflict }"
            >
              <a-checkbox v-model:checked="item.selected" :disabled="syncApplying" />
              <div class="sync-row-body">
                <div class="sync-row-head">
                  <span class="sync-row-name">{{ item.name }}</span>
                  <span class="sync-kind" :class="`sync-kind--${item.kind}`">
                    {{ remoteKindLabel(item.kind) }}
                  </span>
                </div>
                <div v-if="item.conflict" class="sync-row-conflict">
                  <ExclamationCircleOutlined />
                  {{ conflictTypeLabel(item.conflictType) }}；勾选后该项目会标记为冲突，需进入项目概览页处理。
                </div>
                <div
                  v-if="item.remoteAuthor || item.remoteTime || item.remoteMessage"
                  class="sync-row-meta"
                >
                  <span v-if="item.remoteAuthor">{{ item.remoteAuthor }}</span>
                  <span v-if="item.remoteTime">{{ formatRemoteTime(item.remoteTime) }}</span>
                  <span v-if="item.remoteMessage">{{ item.remoteMessage }}</span>
                </div>
              </div>
            </label>
          </div>
        </div>

        <div v-if="syncLocalItems.length" class="sync-section">
          <div class="sync-section-title">本地修改（勾选后上传到 Git 仓库）</div>
          <div class="sync-list">
            <label v-for="item in syncLocalItems" :key="item.projectId" class="sync-row">
              <a-checkbox v-model:checked="item.selected" :disabled="syncApplying" />
              <div class="sync-row-body">
                <div class="sync-row-head">
                  <span class="sync-row-name">{{ item.name }}</span>
                  <span class="sync-kind sync-kind--local">{{ localKindLabel(item.kind) }}</span>
                </div>
              </div>
            </label>
          </div>
        </div>

        <div v-if="syncDialogError" class="sync-settings-error">{{ syncDialogError }}</div>
        <div class="sync-settings-actions">
          <a-button :disabled="syncApplying" @click="syncDialogOpen = false">取消</a-button>
          <a-button type="primary" :loading="syncApplying" @click="confirmSync">确定</a-button>
        </div>
      </div>
    </a-modal>
  </div>
</template>
