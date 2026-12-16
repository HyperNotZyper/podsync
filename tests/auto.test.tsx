import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { demoDevice } from "../src/dev/fixtures";
import type { DeviceInfo } from "../src/lib/types";
import { renderApp } from "./render";

const called = (mock: { calls: { command: string }[] }, command: string) =>
  mock.calls.some((c) => c.command === command);

describe("Automatic detection", () => {
  it("offers the new albums when the iPod is there, and writes nothing until Sync", async () => {
    const { user, mock } = await renderApp("home");
    const notice = await screen.findByText(/new album.* ready to sync/);
    expect(notice).toHaveTextContent("IPOD is connected: 1 new album ready to sync.");
    expect(called(mock, "plan_sync")).toBe(false);

    await user.click(screen.getByRole("button", { name: "Sync" }));
    const sheet = await screen.findByRole("dialog");
    expect(await within(sheet).findByText("Ready to sync")).toBeInTheDocument();
    expect(called(mock, "run_sync")).toBe(false);
    expect(mock.calls.find((c) => c.command === "plan_sync")?.args.albumIds).toEqual(["src-norah"]);
  });

  it("notices an iPod being plugged in and removed", async () => {
    const { mock } = await renderApp("device", { device: false });
    expect(await screen.findByText("Mount your iPod to sync.")).toBeInTheDocument();
    act(() => mock.emit("devices-changed", [demoDevice]));
    expect(await screen.findByRole("heading", { name: "IPOD" })).toBeInTheDocument();
    act(() => mock.emit("devices-changed", []));
    expect(await screen.findByText("Mount your iPod to sync.")).toBeInTheDocument();
  });

  it("does not sync by itself when the option is off", async () => {
    const { mock } = await renderApp("home", { device: false });
    act(() => mock.emit("devices-changed", [demoDevice]));
    await screen.findByText(/ready to sync/);
    expect(called(mock, "plan_sync")).toBe(false);
    expect(called(mock, "run_sync")).toBe(false);
    expect(called(mock, "eject")).toBe(false);
  });

  it("syncs and ejects after plugging in when both options are on", async () => {
    const { mock } = await renderApp("home", {
      device: false,
      settings: { autoSync: true, autoEject: true },
    });
    act(() => mock.emit("devices-changed", [demoDevice]));
    await waitFor(() => expect(called(mock, "run_sync")).toBe(true));
    await waitFor(() => expect(called(mock, "eject")).toBe(true));
  });

  it("syncs without ejecting when only automatic sync is on", async () => {
    const { mock } = await renderApp("home", { device: false, settings: { autoSync: true } });
    act(() => mock.emit("devices-changed", [demoDevice]));
    await waitFor(() => expect(called(mock, "run_sync")).toBe(true));
    expect(await screen.findByText("Sync finished")).toBeInTheDocument();
    expect(called(mock, "eject")).toBe(false);
  });

  it("does not sync an iPod that was already connected at the start", async () => {
    const { mock } = await renderApp("home", { settings: { autoSync: true, autoEject: true } });
    await screen.findByText(/ready to sync/);
    expect(called(mock, "run_sync")).toBe(false);
  });

  it("lets you choose between several iPods and remembers the choice by id", async () => {
    const second: DeviceInfo = {
      ...demoDevice,
      root: "/run/media/demo/OTHER",
      name: "OTHER",
      id: "fw:0A",
    };
    const { user, mock } = await renderApp("home", { device: false });
    act(() => mock.emit("devices-changed", [demoDevice, second]));
    const sheet = await screen.findByRole("dialog", { name: "Choose an iPod" });
    await user.click(within(sheet).getByRole("button", { name: /OTHER/ }));
    await waitFor(() =>
      expect(mock.calls.find((c) => c.command === "remember_ipod")?.args).toEqual({
        root: "/run/media/demo/OTHER",
        id: "fw:0A",
      }),
    );
  });

  it("uses the iPod from last time when several are connected", async () => {
    const second: DeviceInfo = {
      ...demoDevice,
      root: "/run/media/demo/OTHER",
      name: "OTHER",
      id: "fw:0A",
    };
    const { mock } = await renderApp("device", {
      device: false,
      settings: { lastIpodId: "fw:0A" },
    });
    act(() => mock.emit("devices-changed", [demoDevice, second]));
    expect(await screen.findByRole("heading", { name: "OTHER" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("shows a problem when the iPod could not be mounted", async () => {
    const { mock } = await renderApp("home", { device: false });
    act(() =>
      mock.emit("mount-failed", {
        device: "/dev/sdb2",
        message: "Could not mount the iPod (/dev/sdb2).",
      }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not mount the iPod");
  });
});

describe("Music folders", () => {
  it("offers the folders it found on the first start and scans the ones you pick", async () => {
    const { user, mock } = await renderApp("sync", {
      settings: { sourceDirs: [], sourcesChosen: false },
    });
    const sheet = await screen.findByRole("dialog", { name: "Music folders" });
    expect(await within(sheet).findByText(/412 music files · 9.8 GB/)).toBeInTheDocument();
    expect(called(mock, "scan_source")).toBe(false);
    await user.click(within(sheet).getByRole("checkbox", { name: /Tidal downloads/ }));
    await user.click(within(sheet).getByRole("button", { name: "Use 2 folders" }));
    await waitFor(() =>
      expect(mock.calls.find((c) => c.command === "scan_source")?.args.roots).toEqual([
        "/home/demo/Muziek",
        "/home/demo/Muziek/Tidal",
      ]),
    );
  });

  it("tells an iPod that was already connected about the music chosen afterwards", async () => {
    const { user } = await renderApp("home", {
      settings: { sourceDirs: [], sourcesChosen: false },
    });
    const sheet = await screen.findByRole("dialog", { name: "Music folders" });
    await user.click(await within(sheet).findByRole("button", { name: "Use 1 folder" }));
    expect(await screen.findByText(/ready to sync/)).toBeInTheDocument();
  });

  it("rescans quietly when the watcher reports a change", async () => {
    const { mock } = await renderApp("sync");
    await screen.findByRole("button", { name: "High Times" });
    const before = mock.calls.filter((c) => c.command === "scan_source").length;
    act(() => mock.emit("sources-changed", null));
    await waitFor(() =>
      expect(mock.calls.filter((c) => c.command === "scan_source").length).toBe(before + 1),
    );
  });
});
