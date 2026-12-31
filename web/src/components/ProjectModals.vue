<script setup>
import { computed } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { InfoCircleOutlined, DeleteOutlined } from '@ant-design/icons-vue';
import {
  closeModal,
  confirmDeleteDatabase,
  confirmDeleteField,
  confirmDeleteProject,
  confirmDeleteRelation,
  confirmDeleteTable,
  store,
  submitDatabaseForm,
  submitDatabaseInfo,
  submitFieldForm,
  submitGroupForm,
  submitProjectForm,
  submitRelationForm,
  submitTableEdit,
  submitTableForm,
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
      modal?.type === 'field-form' || modal?.type === 'relation-form'
        ? 660
        : modal?.type === 'database-info' ||
            modal?.type === 'table-form' ||
            modal?.type === 'table-edit' ||
            modal?.type === 'project-form'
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
              ? '填写数据库名称、引擎与连接信息。字段类型会按所选引擎映射；选择「逻辑模型」时不绑定真实连接。'
              : '修改数据库名称、引擎与连接信息。字段类型会按所选引擎重新映射；选择「逻辑模型」时不绑定真实连接。'
          }}
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="数据库名称" required>
              <a-input
                v-model:value="modal.name"
                autofocus
                :maxlength="LIMITS.databaseName"
                placeholder="输入数据库名称"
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
</style>
