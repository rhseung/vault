export type Settings = {
  inlineMenu: boolean;
  accountPanel: boolean;
  saveOffer: boolean;
  codePanel: boolean;
};

export const DEFAULTS: Settings = {
  inlineMenu: true,
  accountPanel: true,
  saveOffer: true,
  codePanel: true,
};

const KEY = "settings";

// 브라우저 계정으로 동기화되는 저장소에 둔다. 값이 아니라 켜고 끄는 것뿐이다.
export async function readSettings(): Promise<Settings> {
  const stored = (await browser.storage.sync.get(KEY))[KEY] as Partial<Settings> | undefined;
  return { ...DEFAULTS, ...stored };
}

export async function writeSettings(change: Partial<Settings>): Promise<Settings> {
  const next = { ...(await readSettings()), ...change };
  await browser.storage.sync.set({ [KEY]: next });
  return next;
}
