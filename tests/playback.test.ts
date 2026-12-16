import { describe, expect, it } from "vitest";
import { demoDevice } from "../src/dev/fixtures";
import { wontPlay } from "../src/lib/playback";
import type { TrackInfo } from "../src/lib/types";

const song = (needs: string | null) => ({ needs }) as TrackInfo;

describe("wontPlay", () => {
  const bare = { ...demoDevice, extensions: ["codec", "foldersync"] };

  it("flags songs whose extension the iPod lacks", () => {
    expect(wontPlay(song("opus"), bare)).toBe(true);
    expect(wontPlay(song("hires-wav"), bare)).toBe(true);
  });

  it("accepts songs whose extension is installed, however it is spelled", () => {
    expect(wontPlay(song("flac"), demoDevice)).toBe(false);
    expect(wontPlay(song("hires-wav"), { ...bare, extensions: ["hireswav"] })).toBe(false);
  });

  it("flags nothing for formats the iPod plays itself, or an iPod without RepriseOS", () => {
    expect(wontPlay(song(null), bare)).toBe(false);
    expect(wontPlay(song("opus"), { ...bare, reprise: false })).toBe(false);
    expect(wontPlay(song("opus"), null)).toBe(false);
  });
});
