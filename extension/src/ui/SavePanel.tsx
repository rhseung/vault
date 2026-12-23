import { type ReactNode, useState } from "react";

import { Button, IconButton } from "./Button";
import { FieldRow } from "./FieldRow";
import { EyeIcon, FingerprintIcon, FolderIcon, GlobeIcon } from "./icons";
import { Panel } from "./Panel";

type SavePanelProps = {
  site: string;
  kind: "login" | "passkey";
  user: string;
  password?: string;
  itemTitle?: string;
  vault?: string;
  saving?: boolean;
  update?: boolean;
  onUnlock?: () => void;
  name?: string;
  onName?: (name: string) => void;
  onSave: () => void;
  onDismiss: () => void;
  onNever?: () => void;
  onClose: () => void;
};

const DOTS = "●";

function Chip({ icon, text }: { icon: ReactNode; text: string }) {
  return (
    <span className="chip">
      {icon}
      {text}
    </span>
  );
}

export function SavePanel({
  site,
  kind,
  user,
  password,
  itemTitle,
  vault = "개인",
  saving = false,
  update = false,
  onUnlock,
  name,
  onName,
  onSave,
  onDismiss,
  onNever,
  onClose,
}: SavePanelProps) {
  const [shown, setShown] = useState(false);
  const title =
    kind === "passkey"
      ? `${site} 패스키 저장`
      : update
        ? `${site} 비밀번호 업데이트`
        : `${site} 저장`;
  return (
    <Panel
      title={title}
      site={site}
      onClose={onClose}
      footer={
        <>
          {onNever === undefined ? (
            <Button onClick={onDismiss}>{kind === "passkey" ? "다른 곳에 저장" : "안 함"}</Button>
          ) : (
            <Button onClick={onNever}>이 사이트는 안 함</Button>
          )}
          <span className="panel__actions">
            {onNever === undefined ? null : <Button onClick={onDismiss}>나중에</Button>}
            <Button kind="primary" disabled={saving} onClick={onUnlock ?? onSave}>
              {kind === "passkey" || onUnlock !== undefined ? <FingerprintIcon size={14} /> : null}
              {onUnlock !== undefined ? "잠금 해제" : update ? "업데이트" : "저장"}
            </Button>
          </span>
        </>
      }
    >
      <div className="card">
        {onName === undefined ? null : (
          <FieldRow label="이름">
            <input
              className="field-row__input"
              aria-label="이름"
              value={name ?? ""}
              onChange={(event) => onName(event.target.value)}
            />
          </FieldRow>
        )}
        <FieldRow label="아이디">{user}</FieldRow>
        {password === undefined ? null : (
          <FieldRow
            label="비밀번호"
            actions={
              <IconButton
                label={shown ? "비밀번호 가리기" : "비밀번호 보기"}
                aria-pressed={shown}
                onClick={() => setShown(!shown)}
              >
                <EyeIcon />
              </IconButton>
            }
          >
            {shown ? (
              <span className="code">{password}</span>
            ) : (
              <span className="dots">{DOTS.repeat(Math.min(password.length, 12))}</span>
            )}
          </FieldRow>
        )}
        {itemTitle === undefined ? null : (
          <FieldRow label="항목">
            <Chip icon={<GlobeIcon size={13} />} text={itemTitle} />
          </FieldRow>
        )}
        <FieldRow label="보관함">
          <Chip icon={<FolderIcon size={13} />} text={vault} />
        </FieldRow>
      </div>
    </Panel>
  );
}
