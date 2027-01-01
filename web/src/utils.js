// Fallback values used only if /api/meta cannot be loaded.  The backend is the
// single source of truth; applyServerMeta replaces these at startup.
export const ENGINE_OPTIONS = [
  { key: 'mysql', label: 'MySQL', driver: 'com.mysql.cj.jdbc.Driver' },
  { key: 'gbase', label: 'GBase 8s', driver: 'com.gbasedbt.jdbc.Driver' },
  { key: 'oracle', label: 'Oracle', driver: 'oracle.jdbc.OracleDriver' },
  { key: 'postgresql', label: 'PostgreSQL', driver: 'org.postgresql.Driver' },
  { key: 'sqlserver', label: 'SQL Server', driver: 'com.microsoft.sqlserver.jdbc.SQLServerDriver' },
  { key: 'dm', label: '达梦 DM', driver: 'dm.jdbc.driver.DmDriver' },
  { key: 'gaussdb', label: 'GaussDB', driver: 'com.huawei.gaussdb.jdbc.Driver' },
  { key: 'kingbase', label: 'KingbaseES', driver: 'com.kingbase8.Driver' },
  { key: 'sqlite', label: 'SQLite', driver: 'org.sqlite.JDBC' },
  { key: 'db2', label: 'IBM Db2', driver: 'com.ibm.db2.jcc.DB2Driver' },
  { key: 'maxcompute', label: 'MaxCompute', driver: 'com.aliyun.odps.jdbc.OdpsDriver' },
  { key: 'hive', label: 'Hive', driver: 'org.apache.hive.jdbc.HiveDriver' },
  { key: 'doris', label: 'Apache Doris', driver: 'com.mysql.cj.jdbc.Driver' },
  { key: 'generic', label: '逻辑模型', driver: '' },
];

export const LIMITS = {
  filename: 160,
  projectName: 80,
  projectDescription: 300,
  databaseName: 80,
  tableKey: 64,
  tableName: 80,
  groupName: 80,
  fieldKey: 64,
  fieldName: 80,
  fieldType: 64,
  fieldLength: 32,
  fieldComment: 300,
  fieldDefault: 200,
  relationLabel: 32,
  relationDiagram: 80,
  host: 255,
  database: 128,
  driver: 255,
};

export function applyServerMeta(meta) {
  if (!meta) return;
  if (Array.isArray(meta.engines) && meta.engines.length) {
    ENGINE_OPTIONS.splice(
      0,
      ENGINE_OPTIONS.length,
      ...meta.engines.map((engine) => ({
        key: engine.key,
        label: engine.label,
        driver: engine.defaultDriver || '',
      }))
    );
  }
  if (meta.limits && typeof meta.limits === 'object') {
    Object.assign(LIMITS, meta.limits);
  }
}

export const FIELD_DATA_TYPE_OPTIONS = [
  'VARCHAR',
  'VARCHAR2',
  'NVARCHAR',
  'CHAR',
  'NCHAR',
  'TEXT',
  'LONGTEXT',
  'MEDIUMTEXT',
  'CLOB',
  'INT',
  'INTEGER',
  'BIGINT',
  'SMALLINT',
  'TINYINT',
  'DECIMAL',
  'NUMERIC',
  'NUMBER',
  'FLOAT',
  'DOUBLE',
  'REAL',
  'BOOLEAN',
  'BIT',
  'DATE',
  'TIME',
  'DATETIME',
  'TIMESTAMP',
  'BLOB',
  'BINARY',
  'VARBINARY',
  'JSON',
  'JSONB',
  'UUID',
  'XML',
  'ENUM',
];

export function engineOption(key, fallbackLabel = '') {
  return (
    ENGINE_OPTIONS.find((option) => option.key === key) || {
      key,
      label: fallbackLabel || key || '未知引擎',
      driver: '',
    }
  );
}

export function normalize(value) {
  return String(value == null ? '' : value).toLowerCase().trim();
}

export function formatCount(value) {
  const number = Number(value || 0);
  return Number.isFinite(number) ? number.toLocaleString('zh-CN') : String(value || 0);
}

export function pad2(value) {
  return String(value).padStart(2, '0');
}

function parseDateParts(raw) {
  const match = String(raw || '')
    .trim()
    .match(/^(\d{4})[-/](\d{1,2})[-/](\d{1,2})(?:[ T](\d{1,2}):(\d{1,2})(?::(\d{1,2}))?)?/);
  if (!match) return null;
  return {
    year: match[1],
    month: pad2(match[2]),
    day: pad2(match[3]),
    hour: match[4] != null ? pad2(match[4]) : null,
    minute: match[5] != null ? pad2(match[5]) : null,
  };
}

export function formatDate(raw) {
  const parts = parseDateParts(raw);
  return parts ? `${parts.year}-${parts.month}-${parts.day}` : String(raw || '—');
}

export function formatDateTime(raw) {
  const parts = parseDateParts(raw);
  if (!parts) return String(raw || '—');
  const date = `${parts.year}-${parts.month}-${parts.day}`;
  return parts.hour != null ? `${date} ${parts.hour}:${parts.minute}` : date;
}

export function formatTimestamp(value) {
  if (value == null || value === '') return '—';
  const text = String(value);
  if (typeof value === 'number' || /^\d{10,}$/.test(text)) {
    const date = new Date(Number(value));
    if (!Number.isNaN(date.getTime())) {
      return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())} ${pad2(
        date.getHours()
      )}:${pad2(date.getMinutes())}`;
    }
  }
  return formatDateTime(value);
}

export function engineClassFor(key) {
  const slug = String(key || 'generic')
    .toLowerCase()
    .replace(/[^a-z0-9_-]/g, '');
  return `engine--${slug || 'generic'}`;
}

export function projectUrl(projectId) {
  return `/projects/${encodeURIComponent(projectId)}`;
}

export function dbUrl(projectId, dbId) {
  return `/projects/${encodeURIComponent(projectId)}/databases/${encodeURIComponent(dbId)}`;
}

export function tableUrl(projectId, dbId, tableKey) {
  return `/projects/${encodeURIComponent(projectId)}/databases/${encodeURIComponent(
    dbId
  )}/tables/${encodeURIComponent(tableKey)}`;
}

export function findTable(db, key) {
  for (const group of db?.groups || []) {
    for (const table of group.tables || []) {
      if (table.key === key) return table;
    }
  }
  return null;
}

export function findTableGroup(db, key) {
  for (const group of db?.groups || []) {
    if ((group.tables || []).some((table) => table.key === key)) return group;
  }
  return null;
}

export function relatedRelations(db, tableKey) {
  return (db?.relations || []).filter(
    (relation) => relation.sourceTable === tableKey || relation.targetTable === tableKey
  );
}

export function filterTree(db, rawQuery) {
  const query = normalize(rawQuery);
  const result = [];
  for (const group of db?.groups || []) {
    const groupHit = query !== '' && normalize(group.name).includes(query);
    const tables = [];
    for (const table of group.tables || []) {
      if (!query) {
        tables.push({ table, fieldMatch: null });
        continue;
      }
      const tableHit = [table.key, table.name, table.comment].some((value) =>
        normalize(value).includes(query)
      );
      if (groupHit || tableHit) {
        tables.push({ table, fieldMatch: null });
        continue;
      }
      const field = (table.fields || []).find((candidate) =>
        [
          candidate.key,
          candidate.name,
          candidate.comment,
          candidate.displayType,
          candidate.baseType,
          candidate.domainKey,
          candidate.domainName,
        ].some((value) => normalize(value).includes(query))
      );
      if (field) tables.push({ table, fieldMatch: field });
    }
    if (!query || tables.length > 0) result.push({ group, tables });
  }
  return result;
}

export function filterFields(fields, rawQuery) {
  const query = normalize(rawQuery);
  if (!query) return fields || [];
  return (fields || []).filter((field) =>
    [
      field.key,
      field.name,
      field.comment,
      field.displayType,
      field.baseType,
      field.domainKey,
      field.domainName,
      field.defaultValue,
      field.primaryKey ? '主键 primary key' : '',
      field.notNull ? '非空 not null' : '',
      field.autoIncrement ? '自增 auto increment' : '',
    ].some((value) => normalize(value).includes(query))
  );
}

export function typeTitle(field) {
  const parts = [];
  if (field.baseType) parts.push(`基础类型：${field.baseType}`);
  if (field.length) {
    parts.push(`长度：${field.length}${field.scale ? `，精度：${field.scale}` : ''}`);
  }
  if (field.typeOrigin === 'domain' && (field.domainKey || field.domainName)) {
    parts.push(
      `继承自数据域：${field.domainName || field.domainKey}${
        field.domainKey ? `（${field.domainKey}）` : ''
      }`
    );
  }
  return parts.join(' · ') || '未定义类型';
}

export async function copyText(text) {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch (_error) {
    // Fall through to the legacy path.
  }
  try {
    const textarea = document.createElement('textarea');
    textarea.value = text;
    textarea.setAttribute('readonly', '');
    textarea.style.position = 'fixed';
    textarea.style.top = '0';
    textarea.style.left = '0';
    textarea.style.opacity = '0';
    document.body.appendChild(textarea);
    textarea.focus();
    textarea.select();
    const ok = document.execCommand('copy');
    textarea.remove();
    return ok;
  } catch (_error) {
    return false;
  }
}

export function charLength(value) {
  return Array.from(String(value == null ? '' : value)).length;
}

export function historyDateKey(value) {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return '未知日期';
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
}

/**
 * Groups history entries by their local calendar date while preserving the
 * original order of both groups and entries.
 */
export function groupHistoryByDate(entries) {
  const groups = [];
  const byDate = new Map();
  for (const entry of entries || []) {
    const date = historyDateKey(entry?.time);
    let group = byDate.get(date);
    if (!group) {
      group = { date, entries: [] };
      byDate.set(date, group);
      groups.push(group);
    }
    group.entries.push(entry);
  }
  return groups;
}
