<script setup>
import { DatabaseOutlined, ArrowLeftOutlined, AppstoreOutlined } from '@ant-design/icons-vue';
import { dbUrl, projectUrl } from '../utils';
import UpdateButton from './UpdateButton.vue';
import AppSettingsButton from './AppSettingsButton.vue';
import CloseAppButton from './CloseAppButton.vue';

const props = defineProps({
  mode: { type: String, default: 'site' }, // site | simple | detail
  projectCount: { type: Number, default: null },
  project: { type: Object, default: null },
  db: { type: Object, default: null },
  table: { type: Object, default: null },
  extraCrumb: { type: String, default: '' },
});

</script>

<template>
  <header v-if="mode === 'site'" class="site-header">
    <div class="container header-inner">
      <router-link class="brand" to="/" aria-label="dbManer 项目库">
        <span class="brand-mark"><DatabaseOutlined /></span>
        <span class="brand-copy">
          <span class="brand-name">dbManer</span>
          <span class="brand-sub">数据库结构浏览器</span>
        </span>
      </router-link>
      <div class="header-meta">
        <CloseAppButton />
        <span class="status-dot" aria-hidden="true"></span>
        <span>本地项目库</span>
        <span v-if="projectCount !== null" class="header-count" :title="`本地已保存 ${projectCount} 个项目`">
          {{ projectCount }} 个项目
        </span>
        <UpdateButton />
        <AppSettingsButton />
      </div>
    </div>
  </header>

  <header v-else class="topbar">
    <div class="topbar-inner">
      <router-link class="brand" to="/" aria-label="dbManer 项目库">
        <span class="brand-mark"><DatabaseOutlined /></span>
        <span class="brand-copy">
          <span class="brand-name">dbManer</span>
          <span class="brand-sub">数据库结构浏览器</span>
        </span>
      </router-link>
      <span class="topbar-divider" aria-hidden="true"></span>
      <a-breadcrumb class="topbar-breadcrumb" aria-label="面包屑导航">
        <a-breadcrumb-item>
          <router-link to="/" title="项目库"><AppstoreOutlined /><span class="crumb-home-label">项目</span></router-link>
        </a-breadcrumb-item>
        <a-breadcrumb-item v-if="mode === 'simple'">
          <span class="crumb-current">{{ extraCrumb }}</span>
        </a-breadcrumb-item>
        <template v-else-if="project">
          <a-breadcrumb-item>
            <router-link :to="projectUrl(project.id)" :title="`项目：${project.name}`">
              {{ project.name }}
            </router-link>
          </a-breadcrumb-item>
          <a-breadcrumb-item v-if="db">
            <router-link v-if="table || extraCrumb" :to="dbUrl(project.id, db.id)">{{ db.name }}</router-link>
            <span v-else class="crumb-current">{{ db.name }}</span>
          </a-breadcrumb-item>
          <a-breadcrumb-item v-if="table">
            <span class="crumb-current">{{ table.key }}</span>
          </a-breadcrumb-item>
          <a-breadcrumb-item v-else-if="extraCrumb">
            <span class="crumb-current">{{ extraCrumb }}</span>
          </a-breadcrumb-item>
        </template>
      </a-breadcrumb>
      <div class="topbar-actions">
        <a-button
          size="small"
          @click="$router.push(project && db ? projectUrl(project.id) : '/')"
        >
          <template #icon><ArrowLeftOutlined /></template>
          {{ project && db ? '返回项目' : '项目库' }}
        </a-button>
      </div>
    </div>
  </header>
</template>
