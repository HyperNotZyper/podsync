// From the RepriseOS Installer (GPL-3.0).
import { Button } from "@base-ui/react/button";

interface ChoiceButtonProps {
  icon: string;
  title: string;
  description: string;
  disabled?: boolean;
  onClick: () => void;
}

export function ChoiceButton({ icon, title, description, ...props }: ChoiceButtonProps) {
  return (
    <Button className="welcome-choice" {...props}>
      <img src={icon} width={65} height={65} alt="" draggable={false} />
      <span className="text-[17px] font-medium">{title}</span>
      <span className="max-w-53 text-[13px] text-balance text-body">{description}</span>
    </Button>
  );
}
