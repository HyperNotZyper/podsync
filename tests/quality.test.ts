import { describe, expect, it } from "vitest";
import { albumQualityChip, khz, trackQuality } from "../src/lib/format";

const base = { format: "FLAC", bitDepth: 16, sampleRate: 44100, bitrate: null };

describe("quality labels", () => {
  it("shows bit depth and rate for lossless files", () => {
    expect(trackQuality(base)).toBe("FLAC · 16-bit · 44.1 kHz");
    expect(trackQuality({ ...base, bitDepth: 24, sampleRate: 192000 })).toBe(
      "FLAC · 24-bit · 192 kHz",
    );
  });

  it("shows the bitrate for lossy files, without bit depth", () => {
    expect(trackQuality({ format: "MP3", bitDepth: null, sampleRate: 44100, bitrate: 320 })).toBe(
      "MP3 · 320 kbps",
    );
    expect(trackQuality({ format: "Opus", bitDepth: null, sampleRate: 48000, bitrate: 128 })).toBe(
      "Opus · 128 kbps",
    );
  });

  it("never gives an empty label", () => {
    expect(trackQuality({ format: "", bitDepth: null, sampleRate: null, bitrate: null })).toBe(
      "Audio",
    );
  });

  it("formats kHz", () => {
    expect(khz(48000)).toBe("48");
    expect(khz(88200)).toBe("88.2");
  });

  it("summarises an album: one quality, or a mixed note with details", () => {
    const hi = { ...base, bitDepth: 24, sampleRate: 96000 };
    expect(albumQualityChip({ tracks: [base, base] } as never).text).toBe(
      "FLAC · 16-bit · 44.1 kHz",
    );
    const mixed = albumQualityChip({ tracks: [base, hi] } as never);
    expect(mixed.title).toContain("1 × FLAC · 24-bit · 96 kHz");
    const other = albumQualityChip({
      tracks: [base, { format: "MP3", bitDepth: null, sampleRate: 44100, bitrate: 320 }],
    } as never);
    expect(other.text).toBe("Mixed quality");
  });
});
