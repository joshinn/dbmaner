<script setup>
import { computed, ref, watch } from 'vue';
import { apiGet, apiJson, errorMessage } from '../api';
import { toastSuccess } from '../toast';

const props = defineProps({
  open: { type: Boolean, default: false },
  /** global：首页全局设置；project：项目概览页（全局 / 自定义 单选）。 */
  target: { type: String, default: 'global' },
  projectId: { type: String, default: '' },
});
const emit = defineEmits(['update:open', 'saved']);

const globalRepo = ref('');
const mode = ref('global');
const customRepo = ref('');
const error = ref('');
const loading = ref(false);
const saving = ref(false);

const isProject = computed(() => props.target === 'project');
const repoDisabled = computed(() => isProject.value && mode.value === 'global');
const repo = computed({
  get() {
    if (isProject.value && mode.value === 'custom') return customRepo.value;
    return globalRepo.value;
  },
  set(value) {
    if (isProject.value && mode.value === 'custom') customRepo.value = value;
    else globalRepo.value = value;
  },
});

async function loadSettings() {
  loading.value = true;
  error.value = '';
  try {
    const data = await apiGet('/api/sync/settings');
    globalRepo.value = typeof data.globalRepo === 'string' ? data.globalRepo : '';
    const saved = isProject.value ? data.projects?.[props.projectId] : null;
    if (isProject.value) {
      mode.value = saved?.mode === 'custom' ? 'custom' : 'global';
      customRepo.value =
        mode.value === 'custom' && typeof saved?.repo === 'string' ? saved.repo : '';
    } else {
      mode.value = 'global';
      customRepo.value = '';
    }
  } catch (err) {
    error.value = errorMessage(err, '读取同步设置失败。');
  } finally {
    loading.value = false;
  }
}

watch(
  () => props.open,
  (open) => {
    if (open) loadSettings();
  },
  { immediate: true }
);

watch(mode, () => {
  error.value = '';
});

async function save() {
  if (saving.value || loading.value) return;
  const value = repo.value.trim();
  if (!repoDisabled.value && !value) {
    error.value = '请输入 Git 仓库地址。';
    return;
  }
  saving.value = true;
  error.value = '';
  try {
    const payload = isProject.value
      ? {
          target: 'project',
          projectId: props.projectId,
          mode: mode.value,
          repo: mode.value === 'custom' ? value : '',
        }
      : { target: 'global', repo: value };
    await apiJson('PUT', '/api/sync/settings', payload);
    emit('update:open', false);
    emit('saved', { target: props.target, mode: mode.value, repo: value });
    toastSuccess('同步设置已保存');
  } catch (err) {
    error.value = errorMessage(err, '保存同步设置失败。');
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <a-modal
    :open="open"
    :title="null"
    :footer="null"
    :width="520"
    :destroy-on-close="true"
    :mask-closable="!saving"
    :closable="!saving"
    centered
    @cancel="emit('update:open', false)"
  >
    <div class="sync-settings-modal">
      <h2 class="dbmaner-modal-title">同步设置</h2>
      <p class="dbmaner-modal-desc">
        {{
          isProject
            ? '配置当前项目的同步方式：选择「全局」时沿用首页填写的 Git 仓库地址；选择「自定义」时可为此项目单独指定仓库。'
            : '配置多用户数据同步使用的 Git 仓库。保存后，同步时会读取此处填写的仓库地址。'
        }}
      </p>
      <a-form layout="vertical" @submit.prevent="save">
        <a-form-item v-if="isProject" label="仓库范围" required>
          <a-radio-group v-model:value="mode" class="sync-settings-mode" :disabled="loading || saving">
            <a-radio-button value="global">全局</a-radio-button>
            <a-radio-button value="custom">自定义</a-radio-button>
          </a-radio-group>
        </a-form-item>
        <a-form-item label="Git 仓库地址" required>
          <a-input
            v-model:value="repo"
            :disabled="repoDisabled || loading || saving"
            :placeholder="
              repoDisabled
                ? loading
                  ? '正在读取全局仓库地址…'
                  : '未设置（请在首页的同步设置中填写）'
                : 'https://github.com/org/dbmaner-data.git'
            "
            :aria-label="'Git 仓库地址'"
            @input="error = ''"
            @keydown.enter.prevent="save"
          />
          <div class="sync-settings-hint">
            {{
              repoDisabled
                ? '当前使用全局设置，如需修改请前往首页的同步设置。'
                : '支持 HTTPS 或 SSH 地址（如 git@github.com:org/dbmaner-data.git）：HTTPS 需配置访问令牌，SSH 需本机已配置对应 SSH key。'
            }}
          </div>
          <div v-if="error" class="sync-settings-error">{{ error }}</div>
        </a-form-item>
        <div class="sync-settings-actions">
          <a-button :disabled="saving" @click="emit('update:open', false)">取消</a-button>
          <a-button type="primary" :loading="saving" :disabled="loading" @click="save">保存</a-button>
        </div>
      </a-form>
    </div>
  </a-modal>
</template>
