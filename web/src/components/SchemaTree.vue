<script setup>
import { computed, ref } from 'vue';
import { useRouter } from 'vue-router';
import {
  RightOutlined,
  DownOutlined,
  UpOutlined,
  CloseOutlined,
  DatabaseOutlined,
  DeleteOutlined,
  EditOutlined,
  FolderAddOutlined,
  FolderOutlined,
  PlusOutlined,
  SearchOutlined,
  TableOutlined,
} from '@ant-design/icons-vue';
import { isSearching, store } from '../store';
import { ICONS } from '../icons';
import { filterTree, tableUrl } from '../utils';

const props = defineProps({
  project: { type: Object, required: true },
  db: { type: Object, required: true },
  activeKey: { type: String, default: null },
  drawer: { type: Boolean, default: false },
});

const emit = defineEmits(['add-table', 'add-group', 'edit-group', 'delete-table', 'close']);
const router = useRouter();
const searchInput = ref(null);

const searching = computed(() => isSearching());
const rootDatabaseName = computed(() => String(props.db.database || '').trim());
const rootName = computed(() =>
  rootDatabaseName.value ? `${props.db.name} [${rootDatabaseName.value}]` : props.db.name
);
const collapseSet = computed(() =>
  searching.value ? store.ui.searchCollapsedGroups : store.ui.collapsedGroups
);
const rootCollapsed = computed(() =>
  searching.value ? store.ui.searchRootCollapsed : store.ui.rootCollapsed
);
const groups = computed(() => filterTree(props.db, store.ui.search));
const shownCount = computed(() =>
  groups.value.reduce((total, entry) => total + entry.tables.length, 0)
);

function focusSearch() {
  const el = searchInput.value?.focus
    ? searchInput.value
    : searchInput.value?.$el?.querySelector('input');
  if (el?.focus) el.focus();
  if (el?.select) el.select();
}

defineExpose({ focusSearch });

function onSearchChange() {
  store.ui.searchCollapsedGroups = new Set();
  store.ui.searchRootCollapsed = false;
}

function clearSearch() {
  store.ui.search = '';
  onSearchChange();
  focusSearch();
}

function toggleRoot() {
  if (searching.value) store.ui.searchRootCollapsed = !store.ui.searchRootCollapsed;
  else store.ui.rootCollapsed = !store.ui.rootCollapsed;
}

function toggleGroup(groupId) {
  const set = collapseSet.value;
  if (set.has(groupId)) set.delete(groupId);
  else set.add(groupId);
}

function isGroupOpen(groupId) {
  return !collapseSet.value.has(groupId);
}

function expandAll() {
  collapseSet.value.clear();
}

function collapseAll() {
  collapseSet.value.clear();
  for (const group of props.db.groups || []) collapseSet.value.add(group.id);
}

function openTable(tableKey) {
  router.push(tableUrl(props.project.id, props.db.id, tableKey));
  if (props.drawer) emit('close');
}
</script>

<template>
  <div class="schema-tree">
    <div class="sidebar-head">
      <div class="sidebar-kicker">SCHEMA TREE</div>
      <div class="sidebar-title-row">
        <h2 class="sidebar-title">
          数据表 <span class="count-badge">{{ db.tableCount }}</span>
        </h2>
        <div class="tree-tools">
          <a-tooltip title="展开全部分组">
            <a-button type="text" size="small" aria-label="展开全部分组" @click="expandAll">
              <template #icon><DownOutlined /></template>
            </a-button>
          </a-tooltip>
          <a-tooltip title="折叠全部分组">
            <a-button type="text" size="small" aria-label="折叠全部分组" @click="collapseAll">
              <template #icon><UpOutlined /></template>
            </a-button>
          </a-tooltip>
          <a-tooltip v-if="drawer" title="关闭目录">
            <a-button type="text" size="small" class="sidebar-close" aria-label="关闭数据表目录" @click="emit('close')">
              <template #icon><CloseOutlined /></template>
            </a-button>
          </a-tooltip>
        </div>
      </div>
      <a-input
        ref="searchInput"
        v-model:value="store.ui.search"
        allow-clear
        placeholder="搜索表名、字段或类型…"
        aria-label="搜索数据表"
        @change="onSearchChange"
      >
        <template #prefix><SearchOutlined style="color: var(--muted)" /></template>
        <template #suffix><kbd class="search-kbd">/</kbd></template>
      </a-input>
      <div style="height: 10px"></div>
      <a-button class="sidebar-add-table" @click="emit('add-table')">
        <template #icon><PlusOutlined /></template>
        新建表
      </a-button>
    </div>

    <nav class="sidebar-tree-wrap" aria-label="`${db.name} 数据表目录`">
      <div v-if="searching" class="tree-result-note">
        筛选结果 · {{ shownCount }} / {{ db.tableCount }} 张表
      </div>
      <div class="tree">
        <div class="tree-root">
          <div class="tree-root-item">
            <button type="button" class="tree-row tree-root-row" :aria-expanded="!rootCollapsed" @click="toggleRoot">
              <RightOutlined class="tree-chevron" :class="{ 'is-open': !rootCollapsed }" />
              <span class="tree-root-icon"><DatabaseOutlined /></span>
              <span class="tree-root-text">
                <span class="tree-root-name" :title="rootName">
                  {{ db.name }}<span v-if="rootDatabaseName" class="tree-root-db-name"> [{{ rootDatabaseName }}]</span>
                </span>
                <span class="tree-root-meta">
                  {{ searching ? `筛选出 ${shownCount} / ${db.tableCount} 张表` : `数据库 · 共 ${db.tableCount} 张表` }}
                </span>
              </span>
              <span class="tree-group-count">{{ shownCount }}</span>
            </button>
            <a-tooltip title="新建分组">
              <button
                type="button"
                class="tree-root-add-group"
                aria-label="新建分组"
                @click="emit('add-group')"
              >
                <FolderAddOutlined />
              </button>
            </a-tooltip>
          </div>

          <div v-if="!rootCollapsed" class="tree-children">
            <template v-if="groups.length">
              <div v-for="entry in groups" :key="entry.group.id" class="tree-group">
                <div class="tree-group-item">
                  <button
                    type="button"
                    class="tree-row tree-group-row"
                    :aria-expanded="isGroupOpen(entry.group.id)"
                    @click="toggleGroup(entry.group.id)"
                  >
                    <RightOutlined
                      class="tree-chevron"
                      :class="{ 'is-open': isGroupOpen(entry.group.id) }"
                    />
                    <FolderOutlined class="tree-folder-icon" />
                    <span class="tree-group-name">{{ entry.group.name }}</span>
                    <span class="tree-group-count">{{ entry.tables.length }}</span>
                  </button>
                  <a-tooltip title="编辑分组">
                    <button
                      type="button"
                      class="tree-group-edit"
                      :aria-label="`编辑分组 ${entry.group.name}`"
                      @click="emit('edit-group', entry.group)"
                    >
                      <EditOutlined />
                    </button>
                  </a-tooltip>
                </div>
                <div v-if="isGroupOpen(entry.group.id)" class="tree-children tree-tables">
                  <div v-for="{ table, fieldMatch } in entry.tables" :key="table.key" class="tree-table-item">
                    <a
                      class="tree-row tree-table-row"
                      :class="{ 'is-active': table.key === activeKey }"
                      :href="tableUrl(project.id, db.id, table.key)"
                      :title="`${table.key}${table.name ? ` · ${table.name}` : ''}`"
                      :aria-current="table.key === activeKey ? 'page' : undefined"
                      @click.prevent="openTable(table.key)"
                    >
                      <span class="tree-table-icon"><TableOutlined /></span>
                      <span class="tree-table-text">
                        <span class="tree-table-key">{{ table.key }}</span>
                        <span class="tree-table-name" :class="{ 'is-match': fieldMatch }">
                          {{ fieldMatch ? `字段 · ${fieldMatch.key}` : table.name || '未命名数据表' }}
                        </span>
                      </span>
                      <span class="tree-field-count" :title="`${table.fieldCount} 个字段`">{{ table.fieldCount }}</span>
                    </a>
                    <button
                      type="button"
                      class="tree-table-delete"
                      :title="`删除数据表 ${table.key}`"
                      :aria-label="`删除数据表 ${table.key}`"
                      @click="emit('delete-table', table)"
                    >
                      <DeleteOutlined />
                    </button>
                  </div>
                </div>
              </div>
            </template>
            <div v-else class="tree-empty">
              <component :is="searching ? ICONS.search : ICONS.table" />
              <strong>{{ searching ? '没有找到匹配的数据表' : '暂无数据表' }}</strong>
              <span>{{ searching ? '试试更换关键词，或搜索字段名与数据类型。' : '当前数据库中没有可浏览的数据表。' }}</span>
              <div v-if="searching">
                <a-button type="link" size="small" @click="clearSearch">清除搜索</a-button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </nav>

    <footer class="sidebar-foot">
      <div class="sidebar-foot-row">
        <DatabaseOutlined />
        <strong>{{ project.name }}</strong>
      </div>
    </footer>
  </div>
</template>

<style scoped>
.search-kbd {
  font-family: var(--font-mono);
  font-size: 11px;
  padding: 0 5px;
  border-radius: 4px;
  border: 1px solid var(--line);
  background: var(--surface-soft);
  color: var(--muted);
}
</style>
