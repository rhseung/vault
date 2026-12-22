export type GeneratedPassword = { kind: "strong" | "alphanumeric" | "passphrase"; value: string };

export const GENERATED_TITLES: Record<GeneratedPassword["kind"], string> = {
  strong: "강력한 비밀번호",
  alphanumeric: "영문과 숫자",
  passphrase: "단어",
};
