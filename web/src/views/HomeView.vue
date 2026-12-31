<script setup>
import { computed, onMounted, ref } from 'vue';
import {
  ArrowRightOutlined,
  ContainerOutlined,
  ClockCircleOutlined,
  CloudUploadOutlined,
  ColumnWidthOutlined,
  DatabaseOutlined,
  DeleteOutlined,
  FileTextOutlined,
  FolderOutlined,
  PlusOutlined,
  ReloadOutlined,
  TableOutlined,
  AlertOutlined,
} from '@ant-design/icons-vue';
import AppHeader from '../components/AppHeader.vue';
import ImportBanner from '../components/ImportBanner.vue';
import SyncControls from '../components/SyncControls.vue';
import {
  importFiles,
  loadHome,
  openDeleteProjectModal,
  openProjectFormModal,
  store,
} from '../store';
import { dbUrl, formatCount, formatTimestamp, projectUrl } from '../utils';

const fileInput = ref(null);
const projects = computed(() => store.home.projects || []);
const importing = computed(() => Boolean(store.importJob?.active));
const totalDatabases = computed(() =>
  projects.value.reduce((sum, p) => sum + Number(p.databaseCount || 0), 0)
);
const totalTables = computed(() =>
  projects.value.reduce((sum, p) => sum + Number(p.tableCount || 0), 0)
);

onMounted(() => {
  if (store.home.status === 'idle') loadHome();
});

function triggerImport() {
  if (importing.value) return;
  fileInput.value?.click();
}

function onFilesChange(event) {
  const files = Array.from(event.target.files || []);
  event.target.value = '';
  if (files.length) importFiles(files);
}

// 同步入口：目前先刷新本地项目库，接入 Git 同步后改为调用同步接口。
function handleSync() {
  loadHome();
}
</script>

<template>
  <div class="home-shell">
    <AppHeader mode="site" :project-count="store.home.status === 'ready' ? projects.length : null" />
    <main id="main-content" class="home-page">
      <section class="container home-head">
        <div class="home-head-copy">
          <div class="eyebrow eyebrow-tight">
            <span class="eyebrow-line" aria-hidden="true"></span>
            <span>Project Library</span>
            <span class="eyebrow-sep">/</span>
            <span class="eyebrow-cn">项目库</span>
          </div>
          <h1>选择一个项目，查看数据库结构。</h1>
          <p class="home-lead">
            导入 JSON 模型文件，每个文件保存为一个独立项目。支持一次导入多个文件，所有项目仅保存在本机。
          </p>
        </div>
        <div class="home-head-actions">
          <a-button @click="openProjectFormModal">
            <template #icon><PlusOutlined /></template>
            新建项目
          </a-button>
          <a-button :loading="importing" @click="triggerImport">
            <template #icon><CloudUploadOutlined v-if="!importing" /></template>
            {{ importing ? '正在导入…' : '导入 JSON' }}
          </a-button>
          <SyncControls target="global" @sync="handleSync" />
          <input
            ref="fileInput"
            type="file"
            accept=".json,application/json"
            multiple
            hidden
            @change="onFilesChange"
          />
        </div>
      </section>

      <section class="container project-section" aria-labelledby="projects-title">
        <div class="section-head section-head--compact">
          <div>
            <span class="section-kicker">PROJECTS</span>
            <h2 id="projects-title">
              我的项目 <span class="count-badge">{{ projects.length }}</span>
            </h2>
          </div>
          <span class="section-note">
            {{
              projects.length
                ? `共 ${projects.length} 个项目 · ${formatCount(totalDatabases)} 个数据库 · ${formatCount(totalTables)} 张数据表`
                : '导入的 JSON 文件会保存在本机项目库'
            }}
          </span>
        </div>

        <ImportBanner />

        <a-skeleton v-if="store.home.status === 'loading' || store.home.status === 'idle'" active :rows="4" />

        <div v-else-if="store.home.status === 'error'" class="state-card">
          <div class="state-icon"><AlertOutlined /></div>
          <h1>项目库加载失败</h1>
          <p>{{ store.home.error || '无法读取本地项目库，请稍后重试。' }}</p>
          <div class="state-actions">
            <a-button type="primary" @click="loadHome">
              <template #icon><ReloadOutlined /></template>
              重新加载
            </a-button>
          </div>
        </div>

        <div v-else-if="projects.length" class="project-grid">
          <article v-for="project in projects" :key="project.id" class="project-card">
            <div class="project-card-head">
              <router-link class="project-card-title-link" :to="projectUrl(project.id)">
                <span class="project-icon"><ContainerOutlined /></span>
                <span class="project-title">
                  <span class="project-name">{{ project.name }}</span>
                  <span class="project-desc">{{ project.description || '暂无项目描述' }}</span>
                </span>
              </router-link>
              <a-tooltip title="移除项目">
                <a-button
                  type="text"
                  danger
                  :aria-label="`移除项目 ${project.name}`"
                  @click="openDeleteProjectModal(project.id, project.name)"
                >
                  <template #icon><DeleteOutlined /></template>
                </a-button>
              </a-tooltip>
            </div>

            <div class="project-card-metrics">
              <span><DatabaseOutlined /><strong>{{ formatCount(project.databaseCount) }}</strong> 个数据库</span>
              <span><TableOutlined /><strong>{{ formatCount(project.tableCount) }}</strong> 张表</span>
              <span><ColumnWidthOutlined /><strong>{{ formatCount(project.fieldCount) }}</strong> 个字段</span>
              <span><FolderOutlined /><strong>{{ formatCount(project.groupCount) }}</strong> 个分组</span>
            </div>

            <div class="project-db-links">
              <template v-if="project.databases?.length">
                <router-link
                  v-for="db in project.databases.slice(0, 3)"
                  :key="db.id"
                  class="project-db-chip"
                  :class="`engine--${db.engineKey || 'generic'}`"
                  :to="dbUrl(project.id, db.id)"
                  :title="`直接进入数据库 ${db.name}`"
                >
                  <span class="engine-dot" aria-hidden="true"></span>
                  <span class="pdb-name">{{ db.name }}</span>
                  <span class="pdb-engine">{{ db.engine }}</span>
                  <span class="pdb-count">{{ formatCount(db.tableCount) }} 表</span>
                  <ArrowRightOutlined />
                </router-link>
                <span v-if="project.databases.length > 3" class="project-db-more">
                  +{{ project.databases.length - 3 }} 个数据库
                </span>
              </template>
              <span v-else class="project-db-empty">暂无数据库</span>
            </div>

            <div class="project-card-foot">
              <span class="project-file" :title="`数据源：${project.sourceFile}`">
                <FileTextOutlined /><span>{{ project.sourceFile }}</span>
              </span>
              <div class="project-card-foot-row">
                <span class="project-imported" title="导入时间">
                  <ClockCircleOutlined />{{ formatTimestamp(project.importedAt) }}
                </span>
                <router-link class="project-open" :to="projectUrl(project.id)">
                  查看项目 <ArrowRightOutlined />
                </router-link>
              </div>
            </div>
          </article>
        </div>

        <div v-else class="home-empty">
          <div class="home-empty-icon"><CloudUploadOutlined /></div>
          <h3>还没有导入任何项目</h3>
          <p>
            点击「导入 JSON」选择一个或多个模型文件。每个文件会作为一个独立项目保存在本机，之后可以随时切换查看。
          </p>
          <a-button type="primary" size="large" :disabled="importing" @click="triggerImport">
            <template #icon><CloudUploadOutlined /></template>
            选择 JSON 文件
          </a-button>
          <div class="home-empty-hint">支持一次选择多个文件 · 单个文件最大 32 MB · 数据仅保存在本机</div>
        </div>
      </section>

      <footer class="container home-footer">
        <span>dbManer · 本地运行，导入的项目仅保存在本机</span>
        <span>支持导入多个 JSON 项目</span>
      </footer>
    </main>
  </div>
</template>
