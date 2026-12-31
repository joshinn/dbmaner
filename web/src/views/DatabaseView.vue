<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import {
  AlertOutlined,
  ContainerOutlined,
  DatabaseOutlined,
  MenuOutlined,
  ReloadOutlined,
  TableOutlined,
} from '@ant-design/icons-vue';
import AppHeader from '../components/AppHeader.vue';
import DatabaseOverview from '../components/DatabaseOverview.vue';
import SchemaTree from '../components/SchemaTree.vue';
import TableDetail from '../components/TableDetail.vue';
import {
  currentDb,
  loadProject,
  openDatabaseInfoModal,
  openDeleteTableModal,
  openGroupEditModal,
  openGroupFormModal,
  openTableFormModal,
  isSearching,
  resetUiForDatabase,
  store,
} from '../store';
import { dbUrl, findTable, projectUrl } from '../utils';

const route = useRoute();
const router = useRouter();
const treeRef = ref(null);

const pid = computed(() => String(route.params.pid || ''));
const dbId = computed(() => String(route.params.dbId || ''));
const tableKey = computed(() => route.params.tableKey ? String(route.params.tableKey) : null);

const payload = computed(() => store.project.data);
const project = computed(() => payload.value?.project || null);
const db = computed(() => currentDb(dbId.value));
const table = computed(() => (db.value && tableKey.value ? findTable(db.value, tableKey.value) : null));

async function ensureProject() {
  if (store.project.id !== pid.value || store.project.status === 'idle') {
    await loadProject(pid.value);
  }
}

onMounted(() => {
  resetUiForDatabase();
  ensureProject();
  window.addEventListener('keydown', handleKeydown);
  window.addEventListener('resize', handleResize);
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleKeydown);
  window.removeEventListener('resize', handleResize);
});

watch([pid, dbId], ([newPid, newDbId], [oldPid, oldDbId]) => {
  if (oldPid !== undefined && (newPid !== oldPid || newDbId !== oldDbId)) {
    resetUiForDatabase();
  }
});

watch(tableKey, (key, oldKey) => {
  if (key !== oldKey) {
    store.ui.activeTab = 'fields';
    store.ui.fieldSearch = '';
  }
});

watch(
  [project, db, table, () => store.project.status],
  () => {
    if (store.project.status === 'notFound') document.title = '项目不存在 · dbManer';
    else if (store.project.status === 'error') document.title = '项目加载失败 · dbManer';
    else if (!project.value) document.title = '正在加载项目… · dbManer';
    else if (!db.value) document.title = '数据库不存在 · dbManer';
    else if (tableKey.value && !table.value) document.title = '数据表不存在 · dbManer';
    else if (table.value) {
      document.title = `${table.value.name || table.value.key} · ${db.value.name} · ${project.value.name} · dbManer`;
    } else {
      document.title = `${db.value.name} · ${project.value.name} · dbManer`;
    }
  },
  { immediate: true }
);

function setSidebarOpen(open) {
  store.ui.sidebarOpen = Boolean(open);
}

function closeSidebar() {
  store.ui.sidebarOpen = false;
}

function handleResize() {
  if (store.ui.sidebarOpen && window.innerWidth > 1180) setSidebarOpen(false);
}

function clearTreeSearch() {
  store.ui.search = '';
  store.ui.searchCollapsedGroups = new Set();
  store.ui.searchRootCollapsed = false;
  nextTick(() => treeRef.value?.focusSearch?.());
}

function handleKeydown(event) {
  if (store.modal) return;
  const target = event.target;
  const tag = target?.tagName?.toLowerCase() || '';
  const typing =
    tag === 'input' || tag === 'textarea' || tag === 'select' || Boolean(target?.isContentEditable);

  if (event.key === 'Escape') {
    if (store.ui.sidebarOpen) {
      event.preventDefault();
      closeSidebar();
      return;
    }
    if (isSearching()) {
      event.preventDefault();
      clearTreeSearch();
      return;
    }
  }

  if (event.key === '/' && !typing && !event.metaKey && !event.ctrlKey && !event.altKey) {
    event.preventDefault();
    treeRef.value?.focusSearch?.();
    return;
  }

  if (target?.closest?.('.ant-tabs-nav')) {
    const order = ['fields', 'indexes', 'relations', 'info'];
    let index = Math.max(0, order.indexOf(store.ui.activeTab));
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
      store.ui.activeTab = order[index];
      store.ui.fieldSearch = '';
    }
  }
}

function handleAddTable() {
  if (db.value) openTableFormModal(db.value, table.value);
}

function handleAddGroup() {
  if (project.value) openGroupFormModal(project.value.id);
}

function handleEditGroup(group) {
  if (project.value) openGroupEditModal(project.value.id, group);
}

function handleDeleteTable(tableItem) {
  if (!project.value || !db.value) return;
  openDeleteTableModal(
    project.value.id,
    db.value.id,
    db.value,
    tableItem.key,
    tableItem.name,
    project.value.name
  );
}

</script>

<template>
  <div class="detail-shell">
    <AppHeader
      mode="detail"
      :project="project"
      :db="db"
      :table="table"
      :extra-crumb="tableKey && !table ? '未找到' : !db && project ? '数据库未找到' : ''"
    />

    <div class="detail-layout">
      <div
        class="sidebar-overlay"
        :class="{ 'is-open': store.ui.sidebarOpen }"
        aria-hidden="true"
        @click="closeSidebar"
      ></div>

      <aside class="sidebar" :class="{ 'is-open': store.ui.sidebarOpen }" aria-label="数据表目录">
        <SchemaTree
          v-if="project && db"
          ref="treeRef"
          :project="project"
          :db="db"
          :active-key="tableKey"
          :drawer="store.ui.sidebarOpen"
          @add-table="handleAddTable"
          @add-group="handleAddGroup"
          @edit-group="handleEditGroup"
          @delete-table="handleDeleteTable"
          @close="closeSidebar"
        />
      </aside>

      <main class="detail-content">
        <div class="mobile-bar">
          <a-button size="small" @click="setSidebarOpen(!store.ui.sidebarOpen)">
            <template #icon><MenuOutlined /></template>
            数据表目录 <span class="count-badge">{{ db?.tableCount || 0 }}</span>
          </a-button>
          <span class="mobile-current">{{ table ? table.key : '数据库概览' }}</span>
        </div>

        <div class="content-inner">
          <a-skeleton
            v-if="store.project.status === 'loading' || store.project.status === 'idle'"
            active
            :rows="10"
          />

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

          <div v-else-if="!db" class="state-card">
            <div class="state-icon tone-warning"><DatabaseOutlined /></div>
            <h1>数据库不存在</h1>
            <p>项目「{{ project.name }}」中没有 ID 为「{{ dbId }}」的数据库连接。</p>
            <div class="state-actions">
              <a-button type="primary" @click="router.push(projectUrl(project.id))">返回项目概览</a-button>
              <a-button @click="router.push('/')">返回项目库</a-button>
            </div>
          </div>

          <div v-else-if="tableKey && !table" class="state-card">
            <div class="state-icon tone-warning"><TableOutlined /></div>
            <h1>数据表不存在</h1>
            <p>数据库「{{ db.name }}」中没有名为「{{ tableKey }}」的数据表，它可能已从模型文件中移除。</p>
            <div class="state-actions">
              <a-button type="primary" @click="router.push(dbUrl(project.id, db.id))">返回数据库概览</a-button>
              <a-button @click="router.push(projectUrl(project.id))">返回项目概览</a-button>
            </div>
          </div>

          <DatabaseOverview
            v-else-if="!table"
            :project="project"
            :db="db"
            @edit-info="openDatabaseInfoModal(db)"
          />

          <TableDetail v-else :project="project" :db="db" :table="table" />
        </div>
      </main>
    </div>
  </div>
</template>
