// Pieces the part 2 screens share: filter chips, a confirm dialog, a
// list pane, a key/value row and wiki source links.
import { useState, type ReactNode } from "react";
import { ExternalLink } from "lucide-react";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { cn } from "@/lib/utils";
import { toast } from "sonner";

/** A toggle in a filter row, with an optional count. */
export function Chip({ on, onClick, children, count }: {
  on: boolean;
  onClick: () => void;
  children: ReactNode;
  count?: number;
}) {
  return (
    <button
      onClick={onClick}
      className={cn(
        "chs cap inline-flex h-7 cursor-pointer items-center gap-1.5 border px-2.5 text-[12px] font-semibold",
        on ? "border-primary/60 bg-primary/12 text-primary" : "border-input text-muted-foreground hover:text-foreground",
      )}
    >
      {children}
      {count != null && <span className="num text-[10px] opacity-75">{count}</span>}
    </button>
  );
}

/** A button that asks before it acts. */
export function ConfirmButton({ label, title, body, confirm, onConfirm, variant = "outline", disabled }: {
  label: ReactNode;
  title: string;
  body: ReactNode;
  confirm: string;
  onConfirm: () => Promise<unknown>;
  variant?: "outline" | "default" | "destructive";
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  return (
    <>
      <Button size="sm" variant={variant} disabled={disabled} onClick={() => setOpen(true)}>
        {label}
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="ch sm:max-w-md">
          <DialogHeader>
            <DialogTitle className="cap text-[18px] text-heading">{title}</DialogTitle>
            <DialogDescription className="text-[13px] leading-relaxed">{body}</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" size="sm" onClick={() => setOpen(false)}>
              Cancel
            </Button>
            <Button
              size="sm"
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                try {
                  await onConfirm();
                  setOpen(false);
                } catch (e) {
                  toast.error(String(e));
                } finally {
                  setBusy(false);
                }
              }}
            >
              {confirm}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

/** "Damage/Calculation · rev 2831612" with a button that opens the page. */
export function SourceLink({ url }: { url?: string | null }) {
  if (!url) return <span className="text-faint">no written source</span>;
  const m = url.match(/\/w\/([^?#]+)(?:\?oldid=(\d+))?/);
  const page = m ? decodeURIComponent(m[1]).replace(/_/g, " ") : url;
  const wiki = url.startsWith("https://wiki.warframe.com/");
  return (
    <button
      disabled={!wiki}
      onClick={() => api.openUrl(url).catch((e) => toast.error(String(e)))}
      className="group inline-flex cursor-pointer items-center gap-1.5 text-left text-[#8ec0f2] disabled:cursor-default"
      title={url}
    >
      <span className="group-hover:underline">{page}</span>
      {m?.[2] && <span className="num text-[11px] text-faint">rev {m[2]}</span>}
      {wiki && <ExternalLink className="size-3 opacity-60" />}
    </button>
  );
}

/** A label/value line in a detail panel. */
export function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[140px_1fr] items-baseline gap-3 border-b border-sidebar-border py-1.5 last:border-0">
      <span className="cap text-[11px] text-faint">{label}</span>
      <span className="min-w-0 text-[13px]">{children}</span>
    </div>
  );
}

/** A clickable list entry with the brass active edge used across screens. */
export function ListItem({ active, onClick, children }: { active: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button
      onClick={onClick}
      className={cn(
        "flex w-full cursor-pointer flex-col gap-1 border-b border-l-2 border-b-sidebar-border px-4 py-2.5 text-left",
        active ? "border-l-primary bg-sidebar-accent" : "border-l-transparent hover:bg-accent/40",
      )}
    >
      {children}
    </button>
  );
}
