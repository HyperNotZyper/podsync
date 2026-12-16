// Layout of the RepriseOS Installer's ExtensionsToolbar (GPL-3.0).
import { cn } from "../../lib/cn";
import { HomeButton } from "../ui/HomeButton";

interface BrowserToolbarProps {
  label: string;
  tabs: { id: string; label: string; count?: number }[];
  tab: string;
  query: string;
  disabled?: boolean;
  onTab: (tab: string) => void;
  onQuery: (query: string) => void;
  onBack: () => void;
}

export function BrowserToolbar({
  label,
  tabs,
  tab,
  query,
  disabled,
  onTab,
  onQuery,
  onBack,
}: BrowserToolbarProps) {
  return (
    <div className="grid shrink-0 grid-cols-[1fr_auto_1fr] items-center gap-4 border-b border-line bg-toolbar px-[17px] py-2.5 text-[13px] leading-4 select-none">
      <HomeButton onClick={onBack} disabled={disabled} />
      <nav
        aria-label={label}
        className="flex divide-x divide-line rounded-md border border-line shadow-sm"
      >
        {tabs.map((t) => (
          <button
            key={t.id}
            type="button"
            aria-pressed={t.id === tab}
            className={cn(
              "cursor-pointer px-[17px] py-1 first:rounded-l-md last:rounded-r-md hover:brightness-105 focus-visible:outline-focus",
              t.id === tab ? "glass-button-primary text-on-accent" : "glass-button-neutral",
            )}
            onClick={() => onTab(t.id)}
          >
            {t.label}
            {t.count ? ` (${t.count})` : ""}
          </button>
        ))}
      </nav>
      <label className="flex h-[26px] w-full max-w-52 items-center gap-1.5 justify-self-end rounded-md border border-line bg-panel px-2 text-muted shadow-inner focus-within:border-muted">
        <svg
          className="size-4 shrink-0"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.6"
          viewBox="0 0 20 20"
          aria-hidden="true"
        >
          <circle cx="8" cy="8" r="5.5" />
          <path d="m12 12 5 5" />
        </svg>
        <input
          type="search"
          value={query}
          onChange={(event) => onQuery(event.target.value)}
          aria-label="Search"
          placeholder="Search"
          className="min-w-0 flex-1 bg-transparent text-ink outline-none placeholder:text-muted"
        />
      </label>
    </div>
  );
}
