import { Globe } from "lucide-react";
import { BRAND } from "../brand";
import { api } from "../lib/api";
import { isUrl } from "../lib/format";
import { useLauncher } from "../lib/store";
import { DiscordIcon } from "./ui";

/** Bottom-right: community links and the "unofficial" notice. */
export function Footer() {
  const { targetInstance, info } = useLauncher();
  const discord = targetInstance ? targetInstance.links.discord : BRAND.discordUrl;
  const website = targetInstance ? targetInstance.links.website : BRAND.websiteUrl;
  const open = (url: string) => api.openUrl(url).catch(() => {});

  return (
    <footer className="footer">
      {isUrl(website) && (
        <button className="social-btn" onClick={() => open(website)} title="Website" aria-label="Website">
          <Globe size={19} />
        </button>
      )}
      {isUrl(discord) && (
        <button className="social-btn" onClick={() => open(discord)} title="Discord" aria-label="Discord">
          <DiscordIcon size={20} />
        </button>
      )}
      <div className="disclaimer" title={`${BRAND.name} ${info?.version ?? ""}`}>
        <div className="disclaimer-brand">
          {BRAND.name}
          {info && <span className="dim"> v{info.version}</span>}
        </div>
        <div className="disclaimer-text">{BRAND.disclaimer}</div>
      </div>
    </footer>
  );
}
