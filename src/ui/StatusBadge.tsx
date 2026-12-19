import { Badge, type BadgePresentation, type BadgeVariant } from "nsh-longbridge";

export type StatusTone = "success" | "primary" | "warning" | "danger" | "muted";

export interface StatusBadgeProps {
  tone: StatusTone;
  label: string;
  presentation?: BadgePresentation;
  testID?: string;
}

function toneToBadgeVariant(tone: StatusTone): BadgeVariant {
  switch (tone) {
    case "success":
      return "success";
    case "primary":
      return "info";
    case "warning":
      return "warning";
    case "danger":
      return "destructive";
    case "muted":
      return "secondary";
  }
}

export function StatusBadge(props: StatusBadgeProps) {
  return (
    <Badge
      testID={props.testID}
      variant={toneToBadgeVariant(props.tone)}
      presentation={props.presentation ?? "default"}
    >
      {props.label}
    </Badge>
  );
}
