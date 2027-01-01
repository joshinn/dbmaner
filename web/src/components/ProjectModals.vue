<script setup>
import { computed } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { InfoCircleOutlined, DeleteOutlined } from '@ant-design/icons-vue';
import {
  closeModal,
  confirmDeleteAsset,
  confirmDeleteDatabase,
  confirmDeleteField,
  confirmDeleteIndex,
  confirmDeleteProject,
  confirmDeleteRelation,
  confirmDeleteTable,
  projectModelData,
  store,
  submitDataTypeForm,
  submitDatabaseForm,
  submitDatabaseInfo,
  submitDictForm,
  submitDomainForm,
  submitFieldForm,
  submitGroupForm,
  submitIndexForm,
  submitProjectForm,
  submitRelationForm,
  submitTableEdit,
  submitTableForm,
  submitViewForm,
} from '../store';
import {
  dbUrl,
  engineOption,
  ENGINE_OPTIONS,
  FIELD_DATA_TYPE_OPTIONS,
  LIMITS,
  projectUrl,
  tableUrl,
} from '../utils';

const route = useRoute();
const router = useRouter();
const modal = computed(() => store.modal);
const isOpen = computed(() => Boolean(store.modal));

const tableGroups = computed(() => {
  const db = store.project.data?.databases?.find((item) => item.id === modal.value?.databaseId);
  return db?.groups || [];
});

const relationTables = computed(() => {
  if (!modal.value || modal.value.type !== 'relation-form') return [];
  const db = store.project.data?.databases?.find(
    (item) => item.id === modal.value.databaseId
  );
  if (!db) return [];
  const tables = [];
  for (const group of db.groups || []) {
    for (const table of group.tables || []) tables.push(table);
  }
  return tables;
});

const relationGroups = computed(() => {
  if (!modal.value || modal.value.type !== 'relation-form') return [];
  const db = store.project.data?.databases?.find(
    (item) => item.id === modal.value.databaseId
  );
  if (!db) return [];
  return (db.groups || [])
    .filter((group) => (group.tables || []).length > 0)
    .map((group) => ({
      id: group.id,
      name: group.name,
      tables: group.tables || [],
    }));
});

const relationGroupOptions = computed(() =>
  relationGroups.value.map((group) => ({
    value: group.id,
    label: `${group.name}（${group.tables.length} 张表）`,
  }))
);

function relationTableOptionsForGroup(groupId) {
  const group = relationGroups.value.find((item) => item.id === groupId);
  return (group?.tables || []).map((table) => ({
    value: table.key,
    label:
      table.name && table.name !== table.key
        ? `${table.key} · ${table.name}`
        : table.key,
  }));
}

const relationSourceTables = computed(() =>
  relationTableOptionsForGroup(modal.value?.sourceGroupId || '')
);
const relationTargetTables = computed(() =>
  relationTableOptionsForGroup(modal.value?.targetGroupId || '')
);

function relationFieldOptions(tableKey) {
  const table = relationTables.value.find((item) => item.key === tableKey);
  return (table?.fields || []).map((field) => ({
    value: field.key,
    label:
      field.name && field.name !== field.key
        ? `${field.key} · ${field.name}`
        : field.key,
  }));
}

const relationSourceFields = computed(() =>
  relationFieldOptions(modal.value?.sourceTable || '')
);
const relationTargetFields = computed(() =>
  relationFieldOptions(modal.value?.targetTable || '')
);
const relationTypeOptions = computed(() => {
  if (!modal.value || modal.value.type !== 'relation-form') return [];
  const options = ['1:n', 'n:1', '1:1', 'n:m'].map((value) => ({
    value,
    label: value,
  }));
  const current = String(modal.value.relation || '').trim();
  if (current && !options.some((option) => option.value === current)) {
    options.unshift({ value: current, label: `${current}（当前）` });
  }
  return options;
});

function handleRelationSourceGroupChange(groupId) {
  const m = store.modal;
  if (!m || m.type !== 'relation-form') return;
  m.sourceGroupId = groupId;
  const group = relationGroups.value.find((item) => item.id === groupId);
  const firstTable = group?.tables?.[0];
  m.sourceTable = firstTable?.key || '';
  m.sourceField = firstTable?.fields?.[0]?.key || '';
  m.error = '';
}

function handleRelationTargetGroupChange(groupId) {
  const m = store.modal;
  if (!m || m.type !== 'relation-form') return;
  m.targetGroupId = groupId;
  const group = relationGroups.value.find((item) => item.id === groupId);
  const firstTable = group?.tables?.[0];
  m.targetTable = firstTable?.key || '';
  m.targetField = firstTable?.fields?.[0]?.key || '';
  m.error = '';
}

function handleRelationSourceTableChange(value) {
  const m = store.modal;
  if (!m || m.type !== 'relation-form') return;
  m.sourceTable = value;
  const options = relationFieldOptions(value);
  if (!options.some((option) => option.value === m.sourceField)) {
    m.sourceField = options[0]?.value || '';
  }
  m.error = '';
}

function handleRelationTargetTableChange(value) {
  const m = store.modal;
  if (!m || m.type !== 'relation-form') return;
  m.targetTable = value;
  const options = relationFieldOptions(value);
  if (!options.some((option) => option.value === m.targetField)) {
    m.targetField = options[0]?.value || '';
  }
  m.error = '';
}

const fieldTypeOptions = computed(() => {
  if (!modal.value || modal.value.type !== 'field-form') return [];
  const options = FIELD_DATA_TYPE_OPTIONS.map((type) => ({ value: type, label: type }));
  const current = String(modal.value.dataType || '').trim();
  if (current && !options.some((option) => option.value === current)) {
    options.unshift({ value: current, label: `${current}（当前）` });
  }
  return options;
});

const engineOptions = computed(() => {
  if (!modal.value || modal.value.type !== 'database-info') return [];
  const options = ENGINE_OPTIONS.slice();
  const current = engineOption(modal.value.engineKey, modal.value.engineLabel || modal.value.engineKey);
  if (!options.some((option) => option.key === current.key)) {
    options.unshift({
      key: current.key,
      label: `${current.label}（当前）`,
      driver: current.driver,
    });
  }
  return options.map((option) => ({ value: option.key, label: option.label }));
});

const modelData = computed(() => projectModelData());
const domainOptions = computed(() =>
  modelData.value.domains.map((domain) => ({
    value: domain.id,
    label: domain.defName
      ? `${domain.defKey} · ${domain.defName}`
      : domain.defKey || domain.id,
  }))
);
const dictOptions = computed(() =>
  modelData.value.dictionaries.map((dict) => ({
    value: dict.id,
    label: dict.defName ? `${dict.defKey} · ${dict.defName}` : dict.defKey || dict.id,
  }))
);
const dataTypeOptions = computed(() =>
  modelData.value.dataTypes.map((item) => ({
    value: item.id,
    label: item.defName ? `${item.defKey} · ${item.defName}` : item.defKey,
  }))
);
const typeSupports = computed(() => modelData.value.typeSupports || []);
const indexTable = computed(() => {
  if (!modal.value || modal.value.type !== 'index-form') return null;
  const db = store.project.data?.databases?.find((item) => item.id === modal.value.databaseId);
  for (const group of db?.groups || []) {
    for (const table of group.tables || []) {
      if (table.key === modal.value.tableKey) return table;
    }
  }
  return null;
});
const indexFieldOptions = computed(() =>
  (indexTable.value?.fields || []).map((field) => ({
    value: field.key,
    label: field.name ? `${field.key} · ${field.name}` : field.key,
  }))
);
const viewTables = computed(() => {
  const db = store.project.data?.databases?.[0];
  const tables = [];
  for (const group of db?.groups || []) {
    for (const table of group.tables || []) tables.push(table);
  }
  return tables;
});
const viewTableOptions = computed(() =>
  viewTables.value.map((table) => ({
    value: table.key,
    label: table.name ? `${table.key} · ${table.name}` : table.key,
  }))
);
function viewFieldOptions(tableKey) {
  const table = viewTables.value.find((item) => item.key === tableKey);
  return (table?.fields || []).map((field) => ({
    value: field.key,
    label: field.name ? `${field.key} · ${field.name}` : field.key,
  }));
}

function addIndexField() {
  const m = store.modal;
  if (!m || m.type !== 'index-form') return;
  m.fields.push({ key: '', order: 'A' });
  m.error = '';
}

function removeIndexField(index) {
  const m = store.modal;
  if (!m || m.type !== 'index-form') return;
  m.fields.splice(index, 1);
  m.error = '';
}

function addDictItem() {
  const m = store.modal;
  if (!m || m.type !== 'dict-form') return;
  m.items.push({
    id: '',
    defKey: '',
    defName: '',
    parentKey: '',
    sort: '',
    intro: '',
    enabled: true,
    attr1: '',
    attr2: '',
    attr3: '',
  });
  m.error = '';
}

function removeDictItem(index) {
  const m = store.modal;
  if (!m || m.type !== 'dict-form') return;
  m.items.splice(index, 1);
  m.error = '';
}

function addViewField() {
  const m = store.modal;
  if (!m || m.type !== 'view-form') return;
  m.fields.push({ defKey: '', defName: '', comment: '', refEntity: '', refEntityField: '' });
  m.error = '';
}

function removeViewField(index) {
  const m = store.modal;
  if (!m || m.type !== 'view-form') return;
  m.fields.splice(index, 1);
  m.error = '';
}

function handleViewFieldTableChange(index, tableKey) {
  const m = store.modal;
  if (!m || m.type !== 'view-form') return;
  const row = m.fields[index];
  if (!row) return;
  row.refEntity = tableKey;
  const options = viewFieldOptions(tableKey);
  if (!options.some((option) => option.value === row.refEntityField)) {
    row.refEntityField = options[0]?.value || '';
  }
  m.error = '';
}

function handleEngineChange(key) {
  const m = store.modal;
  if (!m || m.type !== 'database-info') return;
  const known = ENGINE_OPTIONS.find((option) => option.key === key);
  const option = engineOption(key, m.engineLabel);
  m.engineKey = key;
  m.engineLabel = option.label;
  if (key === 'generic') {
    m.host = '';
    m.port = '';
    m.database = '';
    m.driver = '';
  } else if (known) {
    m.driver = known.driver;
  }
  m.error = '';
}

function clearError() {
  if (store.modal) store.modal.error = '';
}

async function onDeleteProject() {
  await confirmDeleteProject((projectId) => {
    if (route.path !== '/' && route.params.pid === projectId) {
      router.replace('/');
    }
  });
}

async function onProjectForm() {
  await submitProjectForm();
}

async function onGroupForm() {
  await submitGroupForm();
}

async function onDatabaseForm() {
  await submitDatabaseForm(({ isEdit, projectId }) => {
    if (route.name !== 'project' && route.params.pid === projectId) {
      router.replace(projectUrl(projectId));
    } else if (route.name === 'project') {
      // Stay on the overview and refresh derived UI state.
    }
    if (!isEdit) store.ui.collapsedGroups = new Set();
  });
}

async function onDeleteDatabase() {
  await confirmDeleteDatabase((projectId) => {
    if (route.name !== 'project' && route.params.pid === projectId) {
      router.replace(projectUrl(projectId));
    }
  });
}

async function onDatabaseInfo() {
  await submitDatabaseInfo(({ projectId, databaseId, mode }) => {
    if (mode === 'edit' && route.params.pid === projectId && route.params.dbId !== databaseId) {
      router.push(dbUrl(projectId, databaseId));
    }
  });
}

async function onTableForm() {
  await submitTableForm(({ projectId, databaseId, key }) => {
    if (route.params.pid === projectId && route.params.dbId === databaseId && !route.params.tableKey) {
      router.push(tableUrl(projectId, databaseId, key));
    }
  });
}

async function onTableEdit() {
  await submitTableEdit(({ projectId, databaseId, oldKey, key }) => {
    if (
      route.params.pid === projectId &&
      route.params.dbId === databaseId &&
      route.params.tableKey === oldKey &&
      key !== oldKey
    ) {
      router.replace(tableUrl(projectId, databaseId, key));
    }
  });
}

async function onFieldForm() {
  await submitFieldForm();
}

async function onDeleteField() {
  await confirmDeleteField();
}

async function onRelationForm() {
  await submitRelationForm();
}

async function onDeleteRelation() {
  await confirmDeleteRelation();
}

async function onDeleteTable() {
  await confirmDeleteTable((m) => {
    if (route.params.tableKey === m.tableKey && route.params.dbId === m.databaseId) {
      router.replace(dbUrl(m.projectId, m.databaseId));
    }
  });
}

async function onIndexForm() {
  await submitIndexForm();
}

async function onDeleteIndex() {
  await confirmDeleteIndex();
}

async function onDictForm() {
  await submitDictForm();
}

async function onDomainForm() {
  await submitDomainForm();
}

async function onDataTypeForm() {
  await submitDataTypeForm();
}

async function onViewForm() {
  await submitViewForm();
}

async function onDeleteAsset() {
  await confirmDeleteAsset();
}

function submitActive() {
  if (!modal.value || modal.value.busy) return;
  switch (modal.value.type) {
    case 'project-form':
      return onProjectForm();
    case 'group-form':
      return onGroupForm();
    case 'database-form':
      return onDatabaseForm();
    case 'database-info':
      return onDatabaseInfo();
    case 'table-form':
      return onTableForm();
    case 'table-edit':
      return onTableEdit();
    case 'field-form':
      return onFieldForm();
    case 'relation-form':
      return onRelationForm();
    case 'index-form':
      return onIndexForm();
    case 'dict-form':
      return onDictForm();
    case 'domain-form':
      return onDomainForm();
    case 'datatype-form':
      return onDataTypeForm();
    case 'view-form':
      return onViewForm();
    default:
      return undefined;
  }
}
</script>

<template>
  <a-modal
    :open="isOpen"
    :title="null"
    :footer="null"
    :closable="!modal?.busy"
    :mask-closable="!modal?.busy"
    :keyboard="!modal?.busy"
    :width="
      modal?.type === 'index-form' ||
      modal?.type === 'dict-form' ||
      modal?.type === 'view-form'
        ? 820
        : modal?.type === 'field-form' ||
            modal?.type === 'relation-form' ||
            modal?.type === 'table-edit' ||
            modal?.type === 'datatype-form'
          ? 660
          : modal?.type === 'database-info' ||
              modal?.type === 'table-form' ||
              modal?.type === 'project-form' ||
              modal?.type === 'domain-form'
            ? 580
            : 460
    "
    :destroy-on-close="true"
    centered
    @cancel="closeModal"
  >
    <div v-if="modal" class="dbmaner-modal">
      <!-- Create project -->
      <template v-if="modal.type === 'project-form'">
        <h2 class="dbmaner-modal-title">新建项目</h2>
        <p class="dbmaner-modal-desc">
          输入项目名称和 describe（项目描述）。创建后可在项目概览中添加数据库和数据表，也可以随时导出为 JSON 文件。
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <a-form-item label="项目名称" required>
            <a-input
              v-model:value="modal.name"
              autofocus
              :maxlength="LIMITS.projectName"
              placeholder="输入项目名称"
              :disabled="modal.busy"
              @input="clearError"
            />
          </a-form-item>
          <a-form-item label="项目描述（describe）">
            <a-input
              v-model:value="modal.description"
              :maxlength="LIMITS.projectDescription"
              placeholder="可选：简要描述这个项目"
              :disabled="modal.busy"
              @input="clearError"
            />
            <div class="modal-hint">最多 {{ LIMITS.projectDescription }} 个字符。</div>
          </a-form-item>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">创建项目</a-button>
          </div>
        </a-form>
      </template>

      <!-- Remove project -->
      <template v-else-if="modal.type === 'delete-project'">
        <h2 class="dbmaner-modal-title">移除项目？</h2>
        <p class="dbmaner-modal-desc">
          确定要从本地项目库移除「<strong>{{ modal.projectName }}</strong>」吗？该项目的模型文件与导入记录将被删除，此操作无法撤销。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
        <div class="dbmaner-modal-actions">
          <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
          <a-button danger :loading="modal.busy" @click="onDeleteProject">
            <template #icon><DeleteOutlined /></template>
            移除项目
          </a-button>
        </div>
      </template>

      <!-- Add / edit database name -->
      <template v-else-if="modal.type === 'database-form'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'edit' ? '编辑数据库名称' : '新增数据库' }}</h2>
        <p class="dbmaner-modal-desc">
          {{
            modal.mode === 'edit'
              ? '只能修改数据库名称；该数据库的引擎、连接地址等信息保持不变。'
              : '只需填写数据库名称。新增的数据库会作为逻辑数据库，展示当前项目的全部数据表结构。'
          }}
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <a-form-item label="数据库名称" required>
            <a-input
              v-model:value="modal.value"
              autofocus
              :maxlength="LIMITS.databaseName"
              placeholder="输入数据库名称"
              :disabled="modal.busy"
              @input="clearError"
            />
          </a-form-item>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '添加数据库' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Delete database -->
      <template v-else-if="modal.type === 'delete-database'">
        <h2 class="dbmaner-modal-title">删除数据库？</h2>
        <p class="dbmaner-modal-desc">
          确定要从项目「<strong>{{ modal.projectName }}</strong>」中删除数据库「<strong>{{ modal.databaseName }}</strong>」吗？该项目的全部数据表会保留，原始 JSON 文件不会被修改。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
        <div class="dbmaner-modal-actions">
          <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
          <a-button danger :loading="modal.busy" @click="onDeleteDatabase">
            <template #icon><DeleteOutlined /></template>
            删除数据库
          </a-button>
        </div>
      </template>

      <!-- Add / edit full database info -->
      <template v-else-if="modal.type === 'database-info'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'add' ? '新增数据库' : '编辑数据库信息' }}</h2>
        <p class="dbmaner-modal-desc">
          {{
            modal.mode === 'add'
              ? '填写数据库、引擎与连接信息。字段类型会按所选引擎映射；选择「逻辑模型」时不绑定真实连接。'
              : '修改数据库、引擎与连接信息。字段类型会按所选引擎重新映射；选择「逻辑模型」时不绑定真实连接。'
          }}
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="数据库" required>
              <a-input
                v-model:value="modal.name"
                autofocus
                :maxlength="LIMITS.databaseName"
                placeholder="输入数据库"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="数据库引擎" required>
              <a-select
                :value="modal.engineKey"
                :options="engineOptions"
                :disabled="modal.busy"
                @change="handleEngineChange"
              />
            </a-form-item>
            <a-form-item label="主机地址">
              <a-input
                v-model:value="modal.host"
                :maxlength="LIMITS.host"
                placeholder="例如：127.0.0.1"
                :disabled="modal.busy || modal.engineKey === 'generic'"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="端口">
              <a-input
                v-model:value="modal.port"
                maxlength="5"
                placeholder="例如：3306"
                :disabled="modal.busy || modal.engineKey === 'generic'"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="数据库名">
              <a-input
                v-model:value="modal.database"
                :maxlength="LIMITS.database"
                placeholder="例如：hpms"
                :disabled="modal.busy || modal.engineKey === 'generic'"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="JDBC 驱动" class="span-2">
              <a-input
                v-model:value="modal.driver"
                :maxlength="LIMITS.driver"
                placeholder="例如：com.mysql.cj.jdbc.Driver"
                :disabled="modal.busy || modal.engineKey === 'generic'"
                @input="clearError"
              />
            </a-form-item>
          </div>
          <div v-if="modal.engineKey === 'generic'" class="modal-note">
            <InfoCircleOutlined />
            <span>「逻辑模型」仅用于展示结构，不保存主机地址、端口、数据库名和 JDBC 驱动。</span>
          </div>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'add' ? '添加数据库' : '保存' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Create table -->
      <template v-else-if="modal.type === 'table-form'">
        <h2 class="dbmaner-modal-title">新建表</h2>
        <p class="dbmaner-modal-desc">
          新表会加入当前项目的所有数据库，创建后表内暂无字段。原始 JSON 文件不会被修改。
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <a-form-item label="表名" required>
            <a-input
              v-model:value="modal.key"
              autofocus
              :maxlength="LIMITS.tableKey"
              placeholder="例如：inspection_report"
              :disabled="modal.busy"
              @input="clearError"
            />
            <div class="modal-hint">必填，最长 {{ LIMITS.tableKey }} 个字符，只能包含字母、数字、下划线、连字符或 $。</div>
          </a-form-item>
          <a-form-item label="显示名称（可选）">
            <a-input
              v-model:value="modal.name"
              :maxlength="LIMITS.tableName"
              placeholder="例如：巡检报表"
              :disabled="modal.busy"
              @input="clearError"
            />
          </a-form-item>
          <a-form-item label="所属分组">
            <a-select
              v-model:value="modal.groupId"
              :disabled="modal.busy"
              :options="tableGroups.map((group) => ({ value: group.id, label: `${group.name}（${group.tableCount} 张表）` }))"
            />
          </a-form-item>
          <a-form-item label="表注释">
            <a-textarea
              v-model:value="modal.comment"
              :rows="2"
              :maxlength="LIMITS.fieldComment"
              placeholder="描述这张表的用途（可选）"
              :disabled="modal.busy"
              @input="clearError"
            />
          </a-form-item>
          <a-form-item label="自定义属性">
            <div class="props-editor">
              <div v-for="(item, index) in modal.properties" :key="index" class="prop-row">
                <a-input
                  v-model:value="item.key"
                  placeholder="属性名"
                  :maxlength="LIMITS.fieldKey"
                  :disabled="modal.busy"
                  @input="clearError"
                />
                <a-input
                  v-model:value="item.value"
                  placeholder="属性值"
                  :maxlength="LIMITS.fieldComment"
                  :disabled="modal.busy"
                  @input="clearError"
                />
                <a-button
                  type="text"
                  danger
                  :disabled="modal.busy"
                  @click="modal.properties.splice(index, 1)"
                >
                  <template #icon><DeleteOutlined /></template>
                </a-button>
              </div>
              <a-button
                size="small"
                :disabled="modal.busy"
                @click="modal.properties.push({ key: '', value: '' })"
              >
                + 添加属性
              </a-button>
            </div>
          </a-form-item>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">创建表</a-button>
          </div>
        </a-form>
      </template>

      <!-- Edit table -->
      <template v-else-if="modal.type === 'table-edit'">
        <h2 class="dbmaner-modal-title">编辑数据表</h2>
        <p class="dbmaner-modal-desc">
          修改表名、显示名称或所属分组。该表属于项目级结构，修改会同步影响项目下的所有数据库；原始 JSON 文件不会被修改。
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <a-form-item label="表名" required>
            <a-input
              v-model:value="modal.key"
              autofocus
              :maxlength="LIMITS.tableKey"
              placeholder="例如：inspection_report"
              :disabled="modal.busy"
              @input="clearError"
            />
            <div class="modal-hint">必填，最长 {{ LIMITS.tableKey }} 个字符，只能包含字母、数字、下划线、连字符或 $。</div>
          </a-form-item>
          <a-form-item label="显示名称（可选）">
            <a-input
              v-model:value="modal.name"
              :maxlength="LIMITS.tableName"
              placeholder="例如：巡检报表"
              :disabled="modal.busy"
              @input="clearError"
            />
          </a-form-item>
          <a-form-item label="所属分组">
            <a-select
              v-model:value="modal.groupId"
              :disabled="modal.busy"
              :options="tableGroups.map((group) => ({ value: group.id, label: `${group.name}（${group.tableCount} 张表）` }))"
            />
          </a-form-item>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">保存</a-button>
          </div>
        </a-form>
      </template>

      <!-- Add / edit field -->
      <template v-else-if="modal.type === 'field-form'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'edit' ? '编辑字段' : '新增字段' }}</h2>
        <p class="dbmaner-modal-desc">
          字段属于项目级表结构，修改会同步影响项目下的所有数据库，字段类型按各数据库引擎展示；原始 JSON 文件不会被修改。
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="字段名" required>
              <a-input
                v-model:value="modal.key"
                autofocus
                :maxlength="LIMITS.fieldKey"
                placeholder="例如：CREATED_TIME"
                :disabled="modal.busy"
                @input="clearError"
              />
              <div class="modal-hint">必填，最长 {{ LIMITS.fieldKey }} 个字符，只能包含字母、数字、下划线、连字符或 $。</div>
            </a-form-item>
            <a-form-item label="中文名称">
              <a-input
                v-model:value="modal.name"
                :maxlength="LIMITS.fieldName"
                placeholder="例如：创建时间"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="数据类型" class="span-2">
              <a-select
                v-model:value="modal.dataType"
                :options="fieldTypeOptions"
                show-search
                allow-clear
                placeholder="请选择数据类型"
                :disabled="modal.busy"
                @change="clearError"
              />
            </a-form-item>
            <a-form-item label="数据域">
              <a-select
                v-model:value="modal.domainId"
                :options="domainOptions"
                allow-clear
                show-search
                option-filter-prop="label"
                placeholder="不绑定数据域"
                :disabled="modal.busy"
                @change="clearError"
              />
            </a-form-item>
            <a-form-item label="数据字典">
              <a-select
                v-model:value="modal.dictId"
                :options="dictOptions"
                allow-clear
                show-search
                option-filter-prop="label"
                placeholder="不绑定数据字典"
                :disabled="modal.busy"
                @change="clearError"
              />
            </a-form-item>
            <a-form-item label="长度">
              <a-input
                v-model:value="modal.length"
                :maxlength="LIMITS.fieldLength"
                placeholder="例如：32（可留空）"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="精度 / 小数位">
              <a-input
                v-model:value="modal.scale"
                :maxlength="LIMITS.fieldLength"
                placeholder="例如：2（可留空）"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="约束" class="span-2">
              <div class="field-constraints">
                <a-checkbox v-model:checked="modal.primaryKey" :disabled="modal.busy" @change="clearError">主键</a-checkbox>
                <a-checkbox v-model:checked="modal.notNull" :disabled="modal.busy" @change="clearError">非空</a-checkbox>
                <a-checkbox v-model:checked="modal.autoIncrement" :disabled="modal.busy" @change="clearError">自增</a-checkbox>
              </div>
            </a-form-item>
            <a-form-item label="默认值" class="span-2">
              <a-input
                v-model:value="modal.defaultValue"
                :maxlength="LIMITS.fieldDefault"
                placeholder="可留空"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="备注" class="span-2">
              <a-input
                v-model:value="modal.comment"
                :maxlength="LIMITS.fieldComment"
                placeholder="字段说明（可选）"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
          </div>
          <div v-if="modal.mode === 'edit' && modal.typeOrigin === 'domain'" class="modal-note">
            <InfoCircleOutlined />
            <span>
              该字段当前继承数据域{{ modal.domainName || modal.domainKey ? `「${modal.domainName || modal.domainKey}」` : '' }}；仅修改中文名称、约束、默认值或备注时会继续保持数据域类型映射，修改数据类型后会保存为显式类型。
            </span>
          </div>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '新增字段' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Add / edit relation -->
      <template v-else-if="modal.type === 'relation-form'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'edit' ? '编辑关联关系' : '新增关联关系' }}</h2>
        <p class="dbmaner-modal-desc">
          关联关系属于项目级结构，修改会同步影响项目下的所有数据库；原始 JSON 文件不会被修改。
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="关联类型" required>
              <a-select
                v-model:value="modal.relation"
                :options="relationTypeOptions"
                :disabled="modal.busy"
                @change="clearError"
              />
            </a-form-item>
            <a-form-item label="关系图名称">
              <a-input
                v-model:value="modal.diagram"
                :maxlength="LIMITS.relationDiagram"
                placeholder="例如：默认关系图"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="源分组" required>
              <a-select
                v-model:value="modal.sourceGroupId"
                :options="relationGroupOptions"
                show-search
                option-filter-prop="label"
                placeholder="选择源分组"
                :disabled="modal.busy"
                @change="handleRelationSourceGroupChange"
              />
            </a-form-item>
            <a-form-item label="目标分组" required>
              <a-select
                v-model:value="modal.targetGroupId"
                :options="relationGroupOptions"
                show-search
                option-filter-prop="label"
                placeholder="选择目标分组"
                :disabled="modal.busy"
                @change="handleRelationTargetGroupChange"
              />
            </a-form-item>
            <a-form-item label="源表" required>
              <a-select
                v-model:value="modal.sourceTable"
                :options="relationSourceTables"
                show-search
                option-filter-prop="label"
                placeholder="选择源表"
                :disabled="modal.busy"
                @change="handleRelationSourceTableChange"
              />
            </a-form-item>
            <a-form-item label="目标表" required>
              <a-select
                v-model:value="modal.targetTable"
                :options="relationTargetTables"
                show-search
                option-filter-prop="label"
                placeholder="选择目标表"
                :disabled="modal.busy"
                @change="handleRelationTargetTableChange"
              />
            </a-form-item>
            <a-form-item label="源字段" required>
              <a-select
                v-model:value="modal.sourceField"
                :options="relationSourceFields"
                show-search
                option-filter-prop="label"
                placeholder="选择源字段"
                :disabled="modal.busy"
                @change="clearError"
              />
            </a-form-item>
            <a-form-item label="目标字段" required>
              <a-select
                v-model:value="modal.targetField"
                :options="relationTargetFields"
                show-search
                option-filter-prop="label"
                placeholder="选择目标字段"
                :disabled="modal.busy"
                @change="clearError"
              />
            </a-form-item>
          </div>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '新增关联' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Delete relation -->
      <template v-else-if="modal.type === 'delete-relation'">
        <h2 class="dbmaner-modal-title">删除关联关系？</h2>
        <p class="dbmaner-modal-desc">
          确定要删除关联关系「<strong>{{ modal.sourceTable }}.{{ modal.sourceField }}</strong>
          → <strong>{{ modal.targetTable }}.{{ modal.targetField }}</strong>」<template v-if="modal.relationType">（{{ modal.relationType }}）</template>吗？该操作会同步影响项目下的所有数据库，原始 JSON 文件不会被修改。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
        <div class="dbmaner-modal-actions">
          <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
          <a-button danger :loading="modal.busy" @click="onDeleteRelation">
            <template #icon><DeleteOutlined /></template>
            删除关联
          </a-button>
        </div>
      </template>

      <!-- Delete field -->
      <template v-else-if="modal.type === 'delete-field'">
        <h2 class="dbmaner-modal-title">删除字段？</h2>
        <p class="dbmaner-modal-desc">
          确定要从数据表「<strong>{{ modal.tableKey }}</strong>」中删除字段「<strong>{{ modal.fieldKey }}</strong><template v-if="modal.fieldName">（{{ modal.fieldName }}）</template>」吗？该操作会同步影响项目下的所有数据库，原始 JSON 文件不会被修改。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
        <div class="dbmaner-modal-actions">
          <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
          <a-button danger :loading="modal.busy" @click="onDeleteField">
            <template #icon><DeleteOutlined /></template>
            删除字段
          </a-button>
        </div>
      </template>

      <!-- Create / edit group -->
      <template v-else-if="modal.type === 'group-form'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'edit' ? '编辑分组' : '新建分组' }}</h2>
        <p class="dbmaner-modal-desc">
          {{
            modal.mode === 'edit'
              ? '修改分组名称会同步影响当前项目的所有数据库；分组 ID 与其中的数据表保持不变，原始 JSON 文件不会被修改。'
              : '新分组会加入当前项目的所有数据库，可在编辑或新建数据表时选择该分组；原始 JSON 文件不会被修改。'
          }}
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <a-form-item label="分组名称" required>
            <a-input
              v-model:value="modal.name"
              autofocus
              :maxlength="LIMITS.groupName"
              placeholder="例如：巡检业务"
              :disabled="modal.busy"
              @input="clearError"
            />
            <div class="modal-hint">必填，最长 {{ LIMITS.groupName }} 个字符，同一项目内分组名称不能重复。</div>
          </a-form-item>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '创建分组' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Add / edit index -->
      <template v-else-if="modal.type === 'index-form'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'edit' ? '编辑索引' : '新增索引' }}</h2>
        <p class="dbmaner-modal-desc">
          索引属于项目级表结构，修改会同步影响项目下的所有数据库；原始 JSON 文件不会被修改。
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="索引名" required>
              <a-input
                v-model:value="modal.key"
                autofocus
                :maxlength="LIMITS.fieldKey"
                placeholder="例如：IDX_ORDER_CREATED"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="显示名称（可选）">
              <a-input
                v-model:value="modal.caption"
                :maxlength="LIMITS.tableName"
                placeholder="索引说明名称"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="索引类型" class="span-2">
              <a-checkbox v-model:checked="modal.unique" :disabled="modal.busy" @change="clearError">
                唯一索引
              </a-checkbox>
            </a-form-item>
            <a-form-item label="备注" class="span-2">
              <a-input
                v-model:value="modal.comment"
                :maxlength="LIMITS.fieldComment"
                placeholder="索引备注（可选）"
                :disabled="modal.busy"
                @input="clearError"
              />
            </a-form-item>
          </div>
          <div class="props-editor">
            <div class="props-editor-title">索引字段（按顺序）</div>
            <div v-for="(row, index) in modal.fields" :key="index" class="prop-row">
              <a-select
                v-model:value="row.key"
                :options="indexFieldOptions"
                show-search
                option-filter-prop="label"
                placeholder="选择字段"
                :disabled="modal.busy"
                @change="clearError"
              />
              <a-select
                v-model:value="row.order"
                style="width: 110px"
                :options="[{ value: 'A', label: '升序' }, { value: 'D', label: '降序' }]"
                :disabled="modal.busy"
                @change="clearError"
              />
              <a-button type="text" danger :disabled="modal.busy" @click="removeIndexField(index)">
                <template #icon><DeleteOutlined /></template>
              </a-button>
            </div>
            <a-button size="small" :disabled="modal.busy" @click="addIndexField">+ 添加索引字段</a-button>
          </div>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '新增索引' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Add / edit dictionary -->
      <template v-else-if="modal.type === 'dict-form'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'edit' ? '编辑数据字典' : '新增数据字典' }}</h2>
        <p class="dbmaner-modal-desc">数据字典用于维护字段的枚举取值，字段可绑定字典；修改会保存到项目并在导出 JSON 时写回。</p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="字典代码" required>
              <a-input v-model:value="modal.defKey" autofocus :maxlength="LIMITS.fieldKey" placeholder="例如：OrderStatus" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
            <a-form-item label="字典名称">
              <a-input v-model:value="modal.defName" :maxlength="LIMITS.fieldName" placeholder="例如：订单状态" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
            <a-form-item label="说明" class="span-2">
              <a-input v-model:value="modal.intro" :maxlength="LIMITS.fieldComment" placeholder="字典说明（可选）" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
          </div>
          <div class="props-editor">
            <div class="props-editor-title">字典条目</div>
            <div v-for="(item, index) in modal.items" :key="index" class="dict-item-row">
              <a-input v-model:value="item.defKey" placeholder="条目代码" :maxlength="LIMITS.fieldKey" :disabled="modal.busy" @input="clearError" />
              <a-input v-model:value="item.defName" placeholder="条目名称" :maxlength="LIMITS.fieldName" :disabled="modal.busy" @input="clearError" />
              <a-input v-model:value="item.parentKey" placeholder="父条目（可选）" :maxlength="LIMITS.fieldKey" :disabled="modal.busy" @input="clearError" />
              <a-input v-model:value="item.sort" placeholder="排序" :maxlength="LIMITS.fieldLength" style="width: 80px" :disabled="modal.busy" @input="clearError" />
              <a-checkbox v-model:checked="item.enabled" :disabled="modal.busy" @change="clearError">启用</a-checkbox>
              <a-button type="text" danger :disabled="modal.busy" @click="removeDictItem(index)">
                <template #icon><DeleteOutlined /></template>
              </a-button>
              <a-input v-model:value="item.intro" class="dict-item-intro" placeholder="条目描述（可选）" :maxlength="LIMITS.fieldComment" :disabled="modal.busy" @input="clearError" />
            </div>
            <a-button size="small" :disabled="modal.busy" @click="addDictItem">+ 添加条目</a-button>
          </div>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '创建字典' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Add / edit domain -->
      <template v-else-if="modal.type === 'domain-form'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'edit' ? '编辑数据域' : '新增数据域' }}</h2>
        <p class="dbmaner-modal-desc">数据域把同一业务含义的字段统一到某个基础类型，并按各数据库类型映射物理数据类型。</p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="数据域代码" required>
              <a-input v-model:value="modal.defKey" autofocus :maxlength="LIMITS.fieldKey" placeholder="例如：DefaultString" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
            <a-form-item label="显示名称" required>
              <a-input v-model:value="modal.defName" :maxlength="LIMITS.fieldName" placeholder="例如：默认字串" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
            <a-form-item label="基础数据类型" class="span-2">
              <a-select
                v-model:value="modal.applyFor"
                :options="dataTypeOptions"
                allow-clear
                show-search
                option-filter-prop="label"
                placeholder="选择基础数据类型"
                :disabled="modal.busy"
                @change="clearError"
              />
            </a-form-item>
            <a-form-item label="长度">
              <a-input v-model:value="modal.len" :maxlength="LIMITS.fieldLength" placeholder="例如：255（可留空）" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
            <a-form-item label="精度 / 小数位">
              <a-input v-model:value="modal.scale" :maxlength="LIMITS.fieldLength" placeholder="可留空" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
          </div>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '创建数据域' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Add / edit basic data type -->
      <template v-else-if="modal.type === 'datatype-form'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'edit' ? '编辑基础数据类型' : '新增基础数据类型' }}</h2>
        <p class="dbmaner-modal-desc">为基础数据类型配置各数据库方言下的物理类型（数据库列来自项目 profile.dataTypeSupports）。</p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="类型代码" required>
              <a-input v-model:value="modal.defKey" autofocus :maxlength="LIMITS.fieldKey" placeholder="例如：string" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
            <a-form-item label="显示名称">
              <a-input v-model:value="modal.defName" :maxlength="LIMITS.fieldName" placeholder="例如：字串" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
          </div>
          <div class="props-editor">
            <div class="props-editor-title">数据库物理类型映射</div>
            <div v-if="typeSupports.length">
              <div v-for="support in typeSupports" :key="support.id" class="prop-row">
                <span class="props-key" :title="support.id">{{ support.defKey }}</span>
                <a-input
                  v-model:value="modal.types[support.id]"
                  :maxlength="LIMITS.fieldType"
                  :placeholder="`${support.defKey} 下的物理类型`"
                  :disabled="modal.busy"
                  @input="clearError"
                />
              </div>
            </div>
            <span v-else class="dash">当前模型没有配置数据库类型（profile.dataTypeSupports）。</span>
          </div>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '创建类型' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Add / edit view -->
      <template v-else-if="modal.type === 'view-form'">
        <h2 class="dbmaner-modal-title">{{ modal.mode === 'edit' ? '编辑多表透视' : '新增多表透视' }}</h2>
        <p class="dbmaner-modal-desc">多表透视通过从多张数据表挑选字段组合成逻辑视图；修改会保存到项目并在导出 JSON 时写回 views。</p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="多表透视代码" required>
              <a-input v-model:value="modal.defKey" autofocus :maxlength="LIMITS.fieldKey" placeholder="例如：STUDENT_EXAM" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
            <a-form-item label="显示名称">
              <a-input v-model:value="modal.defName" :maxlength="LIMITS.fieldName" placeholder="例如：学生考试" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
            <a-form-item label="说明" class="span-2">
              <a-input v-model:value="modal.comment" :maxlength="LIMITS.fieldComment" placeholder="说明（可选）" :disabled="modal.busy" @input="clearError" />
            </a-form-item>
          </div>
          <div class="props-editor">
            <div class="props-editor-title">视图字段</div>
            <div v-for="(row, index) in modal.fields" :key="index" class="view-field-row">
              <a-select
                :value="row.refEntity"
                :options="viewTableOptions"
                show-search
                option-filter-prop="label"
                placeholder="来源表"
                :disabled="modal.busy"
                @change="(value) => handleViewFieldTableChange(index, value)"
              />
              <a-select
                v-model:value="row.refEntityField"
                :options="viewFieldOptions(row.refEntity)"
                show-search
                option-filter-prop="label"
                placeholder="来源字段"
                :disabled="modal.busy"
                @change="clearError"
              />
              <a-input v-model:value="row.defKey" placeholder="视图字段代码" :maxlength="LIMITS.fieldKey" :disabled="modal.busy" @input="clearError" />
              <a-input v-model:value="row.defName" placeholder="显示名称" :maxlength="LIMITS.fieldName" :disabled="modal.busy" @input="clearError" />
              <a-button type="text" danger :disabled="modal.busy" @click="removeViewField(index)">
                <template #icon><DeleteOutlined /></template>
              </a-button>
            </div>
            <a-button size="small" :disabled="modal.busy" @click="addViewField">+ 添加视图字段</a-button>
          </div>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
          <div class="dbmaner-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '创建多表透视' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Delete index -->
      <template v-else-if="modal.type === 'delete-index'">
        <h2 class="dbmaner-modal-title">删除索引？</h2>
        <p class="dbmaner-modal-desc">
          确定要删除数据表「<strong>{{ modal.tableKey }}</strong>」的索引「<strong>{{ modal.indexKey }}</strong>」吗？该操作会同步影响项目下的所有数据库；原始 JSON 文件不会被修改。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
        <div class="dbmaner-modal-actions">
          <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
          <a-button danger :loading="modal.busy" @click="onDeleteIndex">
            <template #icon><DeleteOutlined /></template>
            删除索引
          </a-button>
        </div>
      </template>

      <!-- Delete project-level model asset -->
      <template v-else-if="modal.type === 'delete-asset'">
        <h2 class="dbmaner-modal-title">删除{{ modal.label }}？</h2>
        <p class="dbmaner-modal-desc">
          确定要删除{{ modal.label }}「<strong>{{ modal.assetName }}</strong>」吗？该操作会同步影响项目下的数据库展示；原始 JSON 文件不会被修改。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
        <div class="dbmaner-modal-actions">
          <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
          <a-button danger :loading="modal.busy" @click="onDeleteAsset">
            <template #icon><DeleteOutlined /></template>
            删除
          </a-button>
        </div>
      </template>

      <!-- Delete table -->
      <template v-else-if="modal.type === 'delete-table'">
        <h2 class="dbmaner-modal-title">删除数据表？</h2>
        <p class="dbmaner-modal-desc">
          确定要从项目「<strong>{{ modal.projectName }}</strong>」中删除数据表「<strong>{{ modal.tableKey }}</strong><template v-if="modal.tableName">（{{ modal.tableName }}）</template>」吗<template v-if="modal.groupName">，所属分组「{{ modal.groupName }}」</template>？该表的字段、索引会一并移除，并同步影响该项目下的所有数据库；原始 JSON 文件不会被修改。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbmaner-modal-alert" />
        <div class="dbmaner-modal-actions">
          <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
          <a-button danger :loading="modal.busy" @click="onDeleteTable">
            <template #icon><DeleteOutlined /></template>
            删除表
          </a-button>
        </div>
      </template>
    </div>
  </a-modal>
</template>

<style scoped>
.dbmaner-modal-title { font-size: 20px; font-weight: 650; margin: 4px 0 8px; }
.dbmaner-modal-desc { color: var(--muted); font-size: 13px; margin: 0 0 18px; line-height: 1.65; }
.dbmaner-modal-alert { margin-bottom: 14px; }
.dbmaner-modal-actions { display: flex; justify-content: flex-end; gap: 10px; margin-top: 16px; }
.field-constraints { display: flex; align-items: center; gap: 18px; flex-wrap: wrap; min-height: 34px; }
.props-editor { display: flex; flex-direction: column; gap: 8px; }
.props-editor-title { font-size: 12px; font-weight: 600; color: var(--muted); margin-bottom: 2px; }
.prop-row { display: flex; align-items: center; gap: 8px; }
.prop-row > :first-child { flex: 0 0 150px; }
.prop-row > .ant-input { flex: 1; }
.dict-item-row { display: grid; grid-template-columns: 1fr 1fr 1fr 80px auto auto; gap: 6px; align-items: center; }
.dict-item-intro { grid-column: 1 / -1; }
.view-field-row { display: grid; grid-template-columns: 1fr 1fr 1fr 1fr auto; gap: 6px; align-items: center; }
</style>
