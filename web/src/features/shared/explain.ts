/**
 * The gateway's error codes (docs/api.md, "Errors") in plain words: what
 * happened, for someone who does not know what a code is.
 */
import { msg } from '@lingui/core/macro';
import type { MessageDescriptor } from '@lingui/core';

const REASONS: Record<string, MessageDescriptor> = {
  invalid_api_key: msg`it needs a gateway key`,
  model_not_found: msg`the gateway does not know this route or model`,
  invalid_request: msg`it could not use the request as sent`,
  unsupported_format: msg`it does not take this file type`,
  unsupported_language: msg`it does not take this language`,
  unsupported_capability: msg`it cannot do this, for example with this voice`,
  chain_kind_mismatch: msg`this route is for the other direction`,
  input_too_large: msg`the text or the recording is longer than it takes`,
  provider_quota: msg`it is out of quota for now`,
  provider_auth: msg`it did not accept its key`,
  provider_error: msg`it had a problem of its own`,
  chain_exhausted: msg`no service of the route could answer`,
  provider_timeout: msg`it took too long to answer`,
  request_timeout: msg`the upload took too long`,
  forbidden_host: msg`the gateway refused this page's address`,
  network: msg`the gateway did not answer`,
  stream_broken: msg`the service stopped part-way`,
  client_closed: msg`the app left before the end`,
  too_many_sessions: msg`too many live transcriptions are open already`,
  not_signed_in: msg`you are signed out; sign in again`,
};

/** Why an attempt or a request failed, in plain words. */
export function reason(code: string): MessageDescriptor {
  return REASONS[code] ?? msg`it gave the error ${code}`;
}
