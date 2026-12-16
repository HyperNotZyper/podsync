import { describe, expect, it } from "vitest";
import { etaText, progressLabel } from "../src/lib/format";
import type { SyncProgress } from "../src/lib/types";

const base: SyncProgress = {
  phase: "tags",
  file: "",
  index: 4,
  count: 22,
  bytesDone: 0,
  bytesTotal: 1,
};

describe("time left", () => {
  it("says Estimating until the backend has an estimate", () => {
    expect(etaText(null)).toBe("Estimating…");
    expect(etaText(undefined)).toBe("Estimating…");
  });

  it("shows seconds under a minute, rounded to 5 s so it does not flicker", () => {
    expect(etaText(20)).toBe("about 20 s left");
    expect(etaText(22)).toBe("about 20 s left");
    expect(etaText(23)).toBe("about 25 s left");
    expect(etaText(4)).toBe("about 5 s left");
    expect(etaText(1)).toBe("almost done");
  });

  it("shows minutes, rounded up, and hours", () => {
    expect(etaText(61)).toBe("about 2 min left");
    expect(etaText(120)).toBe("about 2 min left");
    expect(etaText(3 * 60 * 60 + 600)).toBe("about 3 h 10 min left");
  });
});

describe("the counter of a long job", () => {
  it("counts songs being saved from 1", () => {
    expect(progressLabel(base)).toBe("Saving 5 of 22 songs…");
    expect(progressLabel({ ...base, index: 22 })).toBe("Saving 22 of 22 songs…");
    expect(progressLabel({ ...base, index: 0, count: 1 })).toBe("Saving 1 of 1 song…");
  });

  it("counts conversions, copies and checks", () => {
    expect(progressLabel({ ...base, phase: "convert", convertIndex: 3, convertCount: 10 })).toBe(
      "Converting 3 of 10…",
    );
    expect(progressLabel({ ...base, phase: "copy" })).toBe("Copying 5 of 22…");
    expect(progressLabel({ ...base, phase: "verify" })).toBe("Checking 5 of 22…");
    expect(progressLabel(null)).toBe("Starting…");
  });
});
