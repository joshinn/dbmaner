<script setup>
import { ICONS } from '../icons';
import { formatCount, pad2 } from '../utils';

defineProps({
  items: { type: Array, required: true },
});
</script>

<template>
  <div class="stat-grid">
    <div v-for="(item, index) in items" :key="item.label" class="stat-card">
      <div class="stat-top">
        <span class="stat-icon"><component :is="ICONS[item.icon] || ICONS.info" /></span>
        <span class="stat-index">{{ pad2(index + 1) }}</span>
      </div>
      <div class="stat-value">{{ formatCount(item.value) }}</div>
      <div class="stat-label">{{ item.label }}</div>
    </div>
  </div>
</template>
