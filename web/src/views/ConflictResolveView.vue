<script setup>
import { computed, onBeforeUnmount, onMounted, reactive, ref } from 'vue';
import { onBeforeRouteLeave, useRoute, useRouter } from 'vue-router';
import {
  ArrowLeftOutlined,
  ExclamationCircleOutlined,
  ReloadOutlined,
} from '@ant-design/icons-vue';
import AppHeader from '../components/AppHeader.vue';
import GlobalSyncLoading from '../components/GlobalSyncLoading.vue';
import { apiGet, apiJson, errorMessage } from '../api';
import { loadHome, loadProject, store } from '../store';
import { toastError, toastSuccess } from '../toast';
import { projectUrl } from '../utils';

const route = useRoute();
const router = useRouter();
const pid = computed(() => String(route.params.pid || ''));

const loading = ref(true);
const error = ref('');
const data = ref(null);
const choices = reactive({});
const resolving = ref(false);
const resolveError = ref('');

const KIND_LABELS = {
  'both-modified': '本地与远端均有修改',
  'remote-deleted': '远端已删除，本地有修改',
  'local-deleted': '本地已删除，远端有修改',
  'no-base': '本地与远端内容不同',
};

const headerProject = computed(() => {
  const current = store.project.data?.project;
  if (current && current.id === pid.value) return current;
  return data.value ? { id: pid.value, name: data.value.name } : { id: pid.value, name: '项目' };
});
const kindLabel = computed(() => KIND_LABELS[data.value?.kind] || '本地与远端存在冲突');
const items = computed(() => data.value?.items || []);
const groups = computed(() => {
  const result = [];
  for (const item of items.value) {
    let group = result.find((entry) => entry.name === item.group);
    if (!group) {
      group = { name: item.group, items: [] };
      result.push(group);
    }
    group.items.push(item);
  }
  return result;
});
const chosenCount = computed(
  () => items.value.filter((item) => choices[item.key] === 'local' || choices[item.key] === 'remote').length
);
const allChosen = computed(() => items.value.length > 0 && chosenCount.value === items.value.length);
const localCount = computed(
  () => items.value.filter((item) => choices[item.key] === 'local').length
);
const remoteCount = computed(
  () => items.value.filter((item) => choices[item.key] === 'remote').length
);
const pendingCount = computed(() => items.value.length - chosenCount.value);
const showPresenceBanner = computed(
  () => data.value && (!data.value.localExists || !data.value.remoteExists)
);

function formatTime(value) {
  if (!value) return '';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString('zh-CN', { hour12: false });
}

function clearChoices() {
  for (const key of Object.keys(choices)) delete choices[key];
}

async function load(keepError = false) {
  loading.value = true;
  if (!keepError) error.value = '';
  try {
    const result = await apiGet(`/api/projects/${encodeURIComponent(pid.value)}/conflict/compare`);
    data.value = result;
    clearChoices();
  } catch (err) {
    error.value = errorMessage(err, '加载冲突对比失败，请稍后重试。');
  } finally {
    loading.value = false;
  }
}

onMounted(() => {
  if (!store.project.data || store.project.id !== pid.value) {
    loadProject(pid.value);
  }
  load();
});

onBeforeUnmount(() => {
  clearChoices();
});

onBeforeRouteLeave(() => !resolving.value);

function choose(item, choice) {
  if (resolving.value) return;
  choices[item.key] = choice;
  resolveError.value = '';
}

function selectAll(choice) {
  if (resolving.value) return;
  for (const item of items.value) choices[item.key] = choice;
  resolveError.value = '';
}

function backToProject() {
  if (resolving.value) return;
  router.push(projectUrl(pid.value));
}

async function confirmCustom() {
  if (resolving.value) return;
  if (!allChosen.value) {
    resolveError.value = '请为每个冲突项选择使用本地版本还是远端版本。';
    return;
  }
  resolving.value = true;
  resolveError.value = '';
  try {
    await apiJson('POST', `/api/projects/${encodeURIComponent(pid.value)}/conflict/resolve`, {
      choice: 'custom',
      selections: items.value.map((item) => ({ key: item.key, choice: choices[item.key] })),
    });
    await Promise.all([loadProject(pid.value), loadHome()]);
    resolving.value = false;
    toastSuccess('已按自定义选择解决冲突并同步到 Git');
    router.replace(projectUrl(pid.value));
  } catch (err) {
    const message = errorMessage(err, '冲突处理失败，请稍后重试。');
    resolveError.value = message;
    toastError(message);
    // 远端可能已更新并刷新了冲突快照，重新加载最新对比。
    try {
      const result = await apiGet(`/api/projects/${encodeURIComponent(pid.value)}/conflict/compare`);
      data.value = result;
      clearChoices();
    } catch {
      // keep the current comparison and error message
    }
    resolving.value = false;
  }
}
</script>

<template>
  <div class="conflict-page-shell">
    <AppHeader mode="detail" :project="headerProject" extra-crumb="解决冲突" />

    <main id="main-content" class="content project-page">
      <div class="content-inner conflict-resolve">
        <a-skeleton v-if="loading" active :rows="8" />

        <div v-else-if="error" class="state-card">
          <div class="state-icon"><ExclamationCircleOutlined /></div>
          <h1>无法加载冲突对比</h1>
          <p>{{ error }}</p>
          <div class="state-actions">
            <a-button type="primary" @click="load()">
              <template #icon><ReloadOutlined /></template>
              重新加载
            </a-button>
            <a-button @click="backToProject">返回项目</a-button>
          </div>
        </div>

        <template v-else-if="data">
          <div class="conflict-page-head">
            <div class="conflict-page-intro">
              <button type="button" class="conflict-back" @click="backToProject">
                <ArrowLeftOutlined /> 返回项目概览
              </button>
              <h1>自定义解决冲突</h1>
              <p class="conflict-page-lead">
                项目「{{ data.name }}」存在同步冲突（{{ kindLabel }}）。请为下方每个冲突项单独选择使用本地版本还是远端版本，确认后会合并并自动同步到 Git 仓库。
              </p>
              <div
                v-if="data.remoteAuthor || data.remoteTime || data.remoteMessage"
                class="conflict-remote-meta"
              >
                <span v-if="data.remoteAuthor">远端提交者：{{ data.remoteAuthor }}</span>
                <span v-if="data.remoteTime">时间：{{ formatTime(data.remoteTime) }}</span>
                <span v-if="data.remoteMessage">说明：{{ data.remoteMessage }}</span>
              </div>
            </div>
            <div class="conflict-summary">
              <span>共 <strong>{{ items.length }}</strong> 项冲突</span>
              <span class="is-local">本地 <strong>{{ localCount }}</strong></span>
              <span class="is-remote">远端 <strong>{{ remoteCount }}</strong></span>
              <span class="is-pending">未选 <strong>{{ pendingCount }}</strong></span>
            </div>
          </div>

          <div v-if="showPresenceBanner" class="sync-conflict-banner">
            <ExclamationCircleOutlined />
            <span>
              {{
                !data.localExists
                  ? '本地项目已删除，远端仍有该项目内容；请选择使用本地（删除远端项目）还是远端版本（恢复本地）。'
                  : '远端已删除该项目，本地仍有该项目内容；请选择使用本地（恢复远端项目）还是远端版本（删除本地项目）。'
              }}
            </span>
          </div>

          <div class="conflict-toolbar">
            <span class="conflict-toolbar-hint">
              已选择 {{ chosenCount }} / {{ items.length }} 项，每个冲突项都需选择后才能确定
            </span>
            <div class="conflict-toolbar-actions">
              <a-button size="small" :disabled="resolving || !items.length" @click="selectAll('local')">
                全部使用本地
              </a-button>
              <a-button size="small" :disabled="resolving || !items.length" @click="selectAll('remote')">
                全部使用远端
              </a-button>
            </div>
          </div>

          <div v-if="resolveError" class="sync-settings-error conflict-resolve-error">
            {{ resolveError }}
          </div>

          <div class="conflict-groups">
            <section v-for="group in groups" :key="group.name" class="conflict-group">
              <h2 class="conflict-group-title">
                {{ group.name }} <span>{{ group.items.length }}</span>
              </h2>
              <div class="conflict-items">
                <article
                  v-for="item in group.items"
                  :key="item.key"
                  class="conflict-item"
                  :class="{ 'is-resolved': Boolean(choices[item.key]) }"
                >
                  <div class="conflict-item-head">
                    <span class="conflict-item-label">{{ item.label }}</span>
                    <span
                      class="conflict-item-state"
                      :class="choices[item.key] ? `is-${choices[item.key]}` : 'is-pending'"
                    >
                      {{
                        choices[item.key] === 'local'
                          ? '已选本地'
                          : choices[item.key] === 'remote'
                            ? '已选远端'
                            : '待选择'
                      }}
                    </span>
                  </div>
                  <div class="conflict-options">
                    <button
                      type="button"
                      class="conflict-option"
                      :class="{ 'is-selected': choices[item.key] === 'local' }"
                      :disabled="resolving"
                      @click="choose(item, 'local')"
                    >
                      <span class="conflict-option-head">
                        <span class="conflict-radio" aria-hidden="true"></span>
                        <span>使用本地版本</span>
                        <em v-if="!item.localExists">（本地不存在）</em>
                      </span>
                      <span class="conflict-option-value">{{ item.localText }}</span>
                    </button>
                    <button
                      type="button"
                      class="conflict-option"
                      :class="{ 'is-selected': choices[item.key] === 'remote' }"
                      :disabled="resolving"
                      @click="choose(item, 'remote')"
                    >
                      <span class="conflict-option-head">
                        <span class="conflict-radio" aria-hidden="true"></span>
                        <span>使用远端版本</span>
                        <em v-if="!item.remoteExists">（远端不存在）</em>
                      </span>
                      <span class="conflict-option-value">{{ item.remoteText }}</span>
                    </button>
                  </div>
                </article>
              </div>
            </section>
          </div>

          <div class="conflict-page-actions">
            <a-button :disabled="resolving" @click="backToProject">取消</a-button>
            <a-button
              type="primary"
              :loading="resolving"
              :disabled="!allChosen"
              @click="confirmCustom"
            >
              确定并同步到 Git
            </a-button>
          </div>
        </template>
      </div>
    </main>

    <GlobalSyncLoading
      :open="resolving"
      title="正在解决冲突"
      message="正在合并所选版本并同步到 Git 仓库，请稍候…"
    />
  </div>
</template>
