type SwitchProps = {
  label: string;
  on: boolean;
  onChange: (on: boolean) => void;
};

// 라벨은 행 제목이 이미 보여 주므로 화면 읽기에만 넘긴다.
export function Switch({ label, on, onChange }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      className="switch"
      onClick={() => onChange(!on)}
    />
  );
}
