let handlers = null;

export function registerToast(api) {
  handlers = api;
}

export function toastSuccess(content) {
  if (handlers) handlers.success(content, 2.4);
}

export function toastError(content) {
  if (handlers) handlers.error(content, 3);
}
