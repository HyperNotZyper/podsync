/** The only addresses PodSync opens in the system browser. Keep in step with
 * `src-tauri/capabilities/default.json`, which enforces the same list in the backend. */
export const EXTERNAL_URLS = {
  repriseos: "https://repriseos.com",
  installer: "https://github.com/RepriseOS/installer",
  installerReleases: "https://github.com/RepriseOS/installer/releases",
  extensions: "https://github.com/RepriseOS/extensions",
  podsync: "https://github.com/HyperNotZyper/podsync",
} as const;

const ALLOWED: ReadonlyArray<{ host: string; path: string }> = [
  { host: "repriseos.com", path: "/" },
  { host: "github.com", path: "/RepriseOS/installer" },
  { host: "github.com", path: "/RepriseOS/extensions" },
  { host: "github.com", path: "/HyperNotZyper/podsync" },
];

/** True only for https links to the fixed allowlist (no credentials, no other port). */
export function isAllowedExternalUrl(value: string): boolean {
  let url: URL;
  try {
    url = new URL(value);
  } catch {
    return false;
  }
  if (url.protocol !== "https:" || url.username || url.password || url.port) return false;
  return ALLOWED.some(
    ({ host, path }) =>
      url.hostname === host &&
      (path === "/" ||
        url.pathname === path ||
        url.pathname === `${path}/` ||
        url.pathname.startsWith(`${path}/`)),
  );
}
