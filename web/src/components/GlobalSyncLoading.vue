<script setup>
defineProps({
  open: { type: Boolean, default: false },
  title: { type: String, default: '正在同步' },
  message: { type: String, default: '正在拉取 Git 仓库并与本地项目对比，请稍候…' },
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="global-sync-loading"
      role="alertdialog"
      aria-modal="true"
      aria-live="assertive"
      aria-busy="true"
      :aria-label="title"
    >
      <div class="global-sync-loading-card">
        <span class="global-sync-spinner" aria-hidden="true"></span>
        <div class="global-sync-loading-text">
          <strong>{{ title }}</strong>
          <span>{{ message }}</span>
        </div>
      </div>
    </div>
  </Teleport>
</template>
