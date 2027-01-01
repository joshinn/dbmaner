<script setup>
import { computed } from 'vue';
import { useRouter } from 'vue-router';
import {
  ArrowRightOutlined,
  DatabaseOutlined,
  EditOutlined,
  FileTextOutlined,
  FolderOutlined,
  InfoCircleOutlined,
  LockOutlined,
  NodeIndexOutlined,
  ClusterOutlined,
} from '@ant-design/icons-vue';
import ChangeHistoryButton from './ChangeHistoryButton.vue';
import StatCards from './StatCards.vue';
import { formatCount, formatTimestamp, tableUrl } from '../utils';

const props = defineProps({
  project: { type: Object, required: true },
  db: { type: Object, required: true },
});

const emit = defineEmits(['edit-info']);
const router = useRouter();
const isGeneric = computed(() => props.db.engineKey === 'generic');

const stats = computed(() => [
  { icon: 'table', value: props.db.tableCount, label: '数据表' },
  { icon: 'columns', value: props.db.fieldCount, label: '字段总数' },
  { icon: 'list', value: props.db.indexCount, label: '索引' },
  { icon: 'link', value: props.db.relationCount, label: '关联关系' },
]);

const overviewDescription = computed(() =>
  isGeneric.value
    ? '这是手动添加的逻辑数据库，展示当前项目的全部数据表结构，字段类型按模型定义展示。'
    : `从左侧目录选择一张数据表，查看它的字段定义、索引与关联关系。字段类型已按 ${props.db.engine} 引擎进行映射。`
);

const endpointText = computed(
  () => props.db.endpoint || (isGeneric.value ? '未绑定数据库连接' : '未配置连接地址')
);

function firstTableKey() {
  for (const group of props.db.groups || []) {
    if (group.tables?.length) return group.tables[0].key;
  }
  return null;
}
</script>

<template>
  <div class="overview" :class="`engine--${db.engineKey || 'generic'}`">
    <div class="page-kicker">
      <span>Database Overview</span><span class="sep">/</span><span class="kicker-cn">数据库概览</span>
    </div>
    <div class="overview-head">
      <div>
        <div class="overview-title-wrap">
          <span class="engine-mark"><DatabaseOutlined /></span>
          <div class="overview-title">
            <h1>{{ db.name }}</h1>
            <div v-if="db.database" class="overview-db-name" :title="db.database">{{ db.database }}</div>
            <div class="overview-sub">
              <span class="overview-endpoint-text" :title="endpointText">{{ endpointText }}</span>
              <span class="engine-pill"><span class="dot"></span>{{ db.engine }}</span>
            </div>
          </div>
        </div>
        <p class="overview-desc">{{ overviewDescription }}</p>
      </div>
      <div class="overview-actions">
        <ChangeHistoryButton
          target="database"
          :project-id="project.id"
          :db-id="db.id"
          :subject="db.name"
        />
        <a-button @click="emit('edit-info')">
          <template #icon><EditOutlined /></template>
          编辑数据库信息
        </a-button>
        <a-button
          v-if="firstTableKey()"
          type="primary"
          @click="router.push(tableUrl(project.id, db.id, firstTableKey()))"
        >
          浏览第一张表 <template #icon><ArrowRightOutlined /></template>
        </a-button>
      </div>
    </div>

    <StatCards :items="stats" />

    <div class="overview-grid">
      <section class="panel">
        <div class="panel-head">
          <h2 class="panel-title"><ClusterOutlined />{{ isGeneric ? '数据库信息' : '连接信息' }}</h2>
          <span class="panel-note">{{ isGeneric ? 'DATABASE' : 'CONNECTION' }}</span>
        </div>
        <div class="info-list">
          <div class="info-row">
            <span class="info-label">数据库引擎</span>
            <span class="info-value"><span class="engine-pill"><span class="dot"></span>{{ db.engine }}</span></span>
          </div>
          <div class="info-row"><span class="info-label">连接地址</span><span class="info-value mono">{{ db.endpoint || '—' }}</span></div>
          <div class="info-row"><span class="info-label">数据库名</span><span class="info-value mono">{{ db.database || '—' }}</span></div>
          <div class="info-row"><span class="info-label">JDBC 驱动</span><span class="info-value mono">{{ isGeneric ? '—' : db.driver || '未指定' }}</span></div>
        </div>
        <div class="conn-note">
          <InfoCircleOutlined v-if="isGeneric" />
          <LockOutlined v-else />
          <span>
            {{
              isGeneric
                ? '这是手动添加的逻辑数据库，仅用于组织结构视图，未绑定真实数据库连接。'
                : '用户名与密码只存在于服务端的模型解析过程中，不会写入页面，也不会通过接口发送到浏览器。'
            }}
          </span>
        </div>
      </section>

      <section class="panel">
        <div class="panel-head">
          <h2 class="panel-title"><FileTextOutlined />模型信息</h2>
          <span class="panel-note">MODEL</span>
        </div>
        <div class="info-list">
          <div class="info-row"><span class="info-label">项目名称</span><span class="info-value">{{ project.name }}</span></div>
          <div class="info-row"><span class="info-label">项目描述</span><span class="info-value">{{ project.description || '—' }}</span></div>
          <div class="info-row"><span class="info-label">导入时间</span><span class="info-value mono">{{ formatTimestamp(project.importedAt) }}</span></div>
        </div>
      </section>
    </div>

    <div class="overview-stack">
      <section class="panel">
        <div class="panel-head">
          <h2 class="panel-title"><FolderOutlined />业务分组</h2>
          <span class="panel-note">GROUPS · {{ db.groupCount }}</span>
        </div>
        <div v-if="db.groups?.length" class="groups-grid">
          <template v-for="group in db.groups" :key="group.id">
            <router-link
              v-if="group.tables?.length"
              class="group-card"
              :to="tableUrl(project.id, db.id, group.tables[0].key)"
              :aria-label="`浏览分组 ${group.name} 的第一张表`"
            >
              <div class="group-card-top">
                <span class="group-name"><span class="group-dot" aria-hidden="true"></span>{{ group.name }}</span>
                <span class="group-num">{{ group.tableCount }} 张表 · {{ formatCount(group.fieldCount) }} 字段</span>
              </div>
              <div class="group-preview">
                <span v-for="table in (group.tables || []).slice(0, 3)" :key="table.key" class="group-chip">{{ table.key }}</span>
                <span v-if="group.tables.length > 3" class="group-more">+{{ group.tables.length - 3 }}</span>
              </div>
              <div class="group-card-foot"><span>从第一张表开始浏览</span><ArrowRightOutlined /></div>
            </router-link>
          </template>
        </div>
        <div v-else class="inline-empty"><strong>暂无业务分组</strong>当前数据库中没有可浏览的数据分组。</div>
      </section>

      <section class="panel">
        <div class="panel-head">
          <h2 class="panel-title"><NodeIndexOutlined />关联关系</h2>
          <span class="panel-note">RELATIONS · {{ db.relationCount }}</span>
        </div>
        <div v-if="db.relations?.length" class="rel-overview-list">
          <div v-for="(relation, index) in db.relations" :key="index" class="rel-overview-row">
            <router-link class="rel-table-link" :to="tableUrl(project.id, db.id, relation.sourceTable)">
              {{ relation.sourceTable }}
            </router-link>
            <span class="rel-field">.{{ relation.sourceField || '—' }}</span>
            <span class="rel-arrow">{{ relation.relation || '关联' }}<ArrowRightOutlined /></span>
            <router-link class="rel-table-link" :to="tableUrl(project.id, db.id, relation.targetTable)">
              {{ relation.targetTable }}
            </router-link>
            <span class="rel-field">.{{ relation.targetField || '—' }}</span>
          </div>
        </div>
        <div v-else class="inline-empty"><strong>暂无关联关系</strong>模型关系图中没有定义表间关联。</div>
      </section>
    </div>
  </div>
</template>
