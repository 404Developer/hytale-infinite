import { inTauri } from "./lib/api";
import { LauncherProvider, useLauncher } from "./lib/store";
import { useTaskbar } from "./lib/taskbar";
import { TitleBar } from "./components/TitleBar";
import { SceneBackground } from "./components/SceneBackground";
import { Logo } from "./components/Logo";
import { TopMenu } from "./components/TopMenu";
import { NewsCards } from "./components/NewsCards";
import { PlayControls } from "./components/PlayControls";
import { Footer } from "./components/Footer";
import { ActivityDock, LaunchProblemDialog, Toasts } from "./components/Overlays";
import { InstancePanel } from "./panels/InstancePanel";
import { PacksPanel } from "./panels/PacksPanel";
import { SettingsPanel } from "./panels/SettingsPanel";
import { ExportPanel } from "./panels/ExportPanel";
import { NewInstancePanel } from "./panels/NewInstancePanel";
import "./App.css";

export default function App() {
  return (
    <LauncherProvider>
      <Shell />
    </LauncherProvider>
  );
}

function Shell() {
  const { panel, targetInstance, accent, accentAlt, launchProblem, progress, session, launching } = useLauncher();
  const covered = panel !== null || launchProblem !== null;
  useTaskbar(progress, session, launching, launchProblem !== null);

  return (
    <div className={`app ${inTauri ? "" : "preview-frame"}`}>
      <SceneBackground accent={accent} accentAlt={accentAlt} image={targetInstance?.branding.background} paused={covered} />
      <TitleBar />
      <Logo image={targetInstance?.branding.logo} alt={targetInstance?.name} paused={covered} />
      <TopMenu />
      <NewsCards />
      <PlayControls />
      <Footer />
      <ActivityDock />
      <Toasts />

      {panel?.kind === "instance" && <InstancePanel id={panel.id} tab={panel.tab} />}
      {panel?.kind === "packs" && <PacksPanel file={panel.file} />}
      {panel?.kind === "settings" && <SettingsPanel />}
      {panel?.kind === "export" && <ExportPanel id={panel.id} />}
      {panel?.kind === "newInstance" && <NewInstancePanel />}
      <LaunchProblemDialog />
    </div>
  );
}
