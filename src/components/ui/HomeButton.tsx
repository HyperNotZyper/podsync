import { cn } from "../../lib/cn";
import { Button } from "./Button";

export function HomeButton({
  onClick,
  disabled,
  className,
}: {
  onClick: () => void;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <Button.Root
      size="compact"
      className={cn("justify-self-start px-2.5", className)}
      disabled={disabled}
      onClick={onClick}
    >
      <svg width="10" height="14" viewBox="0 0 10 14" fill="none" aria-hidden="true">
        <path
          d="M8 1.5 2.5 7 8 12.5"
          stroke="currentColor"
          strokeWidth="1.7"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
      Home
    </Button.Root>
  );
}
