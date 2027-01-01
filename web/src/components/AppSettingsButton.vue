<script setup>
import { ref, watch } from 'vue';
import { SettingOutlined } from '@ant-design/icons-vue';
import { apiGet, apiJson, errorMessage } from '../api';
import { toastSuccess } from '../toast';

const open = ref(false);
const currentPort = ref(null);
const portInput = ref('');
const saving = ref(false);
const error = ref('');
const restarting = ref(false);
const restarted = ref(false);
const restartPort = ref(null);

async function loadSettings() {
  error.value = '';
  try {
    const meta = await apiGet('/api/meta');
    currentPort.value = Number(meta.port) || 3860;
    portInput.value = String(currentPort.value);
  } catch (err) {
    error.value = errorMessage(err, '读取软件设置失败。');
  }
}

watch(open, (value) => {
  if (value) loadSettings();
});

function openSettings() {
  error.value = '';
  open.value = true;
}

async function waitAndSwitch(port) {
  const probeUrl = `http://127.0.0.1:${port}/api/health`;
  const deadline = Date.now() + 15000;
  while (Date.now() < deadline) {
    try {
      // no-cors avoids needing CORS headers just to detect that the new port is up.
      const response = await fetch(probeUrl, { mode: 'no-cors', cache: 'no-store' });
      if (response) {
        const target = `${window.location.protocol}//${window.location.hostname}:${port}/`;
        window.location.replace(target);
        return;
      }
    } catch {
      // The replacement process has not started listening yet.
    }
    await new Promise((resolve) => setTimeout(resolve, 300));
  }
  restarted.value = true;
}

async function save() {
  if (saving.value || restarting.value) return;
  const raw = String(portInput.value || '').trim();
  const port = Number(raw);
  if (!/^\d+$/.test(raw) || port < 1 || port > 65535) {
    error.value = '请输入 1-65535 之间的整数端口号。';
    return;
  }
  if (port === currentPort.value) {
    open.value = false;
    return;
  }
  saving.value = true;
  error.value = '';
  try {
    const result = await apiJson('PUT', '/api/settings/port', { port });
    open.value = false;
    if (!result.restarting) return;
    restartPort.value = port;
    restarting.value = true;
    toastSuccess('端口已修改，正在重启 dbManer…');
    await waitAndSwitch(port);
  } catch (err) {
    error.value = errorMessage(err, '修改端口失败，请稍后重试。');
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <a-button
    class="version-btn app-settings-btn"
    aria-label="软件设置"
    title="软件设置"
    @click="openSettings"
  >
    <template #icon><SettingOutlined /></template>
  </a-button>

  <a-modal
    :open="open"
    :title="null"
    :footer="null"
    :width="480"
    :destroy-on-close="true"
    :mask-closable="!saving"
    :closable="!saving"
    centered
    @cancel="open = false"
  >
    <div class="sync-settings-modal">
      <h2 class="dbmaner-modal-title">软件设置</h2>
      <p class="dbmaner-modal-desc">配置 dbManer 本地服务的监听端口。</p>
      <a-form layout="vertical" @submit.prevent="save">
        <a-form-item label="软件端口" required>
          <a-input
            v-model:value="portInput"
            placeholder="3860"
            :disabled="saving"
            aria-label="软件端口"
            @input="error = ''"
            @keydown.enter.prevent="save"
          />
          <div class="sync-settings-hint">
            修改完端口后，软件会自动重启，并重新用新端口打开软件。
          </div>
          <div v-if="error" class="sync-settings-error">{{ error }}</div>
        </a-form-item>
        <div class="sync-settings-actions">
          <a-button :disabled="saving" @click="open = false">取消</a-button>
          <a-button type="primary" :loading="saving" @click="save">保存并重启</a-button>
        </div>
      </a-form>
    </div>
  </a-modal>

  <Teleport to="body">
    <div v-if="restarting" class="app-restart-overlay" role="alert" aria-live="assertive">
      <div class="app-restart-card">
        <div class="app-restart-spinner" aria-hidden="true"></div>
        <h2>正在重启 dbManer</h2>
        <p v-if="!restarted">
          端口已修改为 {{ restartPort }}，稍后会自动切换到新地址…
        </p>
        <p v-else>
          新端口服务可能已启动，请手动访问
          <a :href="`http://127.0.0.1:${restartPort}/`">http://127.0.0.1:{{ restartPort }}/</a>
        </p>
      </div>
    </div>
  </Teleport>
</template>
