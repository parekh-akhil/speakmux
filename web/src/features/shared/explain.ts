/**
 * The gateway's error codes (docs/api.md, "Errors") in plain words: what
 * happened, for someone who does not know what a code is.
 */
import { msg } from '@lingui/core/macro';
import type { MessageDescriptor } from '@lingui/core';
import type { GatewayError } from '../../api/gateway';

const REASONS: Record<string, MessageDescriptor> = {
  invalid_api_key: msg`it needs a gateway key`,
  model_not_found: msg`the gateway does not know this route or model`,
  invalid_request: msg`it could not use the request as sent`,
  unsupported_format: msg`it does not take this file type`,
  unsupported_language: msg`it does not take this language`,
  unsupported_capability: msg`it cannot do what the request asks for`,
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

/** Why `error` came, in plain words: more than its code says, when it names the model. */
export function reasonOf(error: GatewayError): MessageDescriptor {
  // The gateway names the field only for a model that is not downloaded.
  return error.code === 'provider_error' && error.param === 'model'
    ? msg`this model is not on this computer yet; it can be downloaded on Services`
    : reason(error.code);
}

/** The codes whose message says what of the request the gateway could not do. */
const ABOUT_THE_REQUEST = [
  'invalid_request',
  'unsupported_format',
  'unsupported_language',
  'unsupported_capability',
  'input_too_large',
];

/**
 * The gateway's own reason for `error`, in its words, when it says more than
 * the code: the message of an error about the request. It is fixed English
 * text and holds nothing of the request, a key or a service.
 */
export function ownReason(error: GatewayError): string | null {
  return ABOUT_THE_REQUEST.includes(error.code) && error.message ? error.message : null;
}
