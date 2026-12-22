import { useEffect, useState } from "react";

import { DEFAULTS, readSettings, type Settings, writeSettings } from "../platform/settings";

import "./fonts.css";
import "./base.css";
import { OptionsView } from "./OptionsView";

export function Options() {
  const [settings, setSettings] = useState<Settings>(DEFAULTS);
  useEffect(() => {
    void readSettings().then(setSettings);
  }, []);
  const shortcuts =
    import.meta.env.FIREFOX || import.meta.env.SAFARI
      ? undefined
      : () => void browser.tabs.create({ url: "chrome://extensions/shortcuts" });
  return (
    <OptionsView
      settings={settings}
      onChange={(change) => void writeSettings(change).then(setSettings)}
      {...(shortcuts === undefined ? {} : { onShortcuts: shortcuts })}
    />
  );
}
