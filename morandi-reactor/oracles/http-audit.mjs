// graphql-http's server audits. Every MUST passes. A SHOULD or a MAY that does not is in `ALLOWED`
// with its reason, and each entry of `ALLOWED` fails as it says: a change either way is seen.

import { auditServer } from 'graphql-http';

import { finish, report, serverUrl } from './cases.mjs';

// GraphQL-over-HTTP draft (commit c64a8063c9e33219c94b99893d98270e677d63b3), "Status Codes":
const DRAFT_NOT_WELL_FORMED =
  'draft c64a8063: "If the request is not a well-formed GraphQL-over-HTTP request, status code `422` SHOULD be used."';
const DRAFT_PARSE =
  'draft c64a8063: "If the GraphQL document in the request cannot be parsed, status code `400` SHOULD be used."';
const DRAFT_VARIABLES =
  'draft c64a8063: "If the variable values cannot be coerced to match the operation\'s variable definitions, status code `422` SHOULD be used."';

/** The audits of level SHOULD or MAY that the server does not pass: the audit's id, and why. */
const ALLOWED = new Map([
  ['423L', DRAFT_NOT_WELL_FORMED],
  ['LKJ0', DRAFT_NOT_WELL_FORMED],
  ['LKJ1', DRAFT_NOT_WELL_FORMED],
  ['LKJ2', DRAFT_NOT_WELL_FORMED],
  ['LKJ3', DRAFT_NOT_WELL_FORMED],
  ['6C00', DRAFT_NOT_WELL_FORMED],
  ['6C01', DRAFT_NOT_WELL_FORMED],
  ['6C02', DRAFT_NOT_WELL_FORMED],
  ['6C03', DRAFT_NOT_WELL_FORMED],
  ['4760', DRAFT_NOT_WELL_FORMED],
  ['4761', DRAFT_NOT_WELL_FORMED],
  ['4762', DRAFT_NOT_WELL_FORMED],
  ['4763', DRAFT_NOT_WELL_FORMED],
  ['58B0', DRAFT_NOT_WELL_FORMED],
  ['58B1', DRAFT_NOT_WELL_FORMED],
  ['58B2', DRAFT_NOT_WELL_FORMED],
  ['58B3', DRAFT_NOT_WELL_FORMED],
  ['3E3A', DRAFT_NOT_WELL_FORMED],
  ['572B', DRAFT_PARSE],
  ['FDE2', DRAFT_PARSE],
  ['7B9B', DRAFT_VARIABLES],
  ['86EE', DRAFT_VARIABLES],
]);

const url = serverUrl();
const results = await auditServer({
  url,
  fetchFn: (input, init) => fetch(input, { ...init, signal: AbortSignal.timeout(10_000) }),
});

let failed = 0;
const fail = (name, why) => {
  failed += 1;
  report(name, why);
};
const met = new Set();
for (const result of results) {
  const name = `${result.id} ${result.name}`;
  const reason = ALLOWED.get(result.id);
  if (reason !== undefined) met.add(result.id);
  if (result.status === 'ok') {
    if (reason === undefined) report(name);
    else fail(name, 'it passes, and is listed as one that does not');
  } else if (result.name.startsWith('MUST') || reason === undefined) {
    fail(name, `${result.reason} (${result.response?.status})`);
  } else {
    report(`${name} [allowed: ${reason}]`);
  }
}
for (const id of ALLOWED.keys()) {
  if (!met.has(id)) fail(id, 'it is listed, and there is no such audit');
}
finish(results.length, failed);
