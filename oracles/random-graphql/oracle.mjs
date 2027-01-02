// Persistent NDJSON differential worker driving graphql-js v17.2.0.
//
// Reads one JSON-encoded test program per line from stdin and writes one JSON verdict per line to
// stdout. Keeps one V8 process alive across 10,000+ programs so execution finishes in seconds.

import { createInterface } from 'node:readline';
import {
  GraphQLInterfaceType,
  GraphQLObjectType,
  GraphQLUnionType,
  buildSchema,
  executeSync,
  getOperationAST,
  parse,
  specifiedRules,
  validate,
  version,
} from 'graphql';

const EXPECTED_VERSION = '17.2.0';
if (version !== EXPECTED_VERSION) {
  process.stderr.write(
    `oracle.mjs: expected graphql ${EXPECTED_VERSION}, found ${version}; run npm ci\n`,
  );
  process.exit(2);
}

const ROOT_QUERY = Symbol('ROOT_QUERY');
const ROOT_MUTATION = Symbol('ROOT_MUTATION');

function formatCanonicalNumber(n) {
  if (Object.is(n, -0)) return '0';
  return String(n);
}

function formatCanonicalValue(v) {
  if (v === null) return 'null';
  if (typeof v === 'boolean') return v ? 'true' : 'false';
  if (typeof v === 'number') return formatCanonicalNumber(v);
  if (typeof v === 'string') return JSON.stringify(v);
  if (Array.isArray(v)) {
    return `[${v.map(formatCanonicalValue).join(',')}]`;
  }
  if (typeof v === 'object') {
    const keys = Object.keys(v).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
    const entries = [];
    for (const k of keys) {
      if (v[k] !== undefined) {
        entries.push(`${JSON.stringify(k)}:${formatCanonicalValue(v[k])}`);
      }
    }
    return `{${entries.join(',')}}`;
  }
  return 'undefined';
}

function formatCanonicalArgs(args) {
  if (!args || typeof args !== 'object') return '';
  const keys = Object.keys(args).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  const parts = [];
  for (const k of keys) {
    if (args[k] !== undefined) {
      parts.push(`${k}=${formatCanonicalValue(args[k])}`);
    }
  }
  return parts.join(',');
}

function materializeWorldVal(val, world) {
  if (val === null || val === undefined) return null;
  if (typeof val !== 'object') return val;
  if (Array.isArray(val)) {
    return val.map((item) => materializeWorldVal(item, world));
  }
  if (val.$kind === 'obj') {
    const inst = world.objects[val.idx];
    return { __typename: inst.typeName, __objIdx: val.idx };
  }
  if (val.$kind === 'nan') return Number.NaN;
  if (val.$kind === 'inf') return Number.POSITIVE_INFINITY;
  if (val.$kind === 'neg_inf') return Number.NEGATIVE_INFINITY;
  return val;
}

function evalPlan(plan, args, ctx) {
  if (!plan) return null;
  switch (plan.kind) {
    case 'value':
      return materializeWorldVal(plan.val, ctx.world);
    case 'echo':
      return `${plan.prefix}(${formatCanonicalArgs(args)})`;
    case 'mut_step':
      ctx.step += 1;
      return plan.base + ctx.step;
    case 'mut_echo':
      ctx.step += 1;
      return `${plan.prefix}#${ctx.step}(${formatCanonicalArgs(args)})`;
    case 'error':
      throw new Error(plan.message);
    case 'mut_error':
      ctx.step += 1;
      throw new Error(`${plan.message}#${ctx.step}`);
    default:
      throw new Error(`unknown plan kind: ${plan.kind}`);
  }
}

function wireSchema(schema) {
  const queryType = schema.getQueryType();
  const mutationType = schema.getMutationType();
  const typeMap = schema.getTypeMap();
  for (const [typeName, type] of Object.entries(typeMap)) {
    if (typeName.startsWith('__')) continue;
    if (type instanceof GraphQLObjectType) {
      const isQuery = queryType && typeName === queryType.name;
      const isMutation = mutationType && typeName === mutationType.name;
      const fields = type.getFields();
      for (const [fieldName, field] of Object.entries(fields)) {
        field.resolve = (parent, args, ctx) => {
          let plan = null;
          if (parent === ROOT_QUERY && isQuery) {
            plan = ctx.world.query[fieldName];
          } else if (parent === ROOT_MUTATION && isMutation) {
            plan = ctx.world.mutation[fieldName];
          } else if (parent && typeof parent === 'object' && parent.__objIdx !== undefined) {
            plan = ctx.world.objects[parent.__objIdx].fields[fieldName];
          }
          return evalPlan(plan, args, ctx);
        };
      }
    } else if (type instanceof GraphQLInterfaceType || type instanceof GraphQLUnionType) {
      type.resolveType = (val) => (val && typeof val === 'object' ? val.__typename : undefined);
    }
  }
}

function mapJsRuleToSection(ruleName, message) {
  switch (ruleName) {
    case 'ExecutableDefinitionsRule':
      return '5.1.1';
    case 'KnownOperationTypesRule':
      return '5.2.1.1';
    case 'UniqueOperationNamesRule':
      return '5.2.2.1';
    case 'LoneAnonymousOperationRule':
      return '5.2.3.1';
    case 'SingleFieldSubscriptionsRule':
      return '5.2.4.1';
    case 'FieldsOnCorrectTypeRule':
      return '5.3.1';
    case 'OverlappingFieldsCanBeMergedRule':
      return '5.3.2';
    case 'ScalarLeafsRule':
      return '5.3.3';
    case 'KnownArgumentNamesRule':
      return '5.4.1';
    case 'UniqueArgumentNamesRule':
      return '5.4.2';
    case 'ProvidedRequiredArgumentsRule':
      return '5.4.3';
    case 'UniqueFragmentNamesRule':
      return '5.5.1.1';
    case 'KnownTypeNamesRule':
      return '5.5.1.2/known-type';
    case 'FragmentsOnCompositeTypesRule':
      return '5.5.1.3';
    case 'NoUnusedFragmentsRule':
      return '5.5.1.4';
    case 'KnownFragmentNamesRule':
      return '5.5.2.1';
    case 'NoFragmentCyclesRule':
      return '5.5.2.2';
    case 'PossibleFragmentSpreadsRule':
      return '5.5.2.3';
    case 'ValuesOfCorrectTypeRule':
      if (message.includes('not to include unknown field')) return '5.6.2';
      if (message.includes('to include required field')) return '5.6.4';
      return '5.6.1';
    case 'UniqueInputFieldNamesRule':
      return '5.6.3';
    case 'KnownDirectivesRule':
      if (message.includes('may not be used on')) return '5.7.2';
      return '5.7.1';
    case 'UniqueDirectivesPerLocationRule':
      return '5.7.3';
    case 'UniqueVariableNamesRule':
      return '5.8.1';
    case 'VariablesAreInputTypesRule':
      return '5.8.2';
    case 'NoUndefinedVariablesRule':
      return '5.8.3';
    case 'NoUnusedVariablesRule':
      return '5.8.4';
    case 'VariablesInAllowedPositionRule':
      return '5.8.5';
    default:
      return ruleName;
  }
}

const SCHEMA_CACHE_MAX = 64;
const schemaCache = new Map();

function getOrBuildWiredSchema(sdl) {
  const cached = schemaCache.get(sdl);
  if (cached) {
    schemaCache.delete(sdl);
    schemaCache.set(sdl, cached);
    return cached;
  }
  const built = buildSchema(sdl);
  wireSchema(built);
  if (schemaCache.size >= SCHEMA_CACHE_MAX) {
    const oldest = schemaCache.keys().next().value;
    schemaCache.delete(oldest);
  }
  schemaCache.set(sdl, built);
  return built;
}

function runProgram(req) {
  let schema;
  try {
    schema = getOrBuildWiredSchema(req.schema);
  } catch (err) {
    return { stage: 'schema_error', errors: [String(err.message || err)] };
  }

  let doc;
  try {
    doc = parse(req.document);
  } catch (err) {
    return { stage: 'syntax_error', errors: [String(err.message || err)] };
  }

  const allValErrors = validate(schema, doc, specifiedRules);
  if (allValErrors.length > 0) {
    const sections = new Set();
    const rawRules = new Set();
    const messages = [];
    for (const rule of specifiedRules) {
      const ruleErrs = validate(schema, doc, [rule]);
      for (const e of ruleErrs) {
        rawRules.add(rule.name);
        sections.add(mapJsRuleToSection(rule.name, e.message));
        messages.push(`${rule.name}: ${e.message}`);
      }
    }
    return {
      stage: 'validation_error',
      rules: Array.from(sections).sort(),
      rawRules: Array.from(rawRules).sort(),
      messages,
    };
  }

  if (req.validateOnly) {
    return { stage: 'valid' };
  }

  const selectedOp = getOperationAST(doc, req.operationName ?? undefined);
  const rootOp =
    selectedOp && selectedOp.operation === 'mutation' ? ROOT_MUTATION : ROOT_QUERY;
  const ctx = { step: 0, world: req.world };
  const result = executeSync({
    schema,
    document: doc,
    rootValue: rootOp,
    contextValue: ctx,
    variableValues: req.variables ?? undefined,
    operationName: req.operationName ?? undefined,
  });

  const hasData = Object.prototype.hasOwnProperty.call(result, 'data');
  const errors = (result.errors ?? []).map((e) => ({
    message: e.message,
    path: e.path === undefined ? null : e.path,
  }));

  return {
    stage: 'execution',
    hasData,
    data: hasData ? result.data : null,
    errors,
  };
}

const rl = createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on('line', (line) => {
  if (!line.trim()) return;
  let out;
  try {
    const req = JSON.parse(line);
    out = runProgram(req);
  } catch (err) {
    out = { stage: 'harness_error', errors: [String(err.stack || err)] };
  }
  process.stdout.write(`${JSON.stringify(out)}\n`);
});
