import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, type Mock, vi } from "vitest";
import { ExternalLink } from "../src/components/ui/ExternalLink";
import { createMockBackend } from "../src/dev/demoBackend";
import { setBackend } from "../src/lib/backend";
import { EXTERNAL_URLS, isAllowedExternalUrl } from "../src/lib/externalUrls";
import capabilityFile from "../src-tauri/capabilities/default.json";

describe("isAllowedExternalUrl", () => {
  it("accepts the fixed https links", () => {
    for (const url of Object.values(EXTERNAL_URLS)) expect(isAllowedExternalUrl(url)).toBe(true);
    expect(isAllowedExternalUrl("https://repriseos.com/extensions")).toBe(true);
  });

  it("refuses everything else", () => {
    for (const url of [
      "file:///etc/passwd",
      `${"java"}script:alert(1)`,
      "http://repriseos.com",
      "https://example.com",
      "https://repriseos.com.evil.example",
      "https://evil.example/repriseos.com",
      "https://repriseos.com@evil.example",
      "https://github.com/someone/else",
      "https://github.com/RepriseOS/installer-evil",
      "https://github.com:8443/RepriseOS/installer",
      "not a url",
      "",
    ]) {
      expect(isAllowedExternalUrl(url), url).toBe(false);
    }
  });
});

describe("ExternalLink", () => {
  let openUrl: Mock<(url: string) => Promise<void>>;
  beforeEach(() => {
    openUrl = vi.fn(async (_url: string) => undefined);
    setBackend({ ...createMockBackend(), openUrl });
  });

  it("opens the allowed URL through the backend", async () => {
    const user = userEvent.setup();
    render(<ExternalLink href={EXTERNAL_URLS.repriseos}>repriseos.com</ExternalLink>);
    await user.click(screen.getByRole("link", { name: "repriseos.com" }));
    expect(openUrl).toHaveBeenCalledWith("https://repriseos.com");
  });

  it("can be reached and activated with the keyboard", async () => {
    const user = userEvent.setup();
    render(<ExternalLink href={EXTERNAL_URLS.installer}>Installer</ExternalLink>);
    await user.tab();
    expect(screen.getByRole("link", { name: "Installer" })).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(openUrl).toHaveBeenCalledWith(EXTERNAL_URLS.installer);
  });

  it("refuses a URL that is not allowed", async () => {
    const user = userEvent.setup();
    render(
      <>
        <ExternalLink href="file:///etc/passwd">a</ExternalLink>
        <ExternalLink href={`${"java"}script:alert(1)`}>b</ExternalLink>
        <ExternalLink href="https://example.com">c</ExternalLink>
      </>,
    );
    for (const name of ["a", "b", "c"]) {
      await user.click(screen.getByText(name));
    }
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("shows the address and a Copy button when opening fails", async () => {
    openUrl.mockRejectedValueOnce(new Error("no browser"));
    const user = userEvent.setup();
    render(<ExternalLink href={EXTERNAL_URLS.repriseos}>repriseos.com</ExternalLink>);
    await user.click(screen.getByRole("link", { name: "repriseos.com" }));
    expect(await screen.findByText(/Could not open the link\. Copy it instead:/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Copy" }));
    expect(await screen.findByRole("button", { name: "Copied" })).toBeInTheDocument();
    expect(await navigator.clipboard.readText()).toBe("https://repriseos.com");
  });
});

describe("backend capability", () => {
  it("allows exactly the hosts and repos of the frontend allowlist", () => {
    const capability = capabilityFile as {
      permissions: Array<string | { identifier: string; allow?: Array<{ url: string }> }>;
    };
    const opener = capability.permissions.find(
      (p) => typeof p !== "string" && p.identifier === "opener:allow-open-url",
    );
    const urls = (typeof opener === "object" ? (opener.allow ?? []) : []).map((a) => a.url);
    expect(urls.every((u) => u.startsWith("https://"))).toBe(true);
    for (const url of Object.values(EXTERNAL_URLS)) {
      expect(
        urls.some((u) => u === url || (u.endsWith("/*") && url.startsWith(u.slice(0, -1)))),
        url,
      ).toBe(true);
    }
    expect(urls.some((u) => u === "https://github.com/*")).toBe(false);
  });
});
