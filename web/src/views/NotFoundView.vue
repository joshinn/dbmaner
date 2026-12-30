<script setup>
import { onMounted } from 'vue';
import { useRouter } from 'vue-router';
import { AlertOutlined } from '@ant-design/icons-vue';
import AppHeader from '../components/AppHeader.vue';

const router = useRouter();
onMounted(() => {
  document.title = '页面未找到 · dbManer';
});
</script>

<template>
  <div class="simple-shell">
    <AppHeader mode="simple" extra-crumb="页面未找到" />
    <main id="main-content" class="state-page">
      <div class="state-card">
        <div class="state-icon tone-warning"><AlertOutlined /></div>
        <h1>页面不存在</h1>
        <p>你访问的地址不存在，或者已经被移动。</p>
        <div class="state-actions">
          <a-button type="primary" @click="router.push('/')">返回项目库</a-button>
        </div>
      </div>
    </main>
  </div>
</template>
