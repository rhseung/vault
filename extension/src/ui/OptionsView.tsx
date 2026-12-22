import { Button } from "./Button";
import { FieldGroup, FieldRow } from "./FieldRow";
import { Switch } from "./Switch";

import type { Settings } from "../platform/settings";

type OptionsViewProps = {
  settings: Settings;
  onChange: (change: Partial<Settings>) => void;
  onShortcuts?: () => void;
};

const ROWS: { key: keyof Settings; label: string; value: string }[] = [
  { key: "inlineMenu", label: "입력란", value: "옆에 Vault 메뉴 띄우기" },
  { key: "accountPanel", label: "로그인 화면", value: "이 사이트의 로그인 띄우기" },
  { key: "codePanel", label: "인증 코드 칸", value: "방금 채운 로그인의 코드 띄우기" },
  { key: "saveOffer", label: "로그인한 뒤", value: "새 로그인 저장 묻기" },
];

export function OptionsView({ settings, onChange, onShortcuts }: OptionsViewProps) {
  return (
    <main className="vault-root options">
      <FieldGroup title="채우기">
        {ROWS.map((row) => (
          <FieldRow
            key={row.key}
            label={row.label}
            actions={
              <Switch
                label={row.value}
                on={settings[row.key]}
                onChange={(on) => onChange({ [row.key]: on })}
              />
            }
          >
            {row.value}
          </FieldRow>
        ))}
      </FieldGroup>
      {onShortcuts === undefined ? null : (
        <FieldGroup title="단축키">
          <FieldRow label="브라우저 단축키" actions={<Button onClick={onShortcuts}>바꾸기</Button>}>
            확장 단축키 설정
          </FieldRow>
        </FieldGroup>
      )}
    </main>
  );
}
