import { Minus, X } from "lucide-react";
import { windowControls } from "../lib/api";
import { useLauncher } from "../lib/store";

/** Frameless window chrome: a drag band plus minimize / close, like the official launcher. */
export function TitleBar() {
  const { session, toast } = useLauncher();
  return (
    <div className="titlebar" data-tauri-drag-region>
      <button className="winbtn" onClick={() => windowControls.minimize()} aria-label="Minimize">
        <Minus size={17} strokeWidth={1.75} />
      </button>
      <button
        className="winbtn winbtn-close"
        aria-label="Close"
        onClick={() => {
          if (session) {
            windowControls.minimize();
            toast({
              kind: "info",
              title: "Still running",
              body: "Hytale: Infinite stays open while you play so it can switch the Hytale Launcher back afterwards.",
            });
          } else {
            windowControls.close();
          }
        }}
      >
        <X size={18} strokeWidth={1.75} />
      </button>
    </div>
  );
}
