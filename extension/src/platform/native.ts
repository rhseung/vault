import type { OpId } from "../generated/registry";

export const NATIVE_HOST = "me.rhseung.vault";

export type Response =
  | { ok: unknown }
  | { error: { code: string; message: string } }
  | { "needs-approval": { op: string; message: string; id?: string } };

export async function call(op: OpId, input: unknown): Promise<Response> {
  return (await browser.runtime.sendNativeMessage(NATIVE_HOST, { op, input })) as Response;
}
