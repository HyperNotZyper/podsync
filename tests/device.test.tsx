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
  });

  it("has exactly one Eject button, in the iPod card at the top", async () => {
    await renderApp("device");
    const heading = await screen.findByRole("heading", { name: "IPOD" });
    const buttons = await screen.findAllByRole<HTMLButtonElement>("button", { name: "Eject iPod" });
    const eject = buttons[0] as HTMLButtonElement;
    expect(buttons).toHaveLength(1);
    const card = heading.closest(".app-well") as HTMLElement;
    expect(within(card).getByRole("button", { name: "Eject iPod" })).toBe(eject);
    expect(within(card).getByText("Mounted at")).toBeInTheDocument();
    // Same row as the name, not in the health checks.
    const checks = await screen.findByRole("list", { name: "Health checks" });
    expect(within(checks).queryByRole("button", { name: /Eject/ })).toBeNull();
    // Reachable with the keyboard.
    eject.focus();
    expect(eject).toHaveFocus();
  });

  it("disables Eject while a task runs and says why", async () => {
    await renderApp("device");
    const { runTask } = await import("../src/lib/store");
    let finish: () => void = () => undefined;
    const running = runTask(
      "Syncing albums",
      () =>
        new Promise<void>((resolve) => {
          finish = resolve;
        }),
    );
    expect(await screen.findByRole("button", { name: "Eject iPod" })).toBeDisabled();
    expect(screen.getByText(/Wait until “Syncing albums” has finished/)).toBeInTheDocument();
    finish();
    await running;
    await waitFor(() => expect(screen.getByRole("button", { name: "Eject iPod" })).toBeEnabled());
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
    await user.click(await screen.findByRole("button", { name: "Eject iPod" }));
    expect(await screen.findByText(/Safe to unplug the iPod\./)).toBeInTheDocument();
    expect(await screen.findByText("iPod disconnected.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Eject iPod" })).toBeNull();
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
    expect(screen.queryByRole("button", { name: "Eject iPod" })).not.toBeInTheDocument();
  });

  it("lists every extension and warns about music whose extension is missing", async () => {
    const row = (id: string, name: string, installed: boolean, onIpod = 0, inMusic = 0) => ({
      id,
      name,
      file: `${id}.rvx`,
      neededFor: `needed for ${id}`,
      installed,
      simulated: false,
      onIpod,
      inMusic,
    });
    await renderApp("device", {
      handlers: {
        extension_status: () => ({
          rows: [
            row("folder-sync", "Folder Sync", true),
            row("codec", "Codec (shared library)", false),
            row("flac", "FLAC", true),
            row("hires-wav", "Hi-Res WAV/AIFF", false, 4, 142),
          ],
          musicScanned: true,
          simulation: { missing: [], unknown: [], validIds: [] },
        }),
      },
    });
    const list = await screen.findByRole("list", { name: "RepriseOS extensions" });
    expect(within(list).getByText("FLAC").closest("li")).toHaveTextContent("Installed");
    expect(within(list).getByText("Hi-Res WAV/AIFF").closest("li")).toHaveTextContent("Missing");
    expect(
      screen.getByText(/4 songs on this iPod need the Hi-Res WAV\/AIFF extension/),
    ).toBeInTheDocument();
    // Two separate numbers, each saying where it comes from; never one mixed total.
    expect(within(list).getByText("Hi-Res WAV/AIFF").closest("li")).toHaveTextContent(
      "4 on this iPod · 142 in your music folder",
    );
    expect(
      screen.getByText(/Codec is missing although a format extension is installed/),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Simulating missing extensions/)).toBeNull();
  });

  it("counts again after Check again and never keeps the numbers of the old scan", async () => {
    let round = 0;
    const rows = (onIpod: number) => [
      {
        id: "flac",
        name: "FLAC",
        file: "flac.rvx",
        neededFor: "needed for .flac files",
        installed: true,
        simulated: false,
        onIpod,
        inMusic: 142,
      },
    ];
    const { user } = await renderApp("device", {
      handlers: {
        extension_status: () => ({
          rows: rows(round++ === 0 ? 7 : 0),
          musicScanned: true,
          simulation: { missing: [], unknown: [], validIds: [] },
        }),
      },
    });
    const list = await screen.findByRole("list", { name: "RepriseOS extensions" });
    expect(list).toHaveTextContent("7 on this iPod · 142 in your music folder");
    await user.click(screen.getByRole("button", { name: "Check again" }));
    await waitFor(() =>
      expect(screen.getByRole("list", { name: "RepriseOS extensions" })).toHaveTextContent(
        "0 on this iPod · 142 in your music folder",
      ),
    );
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
              onIpod: 0,
              inMusic: 0,
            },
          ],
          musicScanned: false,
          simulation: { missing: ["opus"], unknown: [], validIds: [] },
        }),
      },
    });
    expect(await screen.findByText(/Simulating missing extensions: opus/)).toBeInTheDocument();
    expect(screen.getByText(/Missing \(simulated\)/)).toBeInTheDocument();
  });

  it("offers Mount for an iPod that is found but not mounted, and mounts only on the click", async () => {
    const { user, mock } = await renderApp("device", {
      device: false,
      handlers: {
        udisks_status: () => ({
          supported: true,
          available: true,
          ipods: [{ drive: "/drives/ipod", model: "iPod", device: "/dev/sdb2", mountedAt: null }],
          hint: null,
        }),
      },
    });
    expect(await screen.findByText(/iPod found but not mounted/)).toBeInTheDocument();
    expect(mock.calls.some((c) => c.command === "mount_ipod_now")).toBe(false);
    await user.click(screen.getByRole("button", { name: "Mount" }));
    await waitFor(() =>
      expect(mock.calls.find((c) => c.command === "mount_ipod_now")?.args).toEqual({
        drive: "/drives/ipod",
      }),
    );
  });

  it("shows a refusal from the system as a message", async () => {
    const { user } = await renderApp("device", {
      device: false,
      handlers: {
        udisks_status: () => ({
          supported: true,
          available: true,
          ipods: [{ drive: "/d", model: "iPod", device: "/dev/sdb2", mountedAt: null }],
          hint: null,
        }),
        mount_ipod_now: () => {
          throw "Your system did not allow this (polkit: no). PodSync never asks for administrator rights.";
        },
      },
    });
    await user.click(await screen.findByRole("button", { name: "Mount" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /never asks for administrator rights/,
    );
  });

  it("hides Mount and Eject and says why when udisks2 is not there", async () => {
    await renderApp("device", {
      handlers: {
        udisks_status: () => ({
          supported: true,
          available: false,
          ipods: [],
          hint: "udisks2 is not available (no bus). Install and start udisks2 to mount and eject the iPod.",
        }),
      },
    });
    expect(
      await screen.findByText(/Install and start udisks2 to eject the iPod/),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Eject iPod" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Mount" })).toBeNull();
  });

  it("saves the Mount my iPod automatically setting", async () => {
    const { user, mock } = await renderApp("device");
    const box = await screen.findByRole("checkbox", { name: "Mount my iPod automatically" });
    expect(box).toBeChecked();
    await user.click(box);
    await waitFor(() =>
      expect(mock.calls.find((c) => c.command === "save_settings")?.args).toMatchObject({
        settings: { autoMount: false },
      }),
    );
  });
});
