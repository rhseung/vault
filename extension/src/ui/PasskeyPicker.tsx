import { useEffect } from "react";

import { Button } from "./Button";
import { Glyph } from "./Glyph";
import { ListRow, Monogram } from "./List";

export type PasskeyChoice = { credential: string; title: string; username: string };

type PasskeyPickerProps = {
  site: string;
  choices: PasskeyChoice[];
  onPick: (credential: string) => void;
  onClose: () => void;
};

export function PasskeyPicker({ site, choices, onPick, onClose }: PasskeyPickerProps) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose]);

  return (
    <div className="vault-root passkey-picker card" role="dialog" aria-label={`${site} 패스키`}>
      <div className="passkey-picker__header">
        <Glyph size={18} />
        <span className="passkey-picker__title">{site}</span>
      </div>
      <div className="list" role="listbox">
        {choices.map((choice) => (
          <ListRow
            key={choice.credential}
            title={choice.username === "" ? choice.title : choice.username}
            {...(choice.username === "" ? {} : { subtitle: choice.title })}
            icon={
              <Monogram
                text={choice.title}
                background="var(--color-fill)"
                foreground="var(--color-text-secondary)"
              />
            }
            onSelect={() => onPick(choice.credential)}
          />
        ))}
      </div>
      <div className="passkey-picker__footer">
        <Button onClick={onClose}>취소</Button>
      </div>
    </div>
  );
}
