<script setup>
import { ref } from 'vue';
import { PoweroffOutlined } from '@ant-design/icons-vue';
import { apiJson, errorMessage } from '../api';
import { toastError, toastSuccess } from '../toast';

const confirmOpen = ref(false);
const closing = ref(false);
const closed = ref(false);
const error = ref('');

function openConfirm() {
  if (closed.value) return;
  error.value = '';
  confirmOpen.value = true;
}

function cancel() {
  if (closing.value) return;
  confirmOpen.value = false;
}

async function confirmClose() {
  if (closing.value) return;
  closing.value = true;
  error.value = '';
  try {
    await apiJson('POST', '/api/shutdown', {});
    confirmOpen.value = false;
    closed.value = true;
    toastSuccess('dbManer 已关闭');
  } catch (err) {
    error.value = errorMessage(err, '关闭程序失败，请稍后重试。');
  } finally {
    closing.value = false;
  }
}
</script>

<template>
  <a-button
    class="app-close-btn"
    :class="{ 'is-closed': closed }"
    :aria-label="closed ? '程序已关闭' : '关闭程序'"
    :title="closed ? '程序已关闭' : '关闭程序'"
    :disabled="closed"
    @click="openConfirm"
  >
    <template #icon><PoweroffOutlined /></template>
  </a-button>

  <a-modal
    v-model:open="confirmOpen"
    :title="null"
    :footer="null"
    :width="440"
    centered
    :mask-closable="!closing"
    :closable="!closing"
  >
    <div class="close-app-modal">
      <h2 class="dbmaner-modal-title">关闭 dbManer</h2>
      <p class="dbmaner-modal-desc">
        确定要关闭 dbManer 程序吗？关闭后本地服务会停止，当前页面将无法继续使用，需要重新启动程序才能再次访问。
      </p>
      <div v-if="error" class="sync-settings-error">{{ error }}</div>
      <div class="sync-settings-actions">
        <a-button :disabled="closing" @click="cancel">取消</a-button>
        <a-button type="primary" danger :loading="closing" @click="confirmClose">确认关闭</a-button>
      </div>
    </div>
  </a-modal>

  <Teleport to="body">
    <div v-if="closed" class="app-closed-overlay" role="alert" aria-live="assertive">
      <div class="app-closed-card">
        <h2>dbManer 已关闭</h2>
        <p>本地服务已停止，现在可以安全关闭此浏览器标签页。如需再次使用，请重新启动 dbManer 程序。</p>
      </div>
    </div>
  </Teleport>
</template>
