import type { AppError } from "./protocol";

type Answer = { answer?: Record<string, unknown>; refused?: AppError };
type Commands = {
  ask: (action: string, context: Record<string, unknown>) => Promise<Answer>;
  send: (action: string, context: unknown, after?: string, from?: string) => Promise<boolean>;
  tell: (error: AppError) => void;
};

function bytes(encoded: string): ArrayBuffer {
  const base64 = encoded.replaceAll("-", "+").replaceAll("_", "/");
  const binary = window.atob(base64 + "=".repeat((4 - (base64.length % 4)) % 4));
  const decoded = Uint8Array.from(binary, (character) => character.charCodeAt(0));
  return decoded.buffer;
}

function encoded(buffer: ArrayBuffer): string {
  let binary = "";
  for (const byte of new Uint8Array(buffer)) binary += String.fromCharCode(byte);
  return window.btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

function object(value: unknown): Record<string, unknown> {
  if (value == null || typeof value !== "object" || Array.isArray(value)) {
    throw new Error("The passkey ceremony answer has the wrong shape");
  }
  return value as Record<string, unknown>;
}

function text(value: unknown): string {
  if (typeof value !== "string" || value === "") {
    throw new Error("The passkey ceremony answer has no ceremony id");
  }
  return value;
}

function descriptors(value: unknown): PublicKeyCredentialDescriptor[] {
  if (!Array.isArray(value)) return [];
  return value.map((given) => {
    const descriptor = object(given);
    return { ...descriptor, id: bytes(text(descriptor.id)) } as PublicKeyCredentialDescriptor;
  });
}

function creationOptions(answer: Record<string, unknown>): PublicKeyCredentialCreationOptions {
  const given = object(object(answer.options).publicKey);
  const user = object(given.user);
  return {
    ...given,
    challenge: bytes(text(given.challenge)),
    user: { ...user, id: bytes(text(user.id)) } as PublicKeyCredentialUserEntity,
    excludeCredentials: descriptors(given.excludeCredentials),
  } as PublicKeyCredentialCreationOptions;
}

function requestOptions(answer: Record<string, unknown>): PublicKeyCredentialRequestOptions {
  const given = object(object(answer.options).publicKey);
  return {
    ...given,
    challenge: bytes(text(given.challenge)),
    allowCredentials: descriptors(given.allowCredentials),
  } as PublicKeyCredentialRequestOptions;
}

function registrationResponse(credential: PublicKeyCredential): Record<string, unknown> {
  const response = credential.response as AuthenticatorAttestationResponse;
  return {
    id: credential.id,
    rawId: encoded(credential.rawId),
    type: credential.type,
    response: {
      attestationObject: encoded(response.attestationObject),
      clientDataJSON: encoded(response.clientDataJSON),
      transports: response.getTransports(),
    },
    clientExtensionResults: credential.getClientExtensionResults(),
  };
}

function authenticationResponse(credential: PublicKeyCredential): Record<string, unknown> {
  const response = credential.response as AuthenticatorAssertionResponse;
  return {
    id: credential.id,
    rawId: encoded(credential.rawId),
    type: credential.type,
    response: {
      authenticatorData: encoded(response.authenticatorData),
      clientDataJSON: encoded(response.clientDataJSON),
      signature: encoded(response.signature),
      userHandle: response.userHandle ? encoded(response.userHandle) : null,
    },
    clientExtensionResults: credential.getClientExtensionResults(),
  };
}

function supported(): boolean {
  return (
    window.isSecureContext &&
    typeof window.PublicKeyCredential !== "undefined" &&
    typeof navigator.credentials?.create === "function" &&
    typeof navigator.credentials?.get === "function"
  );
}

function atCanonicalOrigin(options: PublicKeyCredentialCreationOptions | PublicKeyCredentialRequestOptions): boolean {
  const rpId = "rp" in options ? options.rp.id : options.rpId;
  return typeof rpId === "string" && rpId === window.location.hostname;
}

async function begin(
  action: string,
  context: Record<string, unknown>,
  commands: Commands,
): Promise<Record<string, unknown> | null> {
  const started = await commands.ask(action, context);
  if (started.refused) {
    commands.tell(started.refused);
    return null;
  }
  return started.answer ?? null;
}

export async function runPasskey(
  action: string,
  context: unknown,
  after: string | undefined,
  from: string | undefined,
  commands: Commands,
): Promise<boolean> {
  if (!supported()) {
    commands.tell({ code: "passkey.unsupported" });
    return false;
  }
  try {
    if (action === "auth.passkey_register") {
      const started = await begin("auth.passkey_register", object(context), commands);
      if (!started) return false;
      const options = creationOptions(started);
      if (!atCanonicalOrigin(options)) {
        commands.tell({ code: "passkey.canonical_origin_required" });
        return false;
      }
      const credential = await navigator.credentials.create({ publicKey: options });
      if (!(credential instanceof PublicKeyCredential)) throw new Error("No passkey was created");
      return commands.send(
        "auth.passkey_register_finish",
        { ceremony: text(started.ceremony), response: registrationResponse(credential) },
        after,
        from,
      );
    }
    const started = await begin("auth.passkey_start", {}, commands);
    if (!started) return false;
    const options = requestOptions(started);
    if (!atCanonicalOrigin(options)) {
      commands.tell({ code: "passkey.canonical_origin_required" });
      return false;
    }
    const credential = await navigator.credentials.get({ publicKey: options });
    if (!(credential instanceof PublicKeyCredential)) throw new Error("No passkey was selected");
    return commands.send(
      "auth.passkey_finish",
      { ceremony: text(started.ceremony), response: authenticationResponse(credential) },
      after,
      from,
    );
  } catch (error) {
    const cancelled = error instanceof DOMException && error.name === "NotAllowedError";
    commands.tell({ code: cancelled ? "passkey.cancelled" : "passkey.browser_failed" });
    return false;
  }
}
