// Helpers for the "check for updates" button on the project library page.

export const UPDATE_CHECK_INTERVAL_MS = 60 * 60 * 1000;
export const UPDATE_STATE_KEY = 'dbmaner:update-check';

export const PLATFORM_LABELS = { windows: 'Windows', macos: 'macOS', linux: 'Linux' };

/** True on the first check or when at least one hour has passed since the last check. */
export function shouldCheckForUpdate(lastCheckAt, now = Date.now()) {
  const parsed = Number(lastCheckAt);
  if (!Number.isFinite(parsed) || parsed <= 0) return true;
  return now - parsed >= UPDATE_CHECK_INTERVAL_MS;
}

export const ARCH_LABELS = { x86_64: 'x64', arm64: 'ARM64' };

export function normalizeVersion(raw) {
  return String(raw || '').trim().replace(/^v/i, '');
}

/** Compare two dotted version strings; returns 1 when a > b, -1 when a < b, 0 otherwise. */
export function compareVersions(a, b) {
  const parse = (value) =>
    normalizeVersion(value)
      .split(/[+-]/)[0]
      .split('.')
      .map((part) => {
        const parsed = Number.parseInt(part, 10);
        return Number.isFinite(parsed) ? parsed : 0;
      });
  const left = parse(a);
  const right = parse(b);
  const length = Math.max(left.length, right.length);
  for (let index = 0; index < length; index += 1) {
    const l = left[index] || 0;
    const r = right[index] || 0;
    if (l !== r) return l > r ? 1 : -1;
  }
  return 0;
}

export function platformLabel(os, arch) {
  const osLabel = PLATFORM_LABELS[os] || os || '';
  const archLabel = ARCH_LABELS[arch] || arch || '';
  return `${osLabel} ${archLabel}`.trim();
}

/** Asset names produced by the release workflow look like `dbManer-v0.2.0-windows-x86_64.exe`. */
export function assetSuffix(os, arch) {
  const extension = os === 'windows' ? 'exe' : os === 'macos' ? 'dmg' : 'tar.gz';
  return `-${os}-${arch}.${extension}`;
}

export function pickReleaseAsset(assets, os, arch) {
  const list = Array.isArray(assets) ? assets : [];
  const suffix = assetSuffix(os, arch).toLowerCase();
  return (
    list.find((asset) => String(asset?.name || '').toLowerCase().endsWith(suffix)) || null
  );
}

async function webglRenderer() {
  if (typeof document === 'undefined') return '';
  try {
    const canvas = document.createElement('canvas');
    const gl = canvas.getContext('webgl') || canvas.getContext('experimental-webgl');
    if (!gl) return '';
    const info = gl.getExtension('WEBGL_debug_renderer_info');
    return String(info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER) || '');
  } catch {
    return '';
  }
}

/** Detect browser platform / CPU architecture for choosing the release asset. */
export async function detectTarget(nav = typeof navigator !== 'undefined' ? navigator : null) {
  const ua = String(nav?.userAgent || '');
  const platform = String(nav?.userAgentData?.platform || nav?.platform || '');
  let os = 'linux';
  if (/win/i.test(platform) || /windows/i.test(ua)) os = 'windows';
  else if (/mac/i.test(platform) || /mac os x/i.test(ua)) os = 'macos';

  let arch = '';
  let fromClientHints = false;
  try {
    if (nav?.userAgentData?.getHighEntropyValues) {
      const high = await nav.userAgentData.getHighEntropyValues(['architecture', 'bitness']);
      if (high.architecture === 'arm') {
        arch = 'arm64';
        fromClientHints = true;
      } else if (high.architecture === 'x86') {
        arch = 'x86_64';
        fromClientHints = true;
      }
    }
  } catch {
    // Client hints may be unavailable (non-Chromium or insecure context).
  }
  if (!arch) {
    if (/arm64|aarch64/i.test(ua)) arch = 'arm64';
    else arch = 'x86_64';
  }
  // Safari / Firefox on Apple Silicon still report "Intel Mac OS X" in the UA string.
  if (!fromClientHints && os === 'macos' && arch === 'x86_64') {
    const renderer = await webglRenderer();
    if (/Apple (M\d|GPU)/i.test(renderer)) arch = 'arm64';
  }
  return { os, arch };
}
