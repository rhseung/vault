import { mountPanel } from "../../ui/mount";
import { type PasskeyChoice, PasskeyPicker } from "../../ui/PasskeyPicker";
import { SavePanel } from "../../ui/SavePanel";

export function pick(choices: PasskeyChoice[]): Promise<string | undefined> {
  return new Promise((done) => {
    // 다른 패널이 덮어 닫아도 답을 주지 않으면 페이지의 요청이 끝나지 않는다.
    const panel = mountPanel(() => done(undefined), true);
    const finish = (credential: string | undefined) => {
      done(credential);
      panel.close();
    };
    panel.render(
      <PasskeyPicker
        site={window.location.hostname}
        choices={choices}
        onPick={(credential) => finish(credential)}
        onClose={() => finish(undefined)}
      />,
    );
  });
}

// 새 패스키는 저장할 곳을 보여 주고 확인을 받는다. "다른 곳에 저장"이면 브라우저 기본 창으로 넘긴다.
export function confirmCreate(user: string, title: string): Promise<boolean> {
  return new Promise((done) => {
    const panel = mountPanel(() => done(false), true);
    const finish = (save: boolean) => {
      done(save);
      panel.close();
    };
    panel.render(
      <SavePanel
        site={window.location.hostname}
        kind="passkey"
        user={user}
        itemTitle={title}
        onSave={() => finish(true)}
        onDismiss={() => finish(false)}
        onClose={() => finish(false)}
      />,
    );
  });
}
