import type { ScreenName } from "../App";
import deviceIcon from "../assets/device.svg";
import libraryIcon from "../assets/library.svg";
import syncIcon from "../assets/sync.svg";
import { useHeadingFocus } from "../hooks/useHeadingFocus";
import { ChoiceButton } from "./ui/ChoiceButton";

export function HomeScreen({ onOpen }: { onOpen: (screen: ScreenName) => void }) {
  const headingRef = useHeadingFocus();
  return (
    <section aria-labelledby="home-title" className="mx-auto max-w-[790px] text-center">
      <h1
        id="home-title"
        ref={headingRef}
        tabIndex={-1}
        className="text-[clamp(3rem,9vw,4.875rem)] leading-[1.1] font-light tracking-[-0.032em] outline-none"
      >
        PodSync
      </h1>
      <p className="mt-3 text-[17px] text-body">What would you like to do?</p>
      <div className="mt-[clamp(48px,9vh,88px)] grid grid-cols-3 gap-3">
        <ChoiceButton
          icon={syncIcon}
          title="Sync Music"
          description="Add albums from your library to your iPod."
          onClick={() => onOpen("sync")}
        />
        <ChoiceButton
          icon={libraryIcon}
          title="Library"
          description="Fix albums, tags and covers on your iPod."
          onClick={() => onOpen("library")}
        />
        <ChoiceButton
          icon={deviceIcon}
          title="Device"
          description="Storage, health checks and safe eject."
          onClick={() => onOpen("device")}
        />
      </div>
    </section>
  );
}
