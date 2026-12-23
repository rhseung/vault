// 직접 친 칸이나 포커스된 버튼의 Enter는 페이지 것이다. 패널이 가져가면 폼이 제출되지 않는다.
export function enterBelongsToPage(event: KeyboardEvent): boolean {
  const target = event.target;
  if (target instanceof HTMLInputElement) {
    return target.value !== "";
  }
  return target instanceof Element && target.closest("button, a, textarea, select") !== null;
}
