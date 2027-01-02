<script setup>
import { computed, ref, watch } from 'vue';
import {
  CalendarOutlined,
  HistoryOutlined,
  ReloadOutlined,
  UserOutlined,
} from '@ant-design/icons-vue';
import { apiGet, errorMessage } from '../api';
import { formatTimestamp, groupHistoryByDate } from '../utils';

const props = defineProps({
  /** project：项目改动；database：数据库改动；table：数据表最细粒度改动。 */
  target: { type: String, default: 'project' },
  projectId: { type: String, required: true },
  dbId: { type: String, default: '' },
  tableKey: { type: String, default: '' },
  /** 弹窗副标题中展示的项目 / 数据库 / 数据表名称。 */
  subject: { type: String, default: '' },
});

const open = ref(false);
const loading = ref(false);
const refreshing = ref(false);
const error = ref('');
const refreshError = ref('');
const entries = ref([]);
const fetchedAt = ref(null);
let requestId = 0;

const endpoint = computed(() => {
  const pid = encodeURIComponent(props.projectId || '');
  const db = encodeURIComponent(props.dbId || '');
  const table = encodeURIComponent(props.tableKey || '');
  if (props.target === 'database') return `/api/projects/${pid}/databases/${db}/history`;
  if (props.target === 'table') {
    return `/api/projects/${pid}/databases/${db}/tables/${table}/history`;
  }
  return `/api/projects/${pid}/history`;
});

const targetLabel = computed(
  () => ({ project: '项目', database: '数据库', table: '数据表' }[props.target] || '项目')
);
const modalTitle = computed(() => `${targetLabel.value}改动历史`);
const subjectText = computed(() =>
  props.subject ? `${targetLabel.value}「${props.subject}」` : targetLabel.value
);
const groups = computed(() => groupHistoryByDate(entries.value));

/**
 * Stale-while-revalidate: show the local cache immediately (cacheOnly), then
 * ask the backend to refresh from Git (respecting the server-side fetch TTL;
 * `force` bypasses it for the manual refresh button) and replace the list once
 * fresh data arrives.
 */
async function load({ force = false, keepEntries = false } = {}) {
  if (!props.projectId) return;
  const current = ++requestId;
  error.value = '';
  refreshError.value = '';
  if (!keepEntries) {
    entries.value = [];
    fetchedAt.value = null;
    loading.value = true;
  }
  refreshing.value = false;

  let hasCache = false;
  if (!force) {
    try {
      const cached = await apiGet(`${endpoint.value}?cacheOnly=true`);
      if (current !== requestId) return;
      if (cached?.cacheAvailable) {
        entries.value = Array.isArray(cached.entries) ? cached.entries : [];
        fetchedAt.value = typeof cached?.fetchedAt === 'number' ? cached.fetchedAt : null;
        hasCache = true;
        loading.value = false;
      }
    } catch (_error) {
      // No local cache yet or repository not configured; the refresh request
      // below reports the real error to the user.
    }
    if (current !== requestId) return;
  } else {
    hasCache = keepEntries && entries.value.length > 0;
  }

  refreshing.value = true;
  try {
    const data = await apiGet(force ? `${endpoint.value}?force=true` : endpoint.value);
    if (current !== requestId) return;
    entries.value = Array.isArray(data?.entries) ? data.entries : [];
    fetchedAt.value = typeof data?.fetchedAt === 'number' ? data.fetchedAt : null;
    error.value = '';
    refreshError.value = data?.refreshFailed ? '获取最新记录失败，当前显示本地缓存。' : '';
  } catch (err) {
    if (current !== requestId) return;
    if (hasCache || (keepEntries && entries.value.length > 0)) {
      refreshError.value = '获取最新记录失败，当前显示本地缓存。';
    } else {
      entries.value = [];
      error.value = errorMessage(err, '读取改动历史失败，请稍后重试。');
    }
  } finally {
    if (current === requestId) {
      loading.value = false;
      refreshing.value = false;
    }
  }
}

function refresh() {
  if (loading.value || refreshing.value) return;
  load({ force: true, keepEntries: true });
}

watch(open, (isOpen) => {
  if (isOpen) load();
  else requestId += 1;
});

watch(
  () => [props.projectId, props.dbId, props.tableKey],
  () => {
    if (open.value) load();
  }
);

function linesFor(entry) {
  if (props.target === 'project') {
    if (entry.deleted) return ['项目已删除'];
    const lines = (entry.databases || []).map((name) => `数据库「${name}」有改动`);
    return lines.length ? lines : ['项目信息有改动'];
  }
  if (props.target === 'database') {
    if (entry.action === 'added') return ['数据库已新增'];
    if (entry.action === 'deleted') return ['数据库已删除'];
    const lines = (entry.tables || []).map((name) => `数据表「${name}」有改动`);
    return lines.length ? lines : ['数据库信息有改动'];
  }
  const lines = entry.changes || [];
  if (lines.length) return lines;
  return [entry.deleted ? '数据表已删除' : '数据表有改动'];
}

function commitTitle(entry) {
  return [entry.hash ? entry.hash.slice(0, 7) : '', entry.message || '']
    .filter(Boolean)
    .join(' · ');
}
</script>

<template>
  <a-tooltip :title="modalTitle">
    <a-button :aria-label="`查看${modalTitle}`" @click="open = true">
      <template #icon><HistoryOutlined /></template>
    </a-button>
  </a-tooltip>
  <a-modal
    :open="open"
    :title="null"
    :footer="null"
    :width="560"
    centered
    @cancel="open = false"
  >
    <div class="history-modal">
      <div class="history-head">
        <div class="history-head-text">
          <h2 class="dbmaner-modal-title">{{ modalTitle }}</h2>
          <p class="dbmaner-modal-desc">
            {{ subjectText }} 的 Git 改动记录，按日期分组显示。
          </p>
        </div>
        <a-tooltip title="重新获取">
          <a-button
            class="history-refresh-btn"
            :loading="refreshing"
            :disabled="loading"
            :aria-label="`重新获取${modalTitle}`"
            @click="refresh"
          >
            <template #icon><ReloadOutlined /></template>
          </a-button>
        </a-tooltip>
      </div>
      <div v-if="!loading" class="history-meta">
        <span>最近获取：{{ fetchedAt ? formatTimestamp(fetchedAt) : '—' }}</span>
        <span v-if="refreshing" class="history-fetching">获取中…</span>
      </div>
      <div v-if="refreshError" class="history-refreshing is-error">{{ refreshError }}</div>
      <div v-if="loading" class="history-state">正在读取改动历史…</div>
      <div v-else-if="error" class="history-state is-error">
        <span>{{ error }}</span>
        <a-button size="small" @click="load()">重试</a-button>
      </div>
      <div v-else-if="!entries.length && refreshing" class="history-state">
        正在获取最新改动记录…
      </div>
      <div v-else-if="!entries.length" class="history-state">暂无改动历史</div>
      <div v-else class="history-groups">
        <section v-for="group in groups" :key="group.date" class="history-group">
          <h3 class="history-date">
            <CalendarOutlined />
            <span>{{ group.date }}</span>
            <span class="history-date-count">{{ group.entries.length }} 次改动</span>
          </h3>
          <ul class="history-entries">
            <li
              v-for="entry in group.entries"
              :key="entry.hash"
              class="history-entry"
              :title="commitTitle(entry)"
            >
              <div class="history-entry-lines">
                <div
                  v-for="(line, index) in linesFor(entry)"
                  :key="index"
                  class="history-line"
                >
                  {{ line }}
                </div>
              </div>
              <div class="history-author">
                <UserOutlined />
                <span>{{ entry.author || '未知作者' }}</span>
              </div>
            </li>
          </ul>
        </section>
      </div>
    </div>
  </a-modal>
</template>
