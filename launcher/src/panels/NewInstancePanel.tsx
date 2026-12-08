import { useState } from "react";
import { FolderPlus, Package } from "lucide-react";
import { api } from "../lib/api";
import { useLauncher } from "../lib/store";
import { Field, Modal, Spinner } from "../components/ui";

/** Create an empty instance: its own mods, worlds and settings, separate from the unmodded game. */
export function NewInstancePanel() {
  const { setPanel, selectTarget, refreshInstances, reportError } = useLauncher();
  const [name, setName] = useState("");
  const [creating, setCreating] = useState(false);

  const create = async () => {
    setCreating(true);
    try {
      const inst = await api.createInstance(name.trim());
      await refreshInstances();
      selectTarget(inst.id);
      setPanel({ kind: "instance", id: inst.id, tab: "browse" });
    } catch (e) {
      reportError(e, "Couldn't create the instance");
    } finally {
      setCreating(false);
    }
  };

  return (
    <Modal
      title="New instance"
      subtitle="Your own mod list, worlds and settings"
      icon={<FolderPlus size={20} />}
      onClose={() => setPanel(null)}
      footer={
        <>
          <button className="btn" onClick={() => setPanel({ kind: "packs" })}>
            <Package size={15} /> Install a modpack instead
          </button>
          <div className="grow" />
          <button className="btn btn-primary" disabled={!name.trim() || creating} onClick={create}>
            {creating ? <Spinner size={14} /> : null} Create
          </button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim() && !creating) create();
        }}
      >
        <Field label="Name">
          <input className="input" autoFocus value={name} onChange={(e) => setName(e.target.value)} maxLength={64} placeholder="My Hytale adventure" />
        </Field>
      </form>
      <p className="dim small">
        An instance is a separate copy of Hytale's game data. Mods you add here don't affect the unmodded game or other
        packs. You can export it as a pack later.
      </p>
    </Modal>
  );
}
