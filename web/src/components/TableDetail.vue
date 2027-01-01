<script setup>
import { computed } from 'vue';
import {
  ArrowDownOutlined,
  ArrowRightOutlined,
  ArrowUpOutlined,
  ColumnWidthOutlined,
  CopyOutlined,
  DeleteOutlined,
  EditOutlined,
  FolderOutlined,
  InfoCircleOutlined,
  KeyOutlined,
  LinkOutlined,
  PlusOutlined,
  UnorderedListOutlined,
  NodeIndexOutlined,
  SearchOutlined,
  TableOutlined,
} from '@ant-design/icons-vue';
import ChangeHistoryButton from './ChangeHistoryButton.vue';
import {
  openDeleteFieldModal,
  openDeleteIndexModal,
  openDeleteTableModal,
  openDeleteRelationModal,
  openFieldFormModal,
  openIndexFormModal,
  openRelationFormModal,
  openTableEditModal,
  store,
} from '../store';
import { toastError, toastSuccess } from '../toast';
import {
  copyText,
  filterFields,
  formatCount,
  pad2,
  relatedRelations,
  tableUrl,
  typeTitle,
} from '../utils';

const props = defineProps({
  project: { type: Object, required: true },
  db: { type: Object, required: true },
  table: { type: Object, required: true },
});

const related = computed(() => relatedRelations(props.db, props.table.key));
const filteredFields = computed(() => filterFields(props.table.fields, store.ui.fieldSearch));
const fieldSummary = computed(() =>
  store.ui.fieldSearch.trim()
    ? `筛选出 ${filteredFields.value.length} / ${props.table.fields.length} 个字段`
    : `共 ${props.table.fields.length} 个字段，主键 ${props.table.primaryKeyCount} 个`
);
const pkFields = computed(() => (props.table.fields || []).filter((field) => field.primaryKey));
const properties = computed(() => props.table.properties || []);

const fieldColumns = [
  { title: '#', key: 'ordinal', width: 52 },
  { title: '字段名', key: 'key', width: 230 },
  { title: '中文名称', key: 'name', width: 150 },
  { title: '数据类型', key: 'type', width: 220 },
  { title: '数据域 / 字典', key: 'bindings', width: 180 },
  { title: '约束', key: 'rules', width: 165 },
  { title: '默认值', key: 'defaultValue', width: 140 },
  { title: '备注', key: 'comment' },
  { title: '操作', key: 'actions', width: 96, fixed: 'right' },
];
const fieldTableScrollX = fieldColumns.reduce((sum, column) => sum + (column.width || 0), 0);

function handleDeleteTable() {
  openDeleteTableModal(
    props.project.id,
    props.db.id,
    props.db,
    props.table.key,
    props.table.name,
    props.project.name
  );
}

async function handleCopy(text) {
  if (!text) return;
  const ok = await copyText(text);
  if (ok) {
    const display = text.length > 34 ? `${text.slice(0, 33)}…` : text;
    toastSuccess(`已复制 ${display}`);
  } else {
    toastError('复制失败，请手动选择文本后复制。');
  }
}

function rowClassName(record) {
  return record.primaryKey ? 'is-pk' : '';
}
</script>

<template>
  <div class="table-view">
    <div class="table-head">
      <div class="page-kicker">
        <span>Table Structure</span><span class="sep">/</span>
        <span class="kicker-cn">{{ table.groupName }}</span><span class="sep">/</span>
        <span class="kicker-cn">数据表</span>
      </div>
      <div class="table-title-row">
        <div>
          <h1 class="table-title">{{ table.name || table.key }}</h1>
          <div class="table-identity">
            <button type="button" class="code-chip" :title="`复制表名 ${table.key}`" @click="handleCopy(table.key)">
              <TableOutlined /><code>{{ table.key }}</code><CopyOutlined />
            </button>
            <span v-if="table.comment" class="table-comment">{{ table.comment }}</span>
          </div>
        </div>
        <div class="table-title-actions">
          <ChangeHistoryButton
            target="table"
            :project-id="project.id"
            :db-id="db.id"
            :table-key="table.key"
            :subject="table.name || table.key"
          />
          <a-button @click="openTableEditModal(project.id, db.id, db, table)">
            <template #icon><EditOutlined /></template>
            编辑表
          </a-button>
          <a-button danger @click="handleDeleteTable">
            <template #icon><DeleteOutlined /></template>
            删除表
          </a-button>
        </div>
      </div>
      <div class="meta-strip">
        <span class="meta-tag is-group"><FolderOutlined />{{ table.groupName }}</span>
        <span class="meta-tag"><ColumnWidthOutlined /><strong>{{ table.fieldCount }}</strong> 个字段</span>
        <span class="meta-tag"><KeyOutlined /><strong>{{ table.primaryKeyCount }}</strong> 个主键字段</span>
        <span class="meta-tag"><UnorderedListOutlined /><strong>{{ table.indexCount }}</strong> 个索引</span>
        <span class="meta-tag"><LinkOutlined /><strong>{{ related.length }}</strong> 条关联</span>
      </div>
    </div>

    <a-tabs v-model:active-key="store.ui.activeTab" class="table-tabs">
      <a-tab-pane key="fields" tab="字段结构">
        <template #tab>
          <span>字段结构 <span class="tab-count">{{ table.fields.length }}</span></span>
        </template>
        <section class="panel">
          <div class="panel-toolbar">
            <div class="toolbar-title">
              <h2>字段定义</h2>
              <p>{{ fieldSummary }}</p>
            </div>
            <div class="toolbar-actions">
              <a-input
                v-model:value="store.ui.fieldSearch"
                allow-clear
                placeholder="筛选字段、类型或说明…"
                aria-label="筛选字段"
                style="width: 220px"
              >
                <template #prefix><SearchOutlined style="color: var(--muted)" /></template>
              </a-input>
              <a-button type="primary" @click="openFieldFormModal(project.id, db.id, table, null)">
                <template #icon><PlusOutlined /></template>
                新增字段
              </a-button>
            </div>
          </div>
          <a-table
            class="fields-table"
            :columns="fieldColumns"
            :data-source="filteredFields"
            :pagination="false"
            :row-class-name="rowClassName"
            :scroll="{ x: fieldTableScrollX }"
            row-key="key"
          >
            <template #bodyCell="{ column, record, index }">
              <template v-if="column.key === 'ordinal'">{{ pad2(index + 1) }}</template>
              <template v-else-if="column.key === 'key'">
                <div class="field-key-cell">
                  <code>{{ record.key }}</code>
                  <button
                    type="button"
                    class="copy-inline"
                    :title="`复制字段名 ${record.key}`"
                    :aria-label="`复制字段名 ${record.key}`"
                    @click="handleCopy(record.key)"
                  >
                    <CopyOutlined />
                  </button>
                </div>
              </template>
              <template v-else-if="column.key === 'name'">
                <span v-if="record.name">{{ record.name }}</span>
                <span v-else class="dash">—</span>
              </template>
              <template v-else-if="column.key === 'type'">
                <div class="type-cell">
                  <code class="type-code" :class="{ 'is-undefined': !record.displayType }" :title="typeTitle(record)">
                    {{ record.displayType || '未定义' }}
                  </code>
                  <span v-if="record.typeOrigin === 'domain' && (record.domainKey || record.domainName)" class="type-note is-domain">
                    域 · {{ record.domainKey || record.domainName }}
                  </span>
                  <span v-else-if="!record.displayType" class="type-note">未定义类型</span>
                </div>
              </template>
              <template v-else-if="column.key === 'bindings'">
                <div v-if="record.domainName || record.domainKey || record.dictName || record.dictKey" class="badge-row">
                  <span
                    v-if="record.domainName || record.domainKey"
                    class="badge badge-notnull"
                    :title="`数据域：${record.domainName || record.domainKey}${record.domainKey ? ` (${record.domainKey})` : ''}`"
                  >
                    域 · {{ record.domainName || record.domainKey }}
                  </span>
                  <span
                    v-if="record.dictName || record.dictKey"
                    class="badge badge-plain"
                    :title="`数据字典：${record.dictName || record.dictKey}${record.dictKey ? ` (${record.dictKey})` : ''}`"
                  >
                    字典 · {{ record.dictName || record.dictKey }}
                  </span>
                </div>
                <span v-else class="dash">—</span>
              </template>
              <template v-else-if="column.key === 'rules'">
                <div v-if="record.primaryKey || record.notNull || record.autoIncrement" class="badge-row">
                  <span v-if="record.primaryKey" class="badge badge-pk"><KeyOutlined />主键</span>
                  <span v-if="record.notNull" class="badge badge-notnull">非空</span>
                  <span v-if="record.autoIncrement" class="badge badge-auto">自增</span>
                </div>
                <span v-else class="dash">—</span>
              </template>
              <template v-else-if="column.key === 'defaultValue'">
                <code v-if="record.defaultValue" class="default-code">{{ record.defaultValue }}</code>
                <span v-else class="dash">—</span>
              </template>
              <template v-else-if="column.key === 'comment'">
                <span v-if="record.comment">{{ record.comment }}</span>
                <span v-else class="dash">—</span>
              </template>
              <template v-else-if="column.key === 'actions'">
                <div class="row-actions">
                  <a-tooltip title="编辑字段">
                    <a-button
                      type="text"
                      size="small"
                      :aria-label="`编辑字段 ${record.key}`"
                      @click="openFieldFormModal(project.id, db.id, table, record)"
                    >
                      <template #icon><EditOutlined /></template>
                    </a-button>
                  </a-tooltip>
                  <a-tooltip title="删除字段">
                    <a-button
                      type="text"
                      size="small"
                      danger
                      :aria-label="`删除字段 ${record.key}`"
                      @click="openDeleteFieldModal(project.id, db.id, table.key, record)"
                    >
                      <template #icon><DeleteOutlined /></template>
                    </a-button>
                  </a-tooltip>
                </div>
              </template>
            </template>
            <template #emptyText>
              <a-empty
                :description="store.ui.fieldSearch ? `没有找到包含「${store.ui.fieldSearch.trim()}」的字段` : '这张表还没有定义任何字段'"
                style="padding: 28px 0"
              />
            </template>
          </a-table>
        </section>
      </a-tab-pane>

      <a-tab-pane key="indexes">
        <template #tab>
          <span>索引 <span class="tab-count">{{ table.indexes.length }}</span></span>
        </template>
        <section class="panel">
          <div class="panel-head">
            <h2 class="panel-title"><UnorderedListOutlined />索引定义</h2>
            <div class="panel-head-actions">
              <span class="panel-note">INDEXES · {{ table.indexCount }}</span>
              <a-button
                size="small"
                type="primary"
                @click="openIndexFormModal(project.id, db.id, table, null)"
              >
                <template #icon><PlusOutlined /></template>
                新增索引
              </a-button>
            </div>
          </div>
          <div v-if="table.indexes.length" class="index-list">
            <article v-for="index in table.indexes" :key="index.key" class="index-card">
              <div class="index-card-head">
                <div class="index-id">
                  <UnorderedListOutlined class="index-glyph" />
                  <code class="index-name">{{ index.key }}</code>
                  <span :class="index.unique ? 'badge-unique' : 'badge-plain'">
                    {{ index.unique ? '唯一索引' : '普通索引' }}
                  </span>
                  <span v-if="index.caption && index.caption !== index.key" class="index-caption">{{ index.caption }}</span>
                </div>
                <div class="index-meta-group">
                  <span class="index-meta">{{ index.fields.length }} 个字段</span>
                  <div class="row-actions">
                    <a-tooltip title="编辑索引">
                      <a-button
                        type="text"
                        size="small"
                        :aria-label="`编辑索引 ${index.key}`"
                        @click="openIndexFormModal(project.id, db.id, table, index)"
                      >
                        <template #icon><EditOutlined /></template>
                      </a-button>
                    </a-tooltip>
                    <a-tooltip title="删除索引">
                      <a-button
                        type="text"
                        size="small"
                        danger
                        :aria-label="`删除索引 ${index.key}`"
                        @click="openDeleteIndexModal(project.id, db.id, table.key, index)"
                      >
                        <template #icon><DeleteOutlined /></template>
                      </a-button>
                    </a-tooltip>
                  </div>
                </div>
              </div>
              <div class="index-fields">
                <template v-if="index.fields.length">
                  <span v-for="field in index.fields" :key="field.key" class="index-field-chip">
                    <code>{{ field.key }}</code>
                    <span class="index-order">
                      <ArrowDownOutlined v-if="field.order === 'D'" />
                      <ArrowUpOutlined v-else />
                      {{ field.order === 'D' ? '降序' : '升序' }}
                    </span>
                  </span>
                </template>
                <span v-else class="dash">—</span>
              </div>
              <p v-if="index.comment" class="index-comment">{{ index.comment }}</p>
            </article>
          </div>
          <a-empty v-else description="这张表暂未配置索引信息。主键字段可在「字段结构」中查看。" style="padding: 36px 0" />
        </section>
      </a-tab-pane>

      <a-tab-pane key="relations">
        <template #tab>
          <span>关联关系 <span class="tab-count">{{ related.length }}</span></span>
        </template>
        <section class="panel">
          <div class="panel-head">
            <h2 class="panel-title"><LinkOutlined />关联关系</h2>
            <div class="panel-head-actions">
              <span class="panel-note">RELATIONS · {{ related.length }}</span>
              <a-button
                size="small"
                type="primary"
                @click="openRelationFormModal(project.id, db.id, db, table, null)"
              >
                <template #icon><PlusOutlined /></template>
                新增关联
              </a-button>
            </div>
          </div>
          <div v-if="related.length" class="relation-list">
            <article v-for="relation in related" :key="relation.id" class="relation-card">
              <div class="relation-top">
                <span class="relation-top-label"><NodeIndexOutlined />字段关联</span>
                <div class="relation-top-right">
                  <span class="relation-diagram">关系图 · {{ relation.diagram || '未命名' }}</span>
                  <div class="row-actions">
                    <a-tooltip title="编辑关联关系">
                      <a-button
                        type="text"
                        size="small"
                        :aria-label="`编辑关联关系 ${relation.sourceTable}.${relation.sourceField}`"
                        @click="openRelationFormModal(project.id, db.id, db, table, relation)"
                      >
                        <template #icon><EditOutlined /></template>
                      </a-button>
                    </a-tooltip>
                    <a-tooltip title="删除关联关系">
                      <a-button
                        type="text"
                        size="small"
                        danger
                        :aria-label="`删除关联关系 ${relation.sourceTable}.${relation.sourceField}`"
                        @click="openDeleteRelationModal(project.id, db.id, relation)"
                      >
                        <template #icon><DeleteOutlined /></template>
                      </a-button>
                    </a-tooltip>
                  </div>
                </div>
              </div>
              <div class="relation-flow">
                <router-link
                  class="rel-side"
                  :class="{ 'is-current': relation.sourceTable === table.key }"
                  :to="tableUrl(project.id, db.id, relation.sourceTable)"
                  :title="`查看数据表 ${relation.sourceTable}`"
                >
                  <span class="rel-side-role">源表 <span v-if="relation.sourceTable === table.key" class="rel-current-tag">当前表</span></span>
                  <span class="rel-side-table"><code>{{ relation.sourceTable }}</code><small v-if="relation.sourceTableName && relation.sourceTableName !== relation.sourceTable">{{ relation.sourceTableName }}</small></span>
                  <span class="rel-side-field"><KeyOutlined /><code>{{ relation.sourceField || '—' }}</code></span>
                </router-link>
                <div class="relation-mid">
                  <span class="relation-card-badge">{{ relation.relation || '关联' }}</span>
                  <ArrowRightOutlined class="relation-arrow" />
                </div>
                <router-link
                  class="rel-side"
                  :class="{ 'is-current': relation.targetTable === table.key }"
                  :to="tableUrl(project.id, db.id, relation.targetTable)"
                  :title="`查看数据表 ${relation.targetTable}`"
                >
                  <span class="rel-side-role">目标表 <span v-if="relation.targetTable === table.key" class="rel-current-tag">当前表</span></span>
                  <span class="rel-side-table"><code>{{ relation.targetTable }}</code><small v-if="relation.targetTableName && relation.targetTableName !== relation.targetTable">{{ relation.targetTableName }}</small></span>
                  <span class="rel-side-field"><KeyOutlined /><code>{{ relation.targetField || '—' }}</code></span>
                </router-link>
              </div>
            </article>
          </div>
          <a-empty v-else description="这张表在当前模型的关系图中没有与其他表建立关联。" style="padding: 36px 0" />
        </section>
      </a-tab-pane>

      <a-tab-pane key="info" tab="表信息">
        <div class="info-tab-grid">
          <section class="panel">
            <div class="panel-head">
              <h2 class="panel-title"><TableOutlined />基础信息</h2>
              <span class="panel-note">TABLE</span>
            </div>
            <div class="info-list">
              <div class="info-row"><span class="info-label">物理表名</span><span class="info-value mono">{{ table.key }}</span></div>
              <div class="info-row"><span class="info-label">中文名称</span><span class="info-value">{{ table.name || '未命名' }}</span></div>
              <div class="info-row"><span class="info-label">所属分组</span><span class="info-value">{{ table.groupName }}</span></div>
              <div class="info-row"><span class="info-label">表注释</span><span class="info-value">{{ table.comment || '暂无注释' }}</span></div>
              <div class="info-row"><span class="info-label">模型 ID</span><span class="info-value mono">{{ table.id || '—' }}</span></div>
            </div>
          </section>

          <section class="panel">
            <div class="panel-head">
              <h2 class="panel-title"><KeyOutlined />主键与统计</h2>
              <span class="panel-note">KEYS &amp; STATS</span>
            </div>
            <div class="info-list">
              <div class="info-row"><span class="info-label">字段数量</span><span class="info-value">{{ formatCount(table.fieldCount) }} 个</span></div>
              <div class="info-row"><span class="info-label">主键字段</span><span class="info-value">{{ pkFields.length }} 个</span></div>
              <div class="info-row"><span class="info-label">索引数量</span><span class="info-value">{{ formatCount(table.indexCount) }} 个</span></div>
              <div class="info-row"><span class="info-label">关联关系</span><span class="info-value">{{ related.length }} 条</span></div>
            </div>
            <div class="panel-body" style="padding-top: 4px">
              <div class="pk-block">
                <div class="pk-block-title">主键字段</div>
                <div v-if="pkFields.length" class="pk-chips">
                  <span v-for="field in pkFields" :key="field.key" class="pk-chip"><KeyOutlined /><code>{{ field.key }}</code></span>
                </div>
                <span v-else class="dash">未设置主键字段</span>
              </div>
            </div>
          </section>

          <section class="panel props-panel">
            <div class="panel-head">
              <h2 class="panel-title"><InfoCircleOutlined />附加属性</h2>
              <div class="panel-head-actions">
                <span class="panel-note">PROPERTIES · {{ properties.length }}</span>
                <a-button size="small" @click="openTableEditModal(project.id, db.id, db, table)">
                  <template #icon><EditOutlined /></template>
                  编辑注释与属性
                </a-button>
              </div>
            </div>
            <div v-if="properties.length" class="props-list">
              <div v-for="item in properties" :key="item.key" class="props-row">
                <span class="props-key">{{ item.key }}</span>
                <span class="props-val">{{ item.value }}</span>
              </div>
            </div>
            <a-empty v-else description="这张表没有额外的属性配置。" style="padding: 28px 0" />
          </section>
        </div>
      </a-tab-pane>
    </a-tabs>
  </div>
</template>
