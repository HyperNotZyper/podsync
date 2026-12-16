import { describe, expect, it } from "vitest";
import { subjectLabel } from "../src/lib/subject";

const item = (album: string, title: string | null, fileName: string) => ({
  album,
  title,
  fileName,
});

describe("subjectLabel", () => {
  it("names the song when exactly one song is touched", () => {
    expect(subjectLabel([item("Dookie", "Basket Case", "07 Basket Case.flac")])).toBe(
      "Basket Case",
    );
  });
  it("falls back to the file name without extension", () => {
    expect(subjectLabel([item("Dookie", null, "07 Basket Case.flac")])).toBe("07 Basket Case");
  });
  it("names the album for several songs of one album", () => {
    expect(subjectLabel([item("Dookie", "A", "a.flac"), item("Dookie", "B", "b.flac")])).toBe(
      "Dookie",
    );
  });
  it("counts albums when several albums are touched", () => {
    expect(
      subjectLabel([
        item("Dookie", "A", "a"),
        item("Insomniac", "B", "b"),
        item("Dookie", "C", "c"),
      ]),
    ).toBe("2 albums");
  });
});
