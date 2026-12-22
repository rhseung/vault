import {
  BRIDGE,
  type CredentialJSON,
  fromBase64Url,
  PAGE,
  type Reply,
  type Request,
  toBase64Url,
} from "./wire";

let next = 0;

function ask(request: Request): Promise<Reply> {
  next += 1;
  const id = `${Date.now()}-${next}`;
  return new Promise((done) => {
    const listen = (event: MessageEvent) => {
      const data = event.data as { source?: string; id?: string; reply?: Reply } | null;
      if (
        event.source !== window ||
        data?.source !== BRIDGE ||
        data.id !== id ||
        data.reply === undefined
      ) {
        return;
      }
      window.removeEventListener("message", listen);
      done(data.reply);
    };
    window.addEventListener("message", listen);
    window.postMessage({ source: PAGE, id, request }, window.location.origin);
  });
}

function own(target: object, values: Record<string, unknown>) {
  for (const [key, value] of Object.entries(values)) {
    Object.defineProperty(target, key, { value, enumerable: true });
  }
}

// 진짜 PublicKeyCredential은 만들 수 없어서, 프로토타입을 맞추고 같은 이름의 값을 자기 속성으로 둔다.
function credential(json: CredentialJSON): PublicKeyCredential {
  const r = json.response as Record<string, string | number | string[]>;
  const response = Object.create(
    "attestationObject" in r
      ? AuthenticatorAttestationResponse.prototype
      : AuthenticatorAssertionResponse.prototype,
  ) as object;
  own(response, {
    clientDataJSON: fromBase64Url(r["clientDataJSON"] as string),
    ...("attestationObject" in r
      ? {
          attestationObject: fromBase64Url(r["attestationObject"] as string),
          getTransports: () => r["transports"],
          getAuthenticatorData: () => fromBase64Url(r["authenticatorData"] as string),
          getPublicKey: () => fromBase64Url(r["publicKey"] as string),
          getPublicKeyAlgorithm: () => r["publicKeyAlgorithm"],
        }
      : {
          authenticatorData: fromBase64Url(r["authenticatorData"] as string),
          signature: fromBase64Url(r["signature"] as string),
          userHandle: r["userHandle"] ? fromBase64Url(r["userHandle"] as string) : null,
        }),
  });
  const out = Object.create(PublicKeyCredential.prototype) as object;
  own(out, {
    id: json.id,
    rawId: fromBase64Url(json.rawId),
    type: json.type,
    authenticatorAttachment: json.authenticatorAttachment,
    response,
    getClientExtensionResults: () => json.clientExtensionResults,
    toJSON: () => json,
  });
  return out as PublicKeyCredential;
}

function settle(
  reply: Reply,
  fallback: () => Promise<Credential | null>,
): Promise<Credential | null> {
  if ("credential" in reply) {
    return Promise.resolve(credential(reply.credential));
  }
  if ("error" in reply) {
    return Promise.reject(new DOMException(reply.error.message, reply.error.name));
  }
  return fallback();
}

export function install() {
  const container = navigator.credentials;
  if (container === undefined) {
    return;
  }
  const create = container.create.bind(container);
  const get = container.get.bind(container);

  container.create = async (options?: CredentialCreationOptions) => {
    const key = options?.publicKey;
    if (key === undefined) {
      return create(options);
    }
    const reply = await ask({
      action: "create",
      options: {
        rp: { ...(key.rp.id === undefined ? {} : { id: key.rp.id }), name: key.rp.name },
        user: {
          id: toBase64Url(key.user.id),
          name: key.user.name,
          display_name: key.user.displayName,
        },
        challenge: toBase64Url(key.challenge),
        algorithms: key.pubKeyCredParams.map((p) => p.alg),
        exclude: (key.excludeCredentials ?? []).map((c) => toBase64Url(c.id)),
      },
    });
    return settle(reply, () => create(options));
  };

  container.get = async (options?: CredentialRequestOptions) => {
    const key = options?.publicKey;
    // 조건부 UI(자동완성 목록 안의 패스키)는 인라인 메뉴가 맡을 때까지 브라우저 기본 동작으로 둔다.
    if (key === undefined || options?.mediation === "conditional") {
      return get(options);
    }
    const reply = await ask({
      action: "get",
      options: {
        ...(key.rpId === undefined ? {} : { rp_id: key.rpId }),
        challenge: toBase64Url(key.challenge),
        allow: (key.allowCredentials ?? []).map((c) => toBase64Url(c.id)),
      },
    });
    return settle(reply, () => get(options));
  };
}
