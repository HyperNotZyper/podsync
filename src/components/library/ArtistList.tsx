import { plural } from "../../lib/format";

interface ArtistListProps {
  artists: { name: string; albums: number; tracks: number }[];
  onOpen: (artist: string) => void;
}

export function ArtistList({ artists, onOpen }: ArtistListProps) {
  return (
    <ul>
      {artists.map((artist) => (
        <li key={artist.name} className="border-t border-line first:border-t-0">
          <div className="catalog-row border-0">
            <span
              className="album-cover size-10 rounded-full text-[15px] font-medium text-white"
              aria-hidden="true"
            >
              {artist.name.slice(0, 1).toUpperCase()}
            </span>
            <div className="min-w-0 flex-1">
              <button type="button" className="catalog-title" onClick={() => onOpen(artist.name)}>
                {artist.name}
              </button>
              <p className="text-[12px] text-body">
                {plural(artist.albums, "album")} · {plural(artist.tracks, "song")}
              </p>
            </div>
          </div>
        </li>
      ))}
    </ul>
  );
}
