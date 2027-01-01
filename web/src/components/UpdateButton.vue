<script setup>
import { computed, onMounted, ref } from 'vue';
import { apiGet, errorMessage } from '../api';
import { toastError, toastSuccess } from '../toast';
import {
  compareVersions,
  detectTarget,
  normalizeVersion,
  pickReleaseAsset,
  platformLabel,
  shouldCheckForUpdate,
  UPDATE_STATE_KEY,
} from '../update';

const DEFAULT_REPOSITORY = 'joshinn/dbmaner';

const version = ref('');
const repository = ref(DEFAULT_REPOSITORY);
const checking = ref(false);
const hasUpdate = ref(false);
const checkedAt = ref(0);
const updateOpen = ref(false);
const updateRelease = ref(null);
const target = ref({ os: 'windows', arch: 'x86_64' });
const asset = ref(null);

const latestVersion = computed(() =>
  updateRelease.value ? normalizeVersion(updateRelease.value.tag_name) : ''
);
const targetText = computed(() => platformLabel(target.value.os, target.value.arch));
const publishedText = computed(() => {
  const raw = updateRelease.value?.published_at;
  if (!raw) return '';
  const date = new Date(raw);
  return Number.isNaN(date.getTime()) ? '' : date.toLocaleDateString('zh-CN');
});
const releaseNotes = computed(() => {
  const body = String(updateRelease.value?.body || '').trim();
  if (!body) return '';
  return body.length > 4000 ? `${body.slice(0, 4000)}…` : body;
});
const buttonTitle = computed(() =>
  hasUpdate.value
    ? `发现新版本 v${latestVersion.value}，点击查看并下载`
    : `当前版本 v${version.value}，点击检查更新`
);

function isValidRelease(release) {
  return Boolean(release?.tag_name && Array.isArray(release.assets));
}

function readUpdateState() {
  try {
    const raw = window.localStorage.getItem(UPDATE_STATE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? parsed : null;
  } catch {
    return null;
  }
}

function writeUpdateState(release) {
  checkedAt.value = Date.now();
  try {
    window.localStorage.setItem(
      UPDATE_STATE_KEY,
      JSON.stringify({ checkedAt: checkedAt.value, release })
    );
  } catch {
    // Ignore storage failures (private mode / disabled storage).
  }
}

onMounted(async () => {
  try {
    const meta = await apiGet('/api/meta');
    version.value = normalizeVersion(meta.version);
    if (typeof meta.repository === 'string' && meta.repository.trim()) {
      repository.value = meta.repository.trim();
    }
  } catch {
    // Keep the button hidden when metadata is unavailable.
    return;
  }

  const cached = readUpdateState();
  const at = Number(cached?.checkedAt);
  if (Number.isFinite(at) && at > 0) checkedAt.value = at;
  const cachedRelease = isValidRelease(cached?.release) ? cached.release : null;
  updateRelease.value = cachedRelease;
  hasUpdate.value = Boolean(
    cachedRelease && compareVersions(cachedRelease.tag_name, version.value) > 0
  );

  // Every visit to the home page triggers a silent check, throttled to 1 hour.
  autoCheck();
});

async function fetchLatestRelease(repo) {
  let response;
  try {
    response = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, {
      headers: { Accept: 'application/vnd.github+json' },
    });
  } catch {
    throw new Error('无法连接 GitHub，请检查网络后重试。');
  }
  if (response.status === 404) return null;
  if (!response.ok) {
    if (response.status === 403 || response.status === 429) {
      throw new Error('GitHub 接口访问受限（可能触发限流），请稍后重试。');
    }
    throw new Error(`GitHub 返回 HTTP ${response.status}`);
  }
  return response.json();
}

async function autoCheck() {
  if (!version.value || checking.value || !shouldCheckForUpdate(checkedAt.value)) return;
  // Record the attempt before fetching so failures still honor the 1-hour interval.
  writeUpdateState(hasUpdate.value ? updateRelease.value : null);
  try {
    const release = await fetchLatestRelease(repository.value);
    if (checking.value) return; // A manual check is in flight; don't overwrite its result.
    const newer = Boolean(release?.tag_name && compareVersions(release.tag_name, version.value) > 0);
    hasUpdate.value = newer;
    updateRelease.value = newer ? release : null;
    writeUpdateState(newer ? release : null);
  } catch {
    // Silent auto-check: keep the cached red-dot state and don't show an error toast.
  }
}

async function checkForUpdate() {
  if (checking.value || !version.value) return;
  checking.value = true;
  try {
    const release = await fetchLatestRelease(repository.value);
    const newer = Boolean(release?.tag_name && compareVersions(release.tag_name, version.value) > 0);
    hasUpdate.value = newer;
    updateRelease.value = newer ? release : null;
    writeUpdateState(newer ? release : null);
    if (!newer) {
      asset.value = null;
      toastSuccess(`当前已是最新版本 v${version.value}`);
      return;
    }
    target.value = await detectTarget();
    asset.value = pickReleaseAsset(release.assets, target.value.os, target.value.arch);
    updateOpen.value = true;
  } catch (error) {
    toastError(errorMessage(error, '检查更新失败，请稍后重试。'));
  } finally {
    checking.value = false;
  }
}

function openReleasePage() {
  const url = updateRelease.value?.html_url;
  if (!url) return;
  window.open(url, '_blank', 'noopener,noreferrer');
}

function confirmDownload() {
  const url = asset.value?.browser_download_url;
  if (!url) return;
  const link = document.createElement('a');
  link.href = url;
  link.target = '_blank';
  link.rel = 'noopener noreferrer';
  link.download = asset.value.name || '';
  document.body.appendChild(link);
  link.click();
  link.remove();
  updateOpen.value = false;
  toastSuccess(`已开始下载 ${asset.value.name}`);
}
</script>

<template>
  <a-button
    v-if="version"
    class="version-btn"
    :class="{ 'has-update': hasUpdate }"
    :loading="checking"
    :aria-label="buttonTitle"
    :title="buttonTitle"
    @click="checkForUpdate"
  >
    v{{ version }}
    <span v-if="hasUpdate" class="version-update-dot" aria-hidden="true"></span>
  </a-button>

  <a-modal v-model:open="updateOpen" :title="null" :footer="null" :width="580" centered>
    <div v-if="updateRelease" class="update-modal">
      <h2 class="dbmaner-modal-title">发现新版本 v{{ latestVersion }}</h2>
      <p class="dbmaner-modal-desc">
        当前版本 v{{ version }}，GitHub 上最新版本为 v{{ latestVersion }}<template v-if="publishedText">（发布于 {{ publishedText }}）</template>。
      </p>
      <div v-if="releaseNotes" class="update-notes">{{ releaseNotes }}</div>
      <div class="update-target">
        <template v-if="asset">
          <span class="update-target-label">将为您下载</span>
          <strong class="update-target-name">{{ asset.name }}</strong>
          <span class="update-target-platform">{{ targetText }}</span>
        </template>
        <template v-else>
          <span class="update-target-label">
            未找到适用于 {{ targetText }} 的安装包，可到 GitHub 发布页手动选择对应平台。
          </span>
        </template>
      </div>
      <div class="sync-settings-actions update-actions">
        <button type="button" class="update-link" @click="openReleasePage">查看发布页</button>
        <a-button @click="updateOpen = false">稍后</a-button>
        <a-button v-if="asset" type="primary" @click="confirmDownload">确认下载</a-button>
        <a-button v-else type="primary" @click="openReleasePage">前往发布页</a-button>
      </div>
    </div>
  </a-modal>
</template>
