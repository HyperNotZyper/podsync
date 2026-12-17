import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { demoDevice } from "../src/dev/fixtures";
import { renderApp } from "./render";

describe("Device", () => {
  it("shows the iPod and its health checks", async () => {
    await renderApp("device");
    expect(await screen.findByRole("heading", { name: "IPOD" })).toBeInTheDocument();
    expect(screen.getByText("/run/media/demo/IPOD")).toBeInTheDocument();
    expect(screen.getByText("FAT32")).toBeInTheDocument();
    const checks = await screen.findByRole("list", { name: "Health checks" });
    expect(await within(checks).findByText("Codec, FLAC and Folder Sync")).toBeInTheDocument();
    expect(within(checks).getByText("Artwork database")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Eject safely" })).toBeInTheDocument();
    expect(screen.getByText(/Folder Sync imports the music/)).toBeInTheDocument();
  });

  it("renames ArtworkDB only after confirmation", async () => {
    const { user, mock } = await renderApp("device");
    const fixButton = async () => {
      const checks = await screen.findByRole("list", { name: "Health checks" });
      const item = (await within(checks).findByText("Artwork database")).closest("li");
      return within(item as HTMLElement).getByRole("button", { name: "Fix" });
    };
    await user.click(await fixButton());
    const sheet = await screen.findByRole("dialog");
    expect(sheet).toHaveTextContent(/iTunes .* no longer show/);
    expect(mock.calls.some((c) => c.command === "run_fix")).toBe(false);

    await user.click(within(sheet).getByRole("button", { name: "Cancel" }));
    expect(mock.calls.some((c) => c.command === "run_fix")).toBe(false);
    // Wait for the first sheet to finish leaving, or the next lookup can find it again.
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await user.click(await fixButton());
    const again = await screen.findByRole("dialog");
    await user.click(within(again).getByRole("button", { name: "Rename to ArtworkDB.bak" }));
    const fix = mock.calls.find((c) => c.command === "run_fix");
    expect(fix?.args).toEqual({ root: "/run/media/demo/IPOD", action: "rename-artworkdb" });
  });

  it("ejects the iPod", async () => {
    const { user, mock } = await renderApp("device");
    await user.click(await screen.findByRole("button", { name: "Eject safely" }));
    expect(await screen.findByText(/Ejected\. Unplug the iPod/)).toBeInTheDocument();
    expect(mock.calls.some((c) => c.command === "eject")).toBe(true);
  });

  it("opens the iPod folder chosen by hand last time", async () => {
    await renderApp("device", {
      device: false,
      settings: { lastIpod: "/home/demo/ipod-copy" },
      handlers: {
        device_info: (a) => ({ ...demoDevice, root: a.root, name: "ipod-copy", device: null }),
      },
    });
    expect(await screen.findByRole("heading", { name: "ipod-copy" })).toBeInTheDocument();
  });

  it("asks to mount the iPod when there is none", async () => {
    await renderApp("device", { device: false });
    expect(await screen.findByRole("button", { name: "Choose iPod…" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Eject safely" })).not.toBeInTheDocument();
  });

  it("lists every extension and warns about music whose extension is missing", async () => {
    const row = (id: string, name: string, installed: boolean, songs = 0) => ({
      id,
      name,
      file: `${id}.rvx`,
      neededFor: `needed for ${id}`,
      installed,
      simulated: false,
      songs,
    });
    await renderApp("device", {
      handlers: {
        extension_status: () => ({
          rows: [
            row("folder-sync", "Folder Sync", true),
            row("codec", "Codec (shared library)", false),
            row("flac", "FLAC", true),
            row("hires-wav", "Hi-Res WAV/AIFF", false, 4),
          ],
          simulation: { missing: [], unknown: [], validIds: [] },
        }),
      },
    });
    const list = await screen.findByRole("list", { name: "RepriseOS extensions" });
    expect(within(list).getByText("FLAC").closest("li")).toHaveTextContent("Installed");
    expect(within(list).getByText("Hi-Res WAV/AIFF").closest("li")).toHaveTextContent("Missing");
    expect(screen.getByText(/4 songs need the Hi-Res WAV\/AIFF extension/)).toBeInTheDocument();
    expect(
      screen.getByText(/Codec is missing although a format extension is installed/),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Simulating missing extensions/)).toBeNull();
  });

  it("shows a yellow banner while missing extensions are simulated", async () => {
    await renderApp("device", {
      handlers: {
        extension_status: () => ({
          rows: [
            {
              id: "opus",
              name: "Opus",
              file: "opus.rvx",
              neededFor: "needed for Opus files",
              installed: false,
              simulated: true,
              songs: 0,
            },
          ],
          simulation: { missing: ["opus"], unknown: [], validIds: [] },
        }),
      },
    });
    expect(await screen.findByText(/Simulating missing extensions: opus/)).toBeInTheDocument();
    expect(screen.getByText(/Missing \(simulated\)/)).toBeInTheDocument();
  });
});
