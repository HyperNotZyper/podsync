// Made-up music for tests and the browser preview.
import type { Album, Check, DeviceInfo, Library, TrackInfo } from "../lib/types";

export function track(partial: Partial<TrackInfo> & { path: string }): TrackInfo {
  const fileName = partial.path.split("/").pop() ?? partial.path;
  return {
    fileName,
    size: 30_000_000,
    modified: 0,
    format: "FLAC",
    title: fileName.replace(/\.[^.]+$/, ""),
    artist: "Artist",
    album: "Album",
    albumArtist: null,
    compilation: false,
    track: 1,
    disc: null,
    year: "2010",
    genre: null,
    durationMs: 240_000,
    sampleRate: 44_100,
    bitDepth: 16,
    channels: 2,
    pictures: [{ front: true, mime: "image/jpeg", bytes: 120_000, hash: "aaaa" }],
    ...partial,
  };
}

export function album(
  partial: Partial<Album> & { id: string; title: string; tracks: TrackInfo[] },
): Album {
  return {
    albumTag: partial.title,
    artist: "Artist",
    compilation: false,
    dirs: [],
    folder: null,
    coverFile: null,
    size: partial.tracks.reduce((n, t) => n + t.size, 0),
    formats: ["FLAC"],
    maxSampleRate: 44_100,
    maxBitDepth: 16,
    issues: [],
    status: "new",
    onIpod: 0,
    ipodFolder: null,
    ...partial,
  };
}

const src = "/home/demo/Muziek/Tidal";

const highTimes = [1, 2, 3].map((n) =>
  track({
    path: `${src}/Jamiroquai - High Times/0${n} Track ${n}.flac`,
    title: ["Virtual Insanity", "Cosmic Girl", "Deeper Underground"][n - 1] ?? "Song",
    artist: "Jamiroquai",
    album: "High Times",
    albumArtist: n === 2 ? null : "Jamiroquai",
    compilation: n === 2,
    track: n,
  }),
);

const discovery = [1, 2].map((n) =>
  track({
    path: `${src}/Daft Punk - Discovery/0${n}.flac`,
    title: ["One More Time", "Aerodynamic"][n - 1] ?? "Song",
    artist: "Daft Punk",
    album: "Discovery",
    albumArtist: "Daft Punk",
    track: n,
  }),
);

const hires = [1, 2].map((n) =>
  track({
    path: `${src}/Norah Jones - Come Away/0${n}.flac`,
    title: ["Don't Know Why", "Seven Years"][n - 1] ?? "Song",
    artist: "Norah Jones",
    album: "Come Away with Me",
    albumArtist: "Norah Jones",
    track: n,
    sampleRate: 96_000,
    bitDepth: 24,
  }),
);

export function sourceLibrary(): Library {
  const albums = [
    album({
      id: "src-discovery",
      title: "Discovery",
      artist: "Daft Punk",
      tracks: discovery,
      dirs: [`${src}/Daft Punk - Discovery`],
      status: "onIpod",
      onIpod: 2,
      ipodFolder: "Discovery",
    }),
    album({
      id: "src-hightimes",
      title: "High Times",
      artist: "Jamiroquai",
      tracks: highTimes,
      dirs: [`${src}/Jamiroquai - High Times`],
      issues: [
        {
          kind: "split",
          severity: "warning",
          message:
            "The iPod will show this as 2 albums: the tracks differ in ALBUM, ALBUMARTIST or COMPILATION.",
          tracks: highTimes.map((t) => t.path),
        },
      ],
    }),
    album({
      id: "src-norah",
      title: "Come Away with Me",
      artist: "Norah Jones",
      tracks: hires,
      dirs: [`${src}/Norah Jones - Come Away`],
      maxSampleRate: 96_000,
      maxBitDepth: 24,
      issues: [
        {
          kind: "converted",
          severity: "notice",
          message:
            "Above 48 kHz or 16-bit: the iPod converts it while playing, which uses more battery.",
          tracks: hires.map((t) => t.path),
        },
      ],
    }),
  ];
  return {
    root: src,
    albums,
    loose: [],
    trackCount: 7,
    bytes: albums.reduce((n, a) => n + a.size, 0),
    errors: [],
    cached: 0,
  };
}

export const demoDevice: DeviceInfo = {
  root: "/run/media/demo/IPOD",
  name: "IPOD",
  device: "/dev/sdb2",
  filesystem: "FAT32",
  readOnly: false,
  capacity: 160_000_000_000,
  free: 98_400_000_000,
  model: null,
  modelName: null,
  serial: null,
  id: "vol:1234-ABCD",
  audioCodecs: [],
  extensions: ["codec", "flac", "foldersync"],
  reprise: true,
  warning: null,
};

export function ipodLibrary(): Library {
  const copies = discovery.map((t) => ({
    ...t,
    path: t.path.replace(/^.*\//, `${demoDevice.root}/Music/Discovery/`),
  }));
  const albums = [
    album({
      id: "ipod-discovery",
      title: "Discovery",
      artist: "Daft Punk",
      tracks: copies,
      folder: "Discovery",
      dirs: [`${demoDevice.root}/Music/Discovery`],
      coverFile: `${demoDevice.root}/Music/Discovery/cover.jpg`,
    }),
  ];
  return {
    root: demoDevice.root,
    albums,
    loose: [],
    trackCount: 2,
    bytes: albums[0]?.size ?? 0,
    errors: [],
    cached: 2,
  };
}

export const demoChecks: Check[] = [
  {
    id: "extensions",
    title: "Codec, FLAC and Folder Sync",
    status: "ok",
    summary: "All three extensions are in /Reprise/Extensions.",
    detail: "Folder Sync builds the iPod's library from /Music.",
    items: ["Codec: installed", "FLAC: installed", "Folder Sync: installed"],
    fix: null,
  },
  {
    id: "loose",
    title: "Music outside album folders",
    status: "ok",
    summary: "Every song in /Music is inside an album folder.",
    detail: "",
    items: [],
    fix: null,
  },
  {
    id: "covers",
    title: "Album folders without cover.jpg",
    status: "ok",
    summary: "Every album folder has a cover.",
    detail: "",
    items: [],
    fix: null,
  },
  {
    id: "split",
    title: "Albums the iPod splits in two",
    status: "ok",
    summary: "In every folder the songs agree on ALBUM, ALBUMARTIST and COMPILATION.",
    detail: "",
    items: [],
    fix: null,
  },
  {
    id: "artworkdb",
    title: "Artwork database",
    status: "warning",
    summary: 'Folder Sync will report "Unsupported artwork index": It contains photo albums.',
    detail: "Renaming it to ArtworkDB.bak lets Folder Sync start a fresh one.",
    items: [],
    fix: {
      action: "rename-artworkdb",
      label: "Rename to ArtworkDB.bak",
      confirm:
        "Rename ArtworkDB to ArtworkDB.bak? Covers of music that iTunes put on the iPod will no longer show.",
    },
  },
  {
    id: "itunes",
    title: "Music in iPod_Control/Music",
    status: "info",
    summary: "3 files do not look like iTunes copies.",
    detail: "PodSync only shows them.",
    items: ["/iPod_Control/Music/F00/My song.mp3"],
    fix: null,
  },
];
