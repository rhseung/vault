import { useState } from "react";

import { Button } from "./Button";
import { FingerprintIcon } from "./icons";
import { ItemIcon } from "./List";
import { Panel } from "./Panel";

export type PasskeyChoice = {
  credential: string;
  title: string;
  username: string;
  color?: string | null;
};

type PasskeyPickerProps = {
  site: string;
  choices: PasskeyChoice[];
  onPick: (credential: string) => void;
  onClose: () => void;
};

export function PasskeyPicker({ site, choices, onPick, onClose }: PasskeyPickerProps) {
  const [selected, setSelected] = useState(0);
  return (
    <Panel title={`${site} 로그인`} site={site} onClose={onClose}>
      <div className="list" role="listbox">
        {choices.map((choice, index) => (
          <div
            key={choice.credential}
            className="list-row"
            role="option"
            aria-selected={index === selected}
            onMouseEnter={() => setSelected(index)}
          >
            <span className="list-row__icon" aria-hidden="true">
              <ItemIcon
                title={choice.username === "" ? choice.title : choice.username}
                color={choice.color}
              />
            </span>
            <span className="list-row__text">
              <span className="list-row__title">
                {choice.username === "" ? choice.title : choice.username}
              </span>
              <span className="list-row__subtitle">패스키</span>
            </span>
            <Button
              kind={index === selected ? "primary" : "secondary"}
              onClick={() => onPick(choice.credential)}
            >
              <FingerprintIcon size={13} />
              로그인
            </Button>
          </div>
        ))}
      </div>
    </Panel>
  );
}
