import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { album, ipodLibrary, track } from "../src/dev/fixtures";
import type { LowerPlan, LowerReport } from "../src/lib/types";
import { renderApp } from "./render";

const songs = [1, 2].map((n) =>
  track({
    path: `/run/media/demo/IPOD/Music/Hires/0${n} Song ${n}.flac`,
    fileName: `0${n} Song ${n}.flac`,
    title: `Song ${n}`,
    track: n,
    sampleRate: 96000,
    bitDepth: 24,
  }),
);
const hires = album({
  id: "ipod-hires",
  title: "Hires",
  tracks: songs,
  status: "onIpod",
  folder: "Hires",
  issues: [{ kind: "converted", severity: "notice", message: "converted", tracks: [] }],
});

const plan: LowerPlan = {
  subject: "Hires",
  items: songs.map((s) => ({
    ipod: s.path,
    original: `/home/demo/Music/Hires/${s.fileName}`,
    rel: `/Music/Hires/${s.fileName}`,
    fileName: s.fileName,
    line: "Convert to 16-bit/48 kHz FLAC (from 24-bit/96 kHz, with dither)",
    sizeNow: 60_000_000,
    sizeAfter: 20_000_000,
  })),
  noOriginal: [],
  alreadyLight: [],
  sizeNow: 120_000_000,
  sizeAfter: 40_000_000,
  summary: "2 songs, about 40.0 MB afterwards (now 120.0 MB)",
};

describe("Lower quality to save battery", () => {
  it("shows what, how many and the size first, and builds from the originals only after Lower quality", async () => {
    const report: LowerReport = {
      subject: "Hires",
      done: 2,
      total: 2,
      cancelled: false,
      errors: [],
      bytesBefore: 120_000_000,
      bytesAfter: 40_000_000,
    };
    const { user, mock } = await renderApp("library", {
      handlers: {
        scan_ipod: () => ({ ...ipodLibrary(), albums: [hires], trackCount: 2 }),
        plan_lower_quality: () => plan,
        apply_lower_quality: () => report,
      },
    });
    await user.click(await screen.findByRole("button", { name: "Hires" }));
    await user.click(await screen.findByRole("button", { name: /Lower quality to save battery/ }));
    const dialog = await screen.findByRole("dialog", { name: "Lower quality to save battery" });
    expect(await within(dialog).findAllByText(/from 24-bit\/96 kHz, with dither/)).toHaveLength(2);
    expect(dialog).toHaveTextContent("2 songs, about 40.0 MB afterwards (now 120.0 MB)");
    expect(dialog).toHaveTextContent(/made from your originals in the music folder/);
    expect(mock.calls.some((c) => c.command === "apply_lower_quality")).toBe(false);

    await user.click(within(dialog).getByRole("button", { name: "Lower quality" }));
    await waitFor(() =>
      expect(mock.calls.find((c) => c.command === "apply_lower_quality")?.args).toMatchObject({
        albumId: "ipod-hires",
        paths: [],
      }),
    );
    expect(
      await screen.findByText(/Lowered the quality of 2 songs of “Hires”, 80 MB smaller/),
    ).toBeInTheDocument();
  });

  it("says when an original is missing and does not offer to rebuild from the iPod copy", async () => {
    const { user } = await renderApp("library", {
      handlers: {
        scan_ipod: () => ({ ...ipodLibrary(), albums: [hires], trackCount: 2 }),
        plan_lower_quality: () => ({
          ...plan,
          items: [],
          noOriginal: ["01 Song 1.flac"],
          summary: "0 songs",
        }),
      },
    });
    await user.click(await screen.findByRole("button", { name: "Hires" }));
    await user.click(await screen.findByRole("button", { name: /Lower quality to save battery/ }));
    const dialog = await screen.findByRole("dialog", { name: "Lower quality to save battery" });
    expect(
      await within(dialog).findByText(/never rebuilds from the copy on the iPod/),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Lower quality" })).toBeDisabled();
  });
});
