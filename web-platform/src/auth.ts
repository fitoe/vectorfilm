import type { AuthUser, Env } from "./types";

export async function sha256Hex(input: string): Promise<string> {
  const data = new TextEncoder().encode(input);
  const hash = await crypto.subtle.digest("SHA-256", data);
  return Array.from(new Uint8Array(hash))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

export function randomToken(prefix: string, bytes = 24): string {
  const arr = new Uint8Array(bytes);
  crypto.getRandomValues(arr);
  const hex = Array.from(arr)
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
  return `${prefix}_${hex}`;
}

export function randomUserCode(): string {
  const chars = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
  const arr = new Uint8Array(4);
  crypto.getRandomValues(arr);
  const code = Array.from(arr)
    .map((b) => chars[b % chars.length])
    .join("");
  return `VF-${code}`;
}

/**
 * Resolves the authenticated creator from `Authorization: Bearer vf_...`.
 * Falls back to the demo creator when `allowDemoFallback` is true (MVP Studio browsing).
 */
export async function resolveAuthUser(
  env: Env,
  authHeader: string | undefined,
  allowDemoFallback = false
): Promise<AuthUser | null> {
  if (authHeader && authHeader.toLowerCase().startsWith("bearer ")) {
    const raw = authHeader.slice(7).trim();
    if (raw.length >= 12) {
      const hash = await sha256Hex(raw);
      const row = await env.DB.prepare(
        `SELECT t.id as token_id, t.scopes, u.id, u.handle, u.display_name, u.role, u.credits
         FROM api_tokens t
         JOIN users u ON u.id = t.user_id
         WHERE t.token_hash = ? AND t.revoked_at IS NULL`
      )
        .bind(hash)
        .first<{
          token_id: string;
          scopes: string;
          id: string;
          handle: string;
          display_name: string;
          role: string;
          credits: number;
        }>();

      if (row) {
        const now = Math.floor(Date.now() / 1000);
        await env.DB.prepare("UPDATE api_tokens SET last_used_at = ? WHERE id = ?")
          .bind(now, row.token_id)
          .run();
        return {
          id: row.id,
          handle: row.handle,
          display_name: row.display_name,
          role: row.role,
          credits: row.credits,
          scopes: row.scopes.split(",").map((s) => s.trim()).filter(Boolean),
        };
      }
    }
    return null;
  }

  if (allowDemoFallback) {
    const demo = await env.DB.prepare(
      "SELECT id, handle, display_name, role, credits FROM users WHERE id = 'usr_official'"
    ).first<{ id: string; handle: string; display_name: string; role: string; credits: number }>();
    if (demo) {
      return {
        ...demo,
        scopes: ["read", "create", "publish", "packs:write"],
      };
    }
  }
  return null;
}

export function hasScope(user: AuthUser, required: string): boolean {
  return user.scopes.includes("*") || user.scopes.includes(required);
}
