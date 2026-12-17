# Covers on the iPod

What PodSync knows about album covers with RepriseOS Folder Sync, and what it only suspects. The
observations come from one real iPod (iPod Classic MB562, RepriseOS Folder Sync 0.1.6); they are
reports, not a specification.

## How Folder Sync finds a cover

**Observed / from the Folder Sync source (libsync.c, extensions 6e9d2a6):**

- It looks in the album folder, ignoring case, for `cover.jpg`, `cover.jpeg`, `folder.jpg`,
  `front.jpg`, `albumart.jpg` and the `.png` variants of `cover`, `folder`, `front` and `albumart`.
- A picture in the folder wins over art embedded in the songs.
- Embedded art is read from FLAC, MP3, M4A and M4B only. For other formats the folder needs a
  cover file.

## What went wrong on the real iPod

| Observation | How sure |
| --- | --- |
| 320×320 baseline JPEGs with **4:4:4** chroma were shown distorted (shifted tiles, a black edge). After converting to **4:2:0** (`2x2,1x1,1x1`) most were right. | Observed. Why 4:4:4 fails is not known. |
| Six covers that were baseline 4:2:0 at quality 90 with **Huffman tables optimized by ImageMagick** were rejected by the iPod (`artwork unsupported or invalid image` in the Folder Sync log). The same pictures were accepted at quality 85 with the default optimized tables (5 covers) or with the **standard** Huffman tables (2 covers, including one that was also rejected at quality 75 with optimized tables). | Observed. **The real cause is not proven.** Table type, quality and ImageMagick's particular tables are all candidates. |
| One cover that was already 4:2:0 baseline quality 90 and was not rejected in the log still showed wrongly until the file was written again with a new modification time. | Observed once. The suspicion that Folder Sync only rereads a cover when its size or modification time changes, and that the iPod kept an older version, is **not proven**. |

Because the cause of the rejections is unknown, **a check of the file cannot predict a rejection**.
The Folder Sync log (`Reprise/FolderSync.log`, see below) is the only truth about what the iPod
accepted in its last run.

## What PodSync checks in the file

A cover is "OK" by the file check only when all of this holds:

- exactly 320×320 pixels (PNG: only the size is checked);
- baseline JPEG (SOF0), not progressive (SOF2) and not arithmetic coded;
- 3 components with sampling `2x2,1x1,1x1` (YCbCr 4:2:0), 8-bit samples;
- no restart markers;
- no metadata other than JFIF (no EXIF, ICC or other APP segments).

It reports 4:4:4, 4:2:2, 4:4:0, grayscale, CMYK, non-square and other sizes, restart markers and
extra metadata. Passing the check does **not** mean the iPod accepts or shows the cover correctly.

## What PodSync writes

Both profiles: 320×320 (a picture that is not square is cropped around the centre and scaled; the
preview says so), RGB converted to YCbCr 4:2:0, baseline, quality 85, JFIF only, no restart
markers, no EXIF or ICC.

- **Profile A (default):** the encoder's standard (not optimized) Huffman tables.
- **Profile B (fallback):** the same with optimized Huffman tables. PodSync offers it when a
  cover written as profile A was still rejected in the Folder Sync log. Whether that helps is not
  proven; it is a second try.

The encoder is `jpeg-encoder` (pure Rust, licence `(MIT OR Apache-2.0) AND IJG`), which was already
a dependency; it sets sampling and table choice explicitly.

The source of a new cover is the picture in the original music folder on the PC (cover.jpg,
folder.jpg, … or embedded art); if there is none, the cover.jpg on the iPod. The original is never
changed. The new cover.jpg goes into the album folder on the iPod and the previous cover.jpg goes into
the Undo store.

**Rewrite cover** writes the same iPod-safe file again with a new modification time. It is an
attempt based on the unproven suspicion above.

## The Folder Sync log

Folder Sync writes `Reprise/FolderSync.log` on the iPod; each run overwrites it and it has **no
timestamps**. The iPod's clock is unreliable (files dated 2000-01-01 were seen), so PodSync never
compares times between the PC and the iPod. It only says "From the last Folder Sync run". Example:

```
Folder Sync filesystem=FAT32 free_heap=44448976 arena=30408704
to_parse=3 staging=memory
artwork unsupported or invalid image | /Music/Manners/cover.jpg
arena_peak=1141152 failed_request=0 input_db=245248 staged_bytes=0
result=0 wrote=1 verified=1 music=142 videos=0 tracks=142 playlists=0 kept=142 added=0 updated=0 moved=0 removed=0 skipped=0
```

PodSync only reads this file. Lines it does not know are shown as raw log.

After a change PodSync cannot know whether the iPod imported it. Eject the iPod, let Folder Sync run
(or start it from Settings › Folder Sync on the iPod), reconnect and choose **Check Folder Sync log**.
A cover that is not listed as rejected there is shown as "Not rejected in the last Folder Sync run";
PodSync never says "verified on the iPod", because the log does not prove that the run came after the
change. It also cannot see what the iPod screen shows, so check a few covers on the iPod itself.
