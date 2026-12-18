type TagTone = "neutral" | "accent" | "warning" | "danger" | "success";

export function Tag({ text, tone = "neutral" }: { text: string; tone?: TagTone }) {
  return <span className={`tag tag--${tone}`}>{text}</span>;
}
