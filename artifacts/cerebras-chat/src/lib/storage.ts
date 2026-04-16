const SESSION_ACTIVE_KEY = "cerebras_active_session_id";

export function loadActiveSessionId(): number | null {
  const v = sessionStorage.getItem(SESSION_ACTIVE_KEY);
  return v ? Number(v) : null;
}

export function saveActiveSessionId(id: number | null): void {
  if (id === null) sessionStorage.removeItem(SESSION_ACTIVE_KEY);
  else sessionStorage.setItem(SESSION_ACTIVE_KEY, String(id));
}
