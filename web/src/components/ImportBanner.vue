<script setup>
import { computed } from 'vue';
import { CheckCircleOutlined, ExclamationCircleOutlined, CloseOutlined, LoadingOutlined } from '@ant-design/icons-vue';
import { dismissImport, store } from '../store';

const job = computed(() => store.importJob);
const percent = computed(() =>
  job.value ? Math.round((job.value.done / Math.max(1, job.value.total)) * 100) : 0
);
const step = computed(() =>
  job.value ? Math.min(job.value.done + 1, job.value.total) : 0
);
const summary = computed(() => {
  if (!job.value) return '';
  const parts = [`新增 ${job.value.imported} 个项目`];
  if (job.value.duplicates > 0) parts.push(`跳过 ${job.value.duplicates} 个重复文件`);
  if (job.value.errors.length > 0) parts.push(`${job.value.errors.length} 个文件导入失败`);
  return parts.join('，');
});
</script>

<template>
  <div v-if="job && job.active" class="import-banner is-active" role="status">
    <LoadingOutlined spin class="import-banner-icon" />
    <div class="import-banner-text">
      <strong>正在导入 {{ step }} / {{ job.total }}</strong>
      <span>{{ job.currentName }}</span>
      <div class="import-progress"><span :style="{ width: `${percent}%` }"></span></div>
    </div>
  </div>
  <div
    v-else-if="job && job.finished"
    class="import-banner"
    :class="job.errors.length ? 'is-warn' : 'is-success'"
    role="status"
  >
    <span class="import-banner-icon">
      <ExclamationCircleOutlined v-if="job.errors.length" />
      <CheckCircleOutlined v-else />
    </span>
    <div class="import-banner-text">
      <strong>导入完成 · {{ summary }}</strong>
      <ul v-if="job.errors.length" class="import-errors">
        <li v-for="(item, index) in job.errors" :key="index">
          <code>{{ item.file }}</code>：{{ item.message }}
        </li>
      </ul>
      <span v-else>项目已保存到本地项目库，可在下方列表中查看。</span>
    </div>
    <a-button type="text" size="small" title="关闭导入结果" aria-label="关闭导入结果" @click="dismissImport">
      <template #icon><CloseOutlined /></template>
    </a-button>
  </div>
</template>
