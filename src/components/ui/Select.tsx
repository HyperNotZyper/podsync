// The select of the RepriseOS Installer's extension filters (GPL-3.0).
import { Select as BaseSelect } from "@base-ui/react/select";

interface SelectProps<T extends string> {
  label: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}

export function Select<T extends string>({ label, value, options, onChange }: SelectProps<T>) {
  return (
    <BaseSelect.Root<T>
      items={options}
      value={value}
      onValueChange={(next) => {
        if (next) onChange(next);
      }}
    >
      <BaseSelect.Label className="mb-1.5 block">{label}</BaseSelect.Label>
      <BaseSelect.Trigger className="glass-button glass-button-neutral flex h-[26px] w-full items-center justify-between rounded-[5px] border border-line pl-2 text-[13px] text-ink focus-visible:outline-focus">
        <BaseSelect.Value />
        <BaseSelect.Icon className="grid h-full w-5 place-items-center border-l border-line">
          <svg
            width="10"
            height="14"
            viewBox="0 0 10 14"
            stroke="currentColor"
            fill="none"
            strokeWidth="1.5"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <path d="M2 5l3-3 3 3M2 9l3 3 3-3" />
          </svg>
        </BaseSelect.Icon>
      </BaseSelect.Trigger>
      <BaseSelect.Portal>
        <BaseSelect.Positioner className="z-50" sideOffset={4} align="start">
          <BaseSelect.Popup className="w-[var(--anchor-width)] rounded-md border border-line bg-panel p-1 text-[13px] text-ink shadow-lg outline-none select-none">
            <BaseSelect.List className="max-h-[var(--available-height)] overflow-y-auto">
              {options.map((option) => (
                <BaseSelect.Item
                  key={option.value}
                  value={option.value}
                  className="relative cursor-default rounded-sm py-1 pr-1 pl-5 outline-none data-highlighted:bg-accent data-highlighted:text-on-accent"
                >
                  <BaseSelect.ItemIndicator className="absolute left-1">✓</BaseSelect.ItemIndicator>
                  <BaseSelect.ItemText>{option.label}</BaseSelect.ItemText>
                </BaseSelect.Item>
              ))}
            </BaseSelect.List>
          </BaseSelect.Popup>
        </BaseSelect.Positioner>
      </BaseSelect.Portal>
    </BaseSelect.Root>
  );
}
