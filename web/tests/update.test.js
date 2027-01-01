import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  assetSuffix,
  compareVersions,
  normalizeVersion,
  pickReleaseAsset,
  platformLabel,
  shouldCheckForUpdate,
  UPDATE_CHECK_INTERVAL_MS,
} from '../src/update.js';

test('normalizeVersion strips leading v', () => {
  assert.equal(normalizeVersion('v1.2.3'), '1.2.3');
  assert.equal(normalizeVersion('  V0.1.0 '), '0.1.0');
});

test('compareVersions orders numeric parts', () => {
  assert.equal(compareVersions('v0.2.0', '0.1.0'), 1);
  assert.equal(compareVersions('0.1.0', 'v0.1.0'), 0);
  assert.equal(compareVersions('0.1.0', '0.1.1'), -1);
  assert.equal(compareVersions('0.10.0', '0.9.9'), 1);
  assert.equal(compareVersions('1.0', '1.0.0'), 0);
});

test('pickReleaseAsset matches platform and cpu suffix', () => {
  const assets = [
    { name: 'dbManer-v0.2.0-windows-arm64.exe' },
    { name: 'dbManer-v0.2.0-windows-x86_64.exe' },
    { name: 'dbManer-v0.2.0-macos-arm64.dmg' },
    { name: 'dbManer-v0.2.0-macos-x86_64.dmg' },
    { name: 'dbManer-v0.2.0-linux-x86_64.tar.gz' },
  ];
  assert.equal(assetSuffix('windows', 'x86_64'), '-windows-x86_64.exe');
  assert.equal(assetSuffix('macos', 'arm64'), '-macos-arm64.dmg');
  assert.equal(pickReleaseAsset(assets, 'windows', 'x86_64').name, 'dbManer-v0.2.0-windows-x86_64.exe');
  assert.equal(pickReleaseAsset(assets, 'windows', 'arm64').name, 'dbManer-v0.2.0-windows-arm64.exe');
  assert.equal(pickReleaseAsset(assets, 'macos', 'arm64').name, 'dbManer-v0.2.0-macos-arm64.dmg');
  assert.equal(pickReleaseAsset(assets, 'macos', 'x86_64').name, 'dbManer-v0.2.0-macos-x86_64.dmg');
  assert.equal(pickReleaseAsset(assets, 'linux', 'arm64'), null);
  assert.equal(platformLabel('macos', 'arm64'), 'macOS ARM64');
});

test('shouldCheckForUpdate enforces a minimum one-hour interval', () => {
  const now = Date.UTC(2027, 0, 1, 12, 0, 0);
  assert.equal(UPDATE_CHECK_INTERVAL_MS, 60 * 60 * 1000);
  assert.equal(shouldCheckForUpdate(0, now), true);
  assert.equal(shouldCheckForUpdate(null, now), true);
  assert.equal(shouldCheckForUpdate(now - UPDATE_CHECK_INTERVAL_MS + 1, now), false);
  assert.equal(shouldCheckForUpdate(now - UPDATE_CHECK_INTERVAL_MS, now), true);
  assert.equal(shouldCheckForUpdate(now - UPDATE_CHECK_INTERVAL_MS * 2, now), true);
});
