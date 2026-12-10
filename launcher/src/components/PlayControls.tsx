import { useRef, useState, type ReactNode } from "react";
import { ChevronDown, FolderPlus, Gamepad2, Hourglass, Package, Settings } from "lucide-react";
import { misfitLabel, misfitTitle } from "../lib/modFit";
import { useLauncher } from "../lib/store";
import { VANILLA, type InstanceSummary } from "../lib/types";
import { Avatar, Spinner, useClickOutside } from "./ui";

/** Bottom-left controls: what to play, the big PLAY button with its gear, and the version line. */
export function PlayControls() {
  return (
    <div className="play-controls">
      <TargetSelect />
      <PlayButton />
      <VersionLine />
    </div>
  );
}

function targetLabel(inst: InstanceSummary | null): string {
  return inst ? inst.name : "Hytale";
}

function TargetSelect() {
  const { instances, target, targetInstance, selectTarget, setPanel, session, updates } = useLauncher();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useClickOutside(ref, open, () => setOpen(false));
  const locked = !!session;
  const pick = (id: string) => {
    setOpen(false);
    selectTarget(id);
  };

  return (
    <div className="select" ref={ref}>
      <button
        className={`select-btn ${open ? "open" : ""}`}
        onClick={() => setOpen((o) => !o)}
        disabled={locked}
        title={locked ? "Hytale is running" : "Choose what to play"}
        aria-haspopup="listbox"
        aria-expanded={open}
      >
        <span className="select-value truncate">{targetLabel(targetInstance)}</span>
        <ChevronDown size={16} className="chev" />
      </button>
      {open && (
        <div className="menu select-menu" role="listbox">
          <div className="menu-heading">Game</div>
          <button className={`select-option ${target === VANILLA ? "active" : ""}`} role="option" aria-selected={target === VANILLA} onClick={() => pick(VANILLA)}>
            <div className="select-option-icon vanilla">
              <Gamepad2 size={16} />
            </div>
            <div className="select-option-text">
              <div className="select-option-name">Hytale</div>
              <div className="select-option-sub">The game without mods</div>
            </div>
          </button>
          <div className="menu-heading">Modpacks &amp; instances</div>
          <div className="select-scroll">
            {instances.length === 0 && <div className="menu-empty">No modpacks installed yet.</div>}
            {instances.map((inst) => {
              const update = updates.find((u) => u.instanceId === inst.id);
              return (
                <button
                  key={inst.id}
                  className={`select-option ${target === inst.id ? "active" : ""}`}
                  role="option"
                  aria-selected={target === inst.id}
                  onClick={() => pick(inst.id)}
                >
                  <Avatar src={inst.branding.icon} name={inst.name} size={30} />
                  <div className="select-option-text">
                    <div className="select-option-name truncate">{inst.name}</div>
                    <div className="select-option-sub truncate">
                      {inst.pack ? `${inst.pack.name} ${inst.pack.version}` : "Custom instance"} · {inst.enabledModCount}/{inst.modCount} mods
                    </div>
                  </div>
                  {update && <span className="pill pill-update">Update</span>}
                </button>
              );
            })}
          </div>
          <div className="menu-sep" />
          <button
            className="menu-item"
            onClick={() => {
              setOpen(false);
              setPanel({ kind: "packs" });
            }}
          >
            <span className="menu-icon">
              <Package size={16} />
            </span>
            <span className="menu-text">Browse modpacks</span>
          </button>
          <button
            className="menu-item"
            onClick={() => {
              setOpen(false);
              setPanel({ kind: "newInstance" });
            }}
          >
            <span className="menu-icon">
              <FolderPlus size={16} />
            </span>
            <span className="menu-text">New instance</span>
          </button>
        </div>
      )}
    </div>
  );
}

function PlayButton() {
  const { ready, env, target, targetInstance, session, launching, progress, launch, setPanel } = useLauncher();
  const busy = Object.values(progress).find(
    (p) => (p.task === `mod:${target}` || p.task === `update:${target}`) && p.stage !== "done" && p.stage !== "failed",
  );

  let label = "PLAY";
  let icon: ReactNode = null;
  let disabled = false;
  if (!ready || !env) {
    label = "LOADING";
    icon = <Spinner size={18} />;
    disabled = true;
  } else if (session) {
    if (session.phase === "playing") {
      label = "PLAYING";
      icon = <Gamepad2 size={18} />;
    } else if (session.assist === "starting") {
      label = "STARTING";
      icon = <Spinner size={18} />;
    } else if (session.assist === "updating") {
      label = "UPDATING";
      icon = <Spinner size={18} />;
    } else {
      label = "WAITING";
      icon = <Hourglass size={17} />;
    }
    disabled = true;
  } else if (launching) {
    label = "STARTING";
    icon = <Spinner size={18} />;
    disabled = true;
  } else if (busy) {
    label = "UPDATING";
    icon = <Spinner size={18} />;
    disabled = true;
  } else if (!env.game) {
    label = "INSTALL";
  }

  return (
    <div className={`play ${session ? "is-running" : ""}`}>
      <button
        className="play-main"
        disabled={disabled}
        onClick={() => launch()}
        title={!env?.game && !session ? "Install Hytale with the official Hytale Launcher" : undefined}
      >
        {icon}
        <span>{label}</span>
      </button>
      <button
        className="play-gear"
        aria-label={targetInstance ? `Manage ${targetInstance.name}` : "Settings"}
        title={targetInstance ? "Mods & instance settings" : "Settings"}
        onClick={() => setPanel(targetInstance ? { kind: "instance", id: targetInstance.id } : { kind: "settings" })}
      >
        <Settings size={17} />
      </button>
    </div>
  );
}

function VersionLine() {
  const { env, targetInstance, updates, modFit, setPanel } = useLauncher();
  if (!env) return <div className="version-line">&nbsp;</div>;
  const update = targetInstance && updates.find((u) => u.instanceId === targetInstance.id);
  return (
    <div className="version-line">
      <span>{env.game ? `Game Version: ${env.game.version ?? "unknown"}` : "Hytale is not installed"}</span>
      {targetInstance && (
        <>
          <span className="sep">·</span>
          <button className="linkish" onClick={() => setPanel({ kind: "instance", id: targetInstance.id })}>
            {targetInstance.enabledModCount}/{targetInstance.modCount} mods
          </button>
        </>
      )}
      {targetInstance && targetInstance.missingModCount > 0 && (
        <>
          <span className="sep">·</span>
          <span className="warn-text">{targetInstance.missingModCount} missing</span>
        </>
      )}
      {targetInstance && modFit && modFit.misfits.length > 0 && (
        <>
          <span className="sep">·</span>
          <button
            className="linkish warn"
            title={`${misfitTitle(modFit)}. You have Hytale ${modFit.game}.`}
            onClick={() => setPanel({ kind: "instance", id: targetInstance.id })}
          >
            {misfitLabel(modFit)}
          </button>
        </>
      )}
      {update && (
        <>
          <span className="sep">·</span>
          <button className="linkish accent" onClick={() => setPanel({ kind: "instance", id: update.instanceId, tab: "settings" })}>
            Update {update.latest}
          </button>
        </>
      )}
    </div>
  );
}
