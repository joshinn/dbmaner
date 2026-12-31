<script setup>
import { ref } from 'vue';
import { SettingOutlined } from '@ant-design/icons-vue';
import SyncSettingsModal from './SyncSettingsModal.vue';

defineProps({
  /** global：首页；project：项目概览页（带全局 / 自定义单选）。 */
  target: { type: String, default: 'global' },
  projectId: { type: String, default: '' },
  /** 当前项目同步请求进行中时禁用同步按钮并显示进度文案。 */
  busy: { type: Boolean, default: false },
});
const emit = defineEmits(['sync']);

const settingsOpen = ref(false);
</script>

<template>
  <div class="sync-split" role="group" aria-label="同步与设置">
    <button
      type="button"
      class="sync-split-btn sync-split-main"
      :disabled="busy"
      @click="emit('sync')"
    >
      {{ busy ? '同步中…' : '同步' }}
    </button>
    <span class="sync-split-divider" aria-hidden="true"></span>
    <button
      type="button"
      class="sync-split-btn sync-split-icon"
      aria-label="同步设置"
      title="同步设置"
      @click="settingsOpen = true"
    >
      <SettingOutlined />
    </button>
    <SyncSettingsModal
      v-model:open="settingsOpen"
      :target="target"
      :project-id="projectId"
    />
  </div>
</template>
