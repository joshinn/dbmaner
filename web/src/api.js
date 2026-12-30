export class ApiError extends Error {
  constructor(message, status) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
}

function connectionError() {
  return new ApiError('无法连接到本地服务，请确认 dbManer 仍在运行。', 0);
}

async function parseBody(response) {
  try {
    return await response.json();
  } catch (_error) {
    return null;
  }
}

function errorFrom(response, body) {
  const message = (body && typeof body.error === 'string' && body.error) || '';
  return new ApiError(message || `请求失败（HTTP ${response.status}）`, response.status);
}

export async function apiGet(url) {
  let response;
  try {
    response = await fetch(url, {
      headers: { Accept: 'application/json' },
      cache: 'no-store',
    });
  } catch (_error) {
    throw connectionError();
  }
  const body = await parseBody(response);
  if (!response.ok) throw errorFrom(response, body);
  if (!body) throw new ApiError('服务返回了无法解析的数据。', response.status);
  return body;
}

export async function apiDelete(url) {
  let response;
  try {
    response = await fetch(url, {
      method: 'DELETE',
      headers: { Accept: 'application/json' },
    });
  } catch (_error) {
    throw connectionError();
  }
  const body = await parseBody(response);
  if (!response.ok) throw errorFrom(response, body);
  return body;
}

export async function apiJson(method, url, payload) {
  let response;
  try {
    response = await fetch(url, {
      method,
      headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
      body: JSON.stringify(payload),
    });
  } catch (_error) {
    throw connectionError();
  }
  const body = await parseBody(response);
  if (!response.ok) throw errorFrom(response, body);
  if (!body) throw new ApiError('服务返回了无法解析的数据。', response.status);
  return body;
}

export async function apiDownload(url) {
  let response;
  try {
    response = await fetch(url, {
      headers: { Accept: 'application/json' },
      cache: 'no-store',
    });
  } catch (_error) {
    throw connectionError();
  }
  if (!response.ok) {
    const body = await parseBody(response);
    throw errorFrom(response, body);
  }
  return response.blob();
}

export async function apiUploadProject(file) {
  const name = file && file.name ? file.name : '未命名项目.json';
  let response;
  try {
    response = await fetch(`/api/projects/import?filename=${encodeURIComponent(name)}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
      body: file,
    });
  } catch (_error) {
    throw connectionError();
  }
  const body = await parseBody(response);
  if (!response.ok) {
    let message = body && typeof body.error === 'string' ? body.error : '';
    if (!message && response.status === 413) {
      message = '文件过大，单个文件最大支持 32 MB。';
    }
    throw errorFrom(response, message ? { error: message } : body);
  }
  if (!body) throw new ApiError('服务返回了无法解析的数据。', response.status);
  return body;
}

export function errorMessage(error, fallback = '操作失败，请稍后重试。') {
  return error && error.message ? error.message : fallback;
}
