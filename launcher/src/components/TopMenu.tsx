import { useRef, useState, type ReactNode } from "react";
import { Boxes, ChevronDown, FolderOpen, FolderPlus, Info, Package, Puzzle, Settings } from "lucide-react";
import { api } from "../lib/api";
import { useLauncher, type Panel } from "../lib/store";
import { useClickOutside } from "./ui";

/**
 * Top-right menu, in the spot where the official launcher shows the account menu.
 * (Accounts stay in the official launcher: we never touch sign-in.)
 */
export function TopMenu() {
  const { targetInstance, setPanel, updates, reportError } = useLauncher();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useClickOutside(ref, open, () => setOpen(false));
  const go = (p: Panel) => {
    setOpen(false);
    setPanel(p);
  };

  return (
    <div className="topmenu" ref={ref}>
      <button className={`topmenu-btn ${open ? "open" : ""}`} onClick={() => setOpen((o) => !o)} aria-haspopup="menu" aria-expanded={open}>
        <Boxes size={16} />
        <span className="topmenu-label">Library</span>
        {updates.length > 0 && <span className="dot" title="Pack updates available" />}
        <ChevronDown size={16} className="chev" />
      </button>
      {open && (
        <div className="menu topmenu-menu" role="menu">
          {targetInstance && (
            <MenuItem icon={<Puzzle size={16} />} onClick={() => go({ kind: "instance", id: targetInstance.id })}>
              <span className="truncate">Mods for {targetInstance.name}</span>
            </MenuItem>
          )}
          <MenuItem icon={<Package size={16} />} onClick={() => go({ kind: "packs" })}>
            Browse modpacks
            {updates.length > 0 && <span className="pill pill-accent">{updates.length} update{updates.length > 1 ? "s" : ""}</span>}
          </MenuItem>
          <MenuItem icon={<FolderPlus size={16} />} onClick={() => go({ kind: "newInstance" })}>
            New instance
          </MenuItem>
          <div className="menu-sep" />
          <MenuItem icon={<Settings size={16} />} onClick={() => go({ kind: "settings" })}>
            Settings
          </MenuItem>
          <MenuItem
            icon={<FolderOpen size={16} />}
            onClick={() => {
              setOpen(false);
              api.openPath({ kind: "launcherData" }).catch((e) => reportError(e, "Couldn't open the folder"));
            }}
          >
            Open launcher folder
          </MenuItem>
          <MenuItem icon={<Info size={16} />} onClick={() => go({ kind: "settings" })}>
            About
          </MenuItem>
        </div>
      )}
    </div>
  );
}

export function MenuItem({
  icon,
  children,
  onClick,
  active,
  disabled,
}: {
  icon?: ReactNode;
  children: ReactNode;
  onClick: () => void;
  active?: boolean;
  disabled?: boolean;
}) {
  return (
    <button className={`menu-item ${active ? "active" : ""}`} role="menuitem" onClick={onClick} disabled={disabled}>
      {icon && <span className="menu-icon">{icon}</span>}
      <span className="menu-text">{children}</span>
    </button>
  );
}
