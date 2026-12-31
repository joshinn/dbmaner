import assert from 'node:assert/strict';
import test from 'node:test';
import {
  applyServerMeta,
  charLength,
  dbUrl,
  ENGINE_OPTIONS,
  formatCount,
  LIMITS,
  projectUrl,
  tableUrl,
} from '../src/utils.js';

test('route helpers encode ids and table keys', () => {
  assert.equal(projectUrl('p 1'), '/projects/p%201');
  assert.equal(dbUrl('p/1', 'db?2'), '/projects/p%2F1/databases/db%3F2');
  assert.equal(
    tableUrl('p1', 'db1', 'a/b'),
    '/projects/p1/databases/db1/tables/a%2Fb'
  );
});

test('charLength counts code points and formatting stays stable', () => {
  assert.equal(charLength(''), 0);
  assert.equal(charLength('abc'), 3);
  assert.equal(charLength('巡检项目'), 4);
  assert.equal(formatCount(12345), '12,345');
});

test('applyServerMeta replaces engine catalog and limits', () => {
  const originalEngines = ENGINE_OPTIONS.map((engine) => ({ ...engine }));
  const originalLimits = { ...LIMITS };
  applyServerMeta({
    engines: [
      { key: 'demo', label: 'Demo', defaultDriver: 'demo.Driver' },
    ],
    limits: { projectName: 42 },
  });
  assert.deepEqual(ENGINE_OPTIONS, [
    { key: 'demo', label: 'Demo', driver: 'demo.Driver' },
  ]);
  assert.equal(LIMITS.projectName, 42);
  applyServerMeta({ engines: originalEngines, limits: originalLimits });
  assert.equal(LIMITS.projectName, 80);
});
