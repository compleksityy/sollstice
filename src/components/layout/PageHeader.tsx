import type { ReactNode } from "react";

export function PageHeader({
  eyebrow,
  title,
  description,
  actions,
}: {
  eyebrow: string;
  title: string;
  description?: string;
  actions?: ReactNode;
}) {
  return (
    <div className="flex flex-wrap items-end justify-between gap-4 border-b border-border/70 px-8 pb-5 pt-7">
      <div className="min-w-0">
        <p className="label-mono mb-2">{eyebrow}</p>
        <h1 className="font-display text-[28px] font-semibold leading-none tracking-[-0.025em] text-foreground">{title}</h1>
        {description && <p className="mt-2.5 max-w-2xl text-sm leading-relaxed text-muted-foreground">{description}</p>}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </div>
  );
}

export function SectionLabel({ children, right }: { children: ReactNode; right?: ReactNode }) {
  return (
    <div className="mb-2.5 flex items-center justify-between gap-3">
      <h2 className="label-mono">{children}</h2>
      {right}
    </div>
  );
}
