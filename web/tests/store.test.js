import assert from 'node:assert/strict';
import test, { afterEach, beforeEach } from 'node:test';
import {
  applyProjectPayload,
  dismissImport,
  importFiles,
  loadHome,
  openTableEditModal,
  openTableFormModal,
  store,
  submitTableEdit,
  submitTableForm,
} from '../src/store.js';

const originalFetch = globalThis.fetch;

function respondWith(handler) {
  const calls = [];
  globalThis.fetch = async (url, options = {}) => {
    calls.push({ url: String(url), options });
    return handler(String(url), options);
  };
  return calls;
}

function jsonResponse(body, { ok = true, status = 200 } = {}) {
  return { ok, status, json: async () => body };
}

function projectPayload() {
  return {
    project: { id: 'p1', name: '项目一', description: '' },
    databases: [
      {
        id: 'db1',
        name: '主库',
        engine: 'MySQL',
        engineKey: 'mysql',
        host: 'localhost',
        port: 3306,
        database: 'app',
        endpoint: 'localhost:3306/app',
        tableCount: 1,
        fieldCount: 2,
        groupCount: 1,
        groups: [
          {
            id: 'g1',
            name: '默认分组',
            tables: [
              {
                id: 't1',
                key: 'orders',
                name: '订单',
                comment: '订单表',
                groupId: 'g1',
                properties: [{ key: 'engine', value: 'InnoDB' }],
                fields: [],
              },
            ],
          },
        ],
        relations: [],
      },
    ],
    dictionaries: [],
    domains: [],
    dataTypes: [],
    views: [],
    typeSupports: [],
  };
}

function loadPayload(payload) {
  store.project = { status: 'ready', id: payload.project.id, data: payload, error: '', notFound: false };
  applyProjectPayload(payload);
}

beforeEach(() => {
  dismissImport();
  store.project = { status: 'idle', id: null, data: null, error: '', notFound: false };
  store.home = { status: 'idle', projects: [], error: '' };
  store.projectCache.clear();
  store.modal = null;
  store.ui.search = '';
  store.ui.collapsedGroups = new Set();
  store.ui.searchCollapsedGroups = new Set();
  store.ui.searchRootCollapsed = false;
  store.ui.rootCollapsed = false;
});

afterEach(() => {
  globalThis.fetch = originalFetch;
});

test('applyProjectPayload caches the payload and merges database briefs into the home list', () => {
  store.home = {
    status: 'ready',
    projects: [
      { id: 'p1', name: '项目一', databaseCount: 0, databases: [] },
      { id: 'p2', name: '项目二', databaseCount: 0, databases: [] },
    ],
    error: '',
  };
  store.project = { status: 'loading', id: 'p1', data: null, error: '', notFound: false };

  const payload = projectPayload();
  applyProjectPayload(payload);

  assert.equal(store.project.status, 'ready');
  assert.equal(store.project.data.project.id, 'p1');
  assert.equal(store.projectCache.get('p1').project.name, '项目一');

  const merged = store.home.projects.find((project) => project.id === 'p1');
  assert.equal(merged.name, '项目一');
  assert.equal(merged.databaseCount, 1);
  assert.equal(merged.databases[0].id, 'db1');
  assert.equal(merged.databases[0].groupCount, 1);
  assert.equal('groups' in merged.databases[0], false);

  const untouched = store.home.projects.find((project) => project.id === 'p2');
  assert.deepEqual(untouched, { id: 'p2', name: '项目二', databaseCount: 0, databases: [] });
});

test('loadHome stores projects returned by the API', async () => {
  const calls = respondWith(() =>
    jsonResponse({ projects: [{ id: 'p1', name: '项目一' }] })
  );

  await loadHome();

  assert.equal(store.home.status, 'ready');
  assert.deepEqual(store.home.projects, [{ id: 'p1', name: '项目一' }]);
  assert.equal(calls[0].url, '/api/projects');
});

test('loadHome reports the connection error when the service is unreachable', async () => {
  globalThis.fetch = async () => {
    throw new TypeError('fetch failed');
  };

  await loadHome();

  assert.equal(store.home.status, 'error');
  assert.match(store.home.error, /无法连接到本地服务/);
  assert.deepEqual(store.home.projects, []);
});

test('importFiles counts created, duplicate and failed files then refreshes the list', async () => {
  const calls = respondWith((url) => {
    if (url.startsWith('/api/projects/import?filename=')) {
      const filename = decodeURIComponent(url.split('filename=')[1]);
      if (filename === 'a.json') {
        return jsonResponse({ created: true, project: { id: 'a' } }, { status: 201 });
      }
      if (filename === 'b.json') {
        return jsonResponse({ created: false, project: { id: 'a' } });
      }
      return jsonResponse({ error: '文件格式不正确' }, { ok: false, status: 400 });
    }
    if (url === '/api/projects') {
      return jsonResponse({ projects: [{ id: 'a', name: 'A' }] });
    }
    throw new Error(`unexpected request: ${url}`);
  });

  await importFiles([{ name: 'a.json' }, { name: 'b.json' }, { name: 'c.json' }]);

  const job = store.importJob;
  assert.equal(job.finished, true);
  assert.equal(job.active, false);
  assert.equal(job.imported, 1);
  assert.equal(job.duplicates, 1);
  assert.equal(job.errors.length, 1);
  assert.equal(job.errors[0].file, 'c.json');
  assert.match(job.errors[0].message, /文件格式不正确/);
  assert.equal(store.home.status, 'ready');
  assert.deepEqual(store.home.projects, [{ id: 'a', name: 'A' }]);
  assert.equal(calls.filter((call) => call.url.startsWith('/api/projects/import')).length, 3);
});

test('submitTableForm rejects invalid table keys before calling the API', async () => {
  const payload = projectPayload();
  loadPayload(payload);
  const calls = respondWith(() => jsonResponse(payload));
  openTableFormModal(payload.databases[0]);
  store.modal.key = 'bad key';

  await submitTableForm();

  assert.equal(calls.length, 0);
  assert.match(store.modal.error, /表名只能包含/);
});

test('submitTableForm posts the new table and applies the returned project', async () => {
  const payload = projectPayload();
  loadPayload(payload);
  const created = projectPayload();
  const calls = respondWith(() => jsonResponse(created, { status: 201 }));
  openTableFormModal(payload.databases[0]);
  store.modal.key = 'audit_log';
  store.modal.name = ' 审计日志 ';

  let doneArg = null;
  await submitTableForm((arg) => {
    doneArg = arg;
  });

  const request = calls.find((call) => call.url === '/api/projects/p1/tables');
  assert.ok(request, 'expected a POST to the tables endpoint');
  assert.equal(request.options.method, 'POST');
  assert.deepEqual(JSON.parse(request.options.body), {
    key: 'audit_log',
    name: '审计日志',
    groupId: 'g1',
  });
  assert.equal(store.modal, null);
  assert.deepEqual(doneArg, {
    projectId: 'p1',
    databaseId: 'db1',
    key: 'audit_log',
    groupId: 'g1',
  });
});

test('submitTableEdit sends trimmed comment and properties in the PATCH payload', async () => {
  const payload = projectPayload();
  loadPayload(payload);
  const updated = projectPayload();
  const calls = respondWith(() => jsonResponse(updated));
  const db = payload.databases[0];
  openTableEditModal('p1', 'db1', db, db.groups[0].tables[0]);
  store.modal.comment = ' 订单主表 ';
  store.modal.properties = [
    { key: ' engine ', value: ' InnoDB ' },
    { key: '   ', value: 'ignored' },
  ];

  let doneArg = null;
  await submitTableEdit((arg) => {
    doneArg = arg;
  });

  const request = calls.find((call) => call.url === '/api/projects/p1/tables/orders');
  assert.ok(request, 'expected a PATCH to the table endpoint');
  assert.equal(request.options.method, 'PATCH');
  assert.deepEqual(JSON.parse(request.options.body), {
    key: 'orders',
    name: '订单',
    groupId: 'g1',
    comment: '订单主表',
    properties: [{ key: 'engine', value: 'InnoDB' }],
  });
  assert.equal(store.modal, null);
  assert.equal(doneArg.oldKey, 'orders');
  assert.equal(doneArg.key, 'orders');
});

test('submitTableEdit rejects duplicate property keys client-side', async () => {
  const payload = projectPayload();
  loadPayload(payload);
  const calls = respondWith(() => jsonResponse(payload));
  const db = payload.databases[0];
  openTableEditModal('p1', 'db1', db, db.groups[0].tables[0]);
  store.modal.properties = [
    { key: 'engine', value: 'InnoDB' },
    { key: ' Engine ', value: 'MyISAM' },
  ];

  await submitTableEdit();

  assert.equal(calls.length, 0);
  assert.match(store.modal.error, /重复/);
});
