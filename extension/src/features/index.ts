import type { Feature } from "./feature";

// features/<이름>/feature.ts 파일 하나가 기능 하나다. 파일을 추가하면 여기에 오른다.
const modules = import.meta.glob<{ feature: Feature }>("./*/feature.ts", { eager: true });

export const features: Feature[] = Object.values(modules).map((module) => module.feature);
