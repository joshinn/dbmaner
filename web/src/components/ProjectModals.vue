<script setup>
import { computed } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { InfoCircleOutlined, DeleteOutlined } from '@ant-design/icons-vue';
import {
  closeModal,
  confirmDeleteDatabase,
  confirmDeleteProject,
  confirmDeleteTable,
  store,
  submitDatabaseForm,
  submitDatabaseInfo,
  submitTableForm,
} from '../store';
import { dbUrl, engineOption, ENGINE_OPTIONS, projectUrl, tableUrl } from '../utils';

const route = useRoute();
const router = useRouter();
const modal = computed(() => store.modal);
const isOpen = computed(() => Boolean(store.modal));

const tableGroups = computed(() => {
  const db = store.project.data?.databases?.find((item) => item.id === modal.value?.databaseId);
  return db?.groups || [];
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
  await submitDatabaseInfo(({ projectId, databaseId }) => {
    if (route.params.pid === projectId && route.params.dbId !== databaseId) {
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
    case 'database-form':
      return onDatabaseForm();
    case 'database-info':
      return onDatabaseInfo();
    case 'table-form':
      return onTableForm();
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
    :width="modal?.type === 'database-info' || modal?.type === 'table-form' ? 580 : 460"
    :destroy-on-close="true"
    centered
    @cancel="closeModal"
  >
    <div v-if="modal" class="dbv-modal">
      <!-- Remove project -->
      <template v-if="modal.type === 'delete-project'">
        <h2 class="dbv-modal-title">移除项目？</h2>
        <p class="dbv-modal-desc">
          确定要从本地项目库移除「<strong>{{ modal.projectName }}</strong>」吗？该项目的模型文件与导入记录将被删除，此操作无法撤销。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbv-modal-alert" />
        <div class="dbv-modal-actions">
          <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
          <a-button danger :loading="modal.busy" @click="onDeleteProject">
            <template #icon><DeleteOutlined /></template>
            移除项目
          </a-button>
        </div>
      </template>

      <!-- Add / edit database name -->
      <template v-else-if="modal.type === 'database-form'">
        <h2 class="dbv-modal-title">{{ modal.mode === 'edit' ? '编辑数据库名称' : '新增数据库' }}</h2>
        <p class="dbv-modal-desc">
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
              maxlength="80"
              placeholder="输入数据库名称"
              :disabled="modal.busy"
              @input="clearError"
            />
          </a-form-item>
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbv-modal-alert" />
          <div class="dbv-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">
              {{ modal.mode === 'edit' ? '保存' : '添加数据库' }}
            </a-button>
          </div>
        </a-form>
      </template>

      <!-- Delete database -->
      <template v-else-if="modal.type === 'delete-database'">
        <h2 class="dbv-modal-title">删除数据库？</h2>
        <p class="dbv-modal-desc">
          确定要从项目「<strong>{{ modal.projectName }}</strong>」中删除数据库「<strong>{{ modal.databaseName }}</strong>」吗？该项目的全部数据表会保留，原始 JSON 文件不会被修改。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbv-modal-alert" />
        <div class="dbv-modal-actions">
          <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
          <a-button danger :loading="modal.busy" @click="onDeleteDatabase">
            <template #icon><DeleteOutlined /></template>
            删除数据库
          </a-button>
        </div>
      </template>

      <!-- Edit full database info -->
      <template v-else-if="modal.type === 'database-info'">
        <h2 class="dbv-modal-title">编辑数据库信息</h2>
        <p class="dbv-modal-desc">
          修改数据库名称、引擎与连接信息。字段类型会按所选引擎重新映射；选择「逻辑模型」时不绑定真实连接。
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <div class="modal-form-grid">
            <a-form-item label="数据库名称" required>
              <a-input
                v-model:value="modal.name"
                autofocus
                maxlength="80"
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
                maxlength="255"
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
                maxlength="128"
                placeholder="例如：hpms"
                :disabled="modal.busy || modal.engineKey === 'generic'"
                @input="clearError"
              />
            </a-form-item>
            <a-form-item label="JDBC 驱动" class="span-2">
              <a-input
                v-model:value="modal.driver"
                maxlength="255"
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
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbv-modal-alert" />
          <div class="dbv-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">保存</a-button>
          </div>
        </a-form>
      </template>

      <!-- Create table -->
      <template v-else-if="modal.type === 'table-form'">
        <h2 class="dbv-modal-title">新建表</h2>
        <p class="dbv-modal-desc">
          新表会加入当前项目的所有数据库，创建后表内暂无字段。原始 JSON 文件不会被修改。
        </p>
        <a-form layout="vertical" @submit.prevent="submitActive">
          <a-form-item label="表名" required>
            <a-input
              v-model:value="modal.key"
              autofocus
              maxlength="64"
              placeholder="例如：inspection_report"
              :disabled="modal.busy"
              @input="clearError"
            />
            <div class="modal-hint">必填，最长 64 个字符，只能包含字母、数字、下划线、连字符或 $。</div>
          </a-form-item>
          <a-form-item label="显示名称（可选）">
            <a-input
              v-model:value="modal.name"
              maxlength="80"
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
          <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbv-modal-alert" />
          <div class="dbv-modal-actions">
            <a-button :disabled="modal.busy" @click="closeModal">取消</a-button>
            <a-button type="primary" :loading="modal.busy" @click="submitActive">创建表</a-button>
          </div>
        </a-form>
      </template>

      <!-- Delete table -->
      <template v-else-if="modal.type === 'delete-table'">
        <h2 class="dbv-modal-title">删除数据表？</h2>
        <p class="dbv-modal-desc">
          确定要从项目「<strong>{{ modal.projectName }}</strong>」中删除数据表「<strong>{{ modal.tableKey }}</strong><template v-if="modal.tableName">（{{ modal.tableName }}）</template>」吗<template v-if="modal.groupName">，所属分组「{{ modal.groupName }}」</template>？该表的字段、索引会一并移除，并同步影响该项目下的所有数据库；原始 JSON 文件不会被修改。
        </p>
        <a-alert v-if="modal.error" type="error" :message="modal.error" show-icon class="dbv-modal-alert" />
        <div class="dbv-modal-actions">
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
.dbv-modal-title { font-size: 20px; font-weight: 650; margin: 4px 0 8px; }
.dbv-modal-desc { color: var(--muted); font-size: 13px; margin: 0 0 18px; line-height: 1.65; }
.dbv-modal-alert { margin-bottom: 14px; }
.dbv-modal-actions { display: flex; justify-content: flex-end; gap: 10px; margin-top: 16px; }
</style>
