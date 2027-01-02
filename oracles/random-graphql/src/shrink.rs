//! Deterministic minimizer (shrinker) for differential mismatches between `morandi` and
//! `graphql-js` v17.2.0.
//!
//! Given a failing [`Program`], shrinks `use_fast_read`, `variables_json`, `world`, `document`,
//! and `schema_sdl` while re-verifying against BOTH engines that the exact mismatch category
//! continues to reproduce (never degenerating into a schema/syntax error).

use crate::{
  compare::{Mismatch, compare_for_op},
  model::{EngineOutcome, FieldPlan, Program, ResolverWorld, WorldVal},
  morandi_runner::run_morandi,
  node_oracle::NodeOracle,
};

/// Result of minimizing a failing program.
#[derive(Clone, Debug)]
pub struct MinimizedFinding {
  pub program: Program,
  pub morandi: EngineOutcome,
  pub js: EngineOutcome,
  pub mismatch: Mismatch,
  pub eval_count: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MismatchKind {
  Stage(&'static str, &'static str),
  ValidationRule,
  DataPresence,
  Data,
  ErrorPath,
}

fn mismatch_kind(m: &Mismatch) -> MismatchKind {
  match m {
    Mismatch::StageMismatch {
      morandi_stage,
      js_stage,
    } => MismatchKind::Stage(morandi_stage, js_stage),
    Mismatch::ValidationRuleMismatch { .. } => MismatchKind::ValidationRule,
    Mismatch::DataPresenceMismatch { .. } => MismatchKind::DataPresence,
    Mismatch::DataMismatch { .. } => MismatchKind::Data,
    Mismatch::ErrorPathMismatch { .. } => MismatchKind::ErrorPath,
  }
}

/// Evaluates `candidate` through `eval_js` and `morandi` and returns its outcomes if it
/// reproduces the target `MismatchKind` (and does not degenerate into a schema or syntax error).
fn reproduces<F>(
  eval_pair: &mut F,
  candidate: &Program,
  target: MismatchKind,
  eval_count: &mut usize,
) -> Option<(EngineOutcome, EngineOutcome, Mismatch)>
where
  F: FnMut(&Program) -> Option<(EngineOutcome, EngineOutcome)>,
{
  *eval_count += 1;
  let (m, j) = eval_pair(candidate)?;
  if matches!(m, EngineOutcome::SchemaError(_)) || matches!(j, EngineOutcome::SchemaError(_)) {
    return None;
  }
  let cmp = compare_for_op(&m, &j, candidate.operation_kind);
  let mm = cmp.mismatch?;
  if mismatch_kind(&mm) == target {
    Some((m, j, mm))
  } else {
    None
  }
}

/// Minimizes `program` down to a smallest reproducing case for its mismatch class against live
/// `morandi` and `NodeOracle`.
pub fn shrink(
  oracle: &mut NodeOracle,
  initial: &Program,
  initial_morandi: EngineOutcome,
  initial_js: EngineOutcome,
  initial_mismatch: Mismatch,
) -> MinimizedFinding {
  shrink_with(
    initial,
    initial_morandi,
    initial_js,
    initial_mismatch,
    |cand| {
      let m = run_morandi(cand);
      if matches!(m, EngineOutcome::SchemaError(_)) {
        return None;
      }
      let j = oracle.run(cand).ok()?;
      Some((m, j))
    },
  )
}

/// Minimizes `program` using a caller-supplied dual-engine evaluator `eval_pair`.
pub fn shrink_with<F>(
  initial: &Program,
  initial_morandi: EngineOutcome,
  initial_js: EngineOutcome,
  initial_mismatch: Mismatch,
  mut eval_pair: F,
) -> MinimizedFinding
where
  F: FnMut(&Program) -> Option<(EngineOutcome, EngineOutcome)>,
{
  let target = mismatch_kind(&initial_mismatch);
  let mut best = initial.clone();
  let mut best_m = initial_morandi;
  let mut best_j = initial_js;
  let mut best_mm = initial_mismatch;
  let mut eval_count = 0usize;

  // 1. Prefer use_fast_read = false if it still reproduces.
  if best.use_fast_read {
    let mut cand = best.clone();
    cand.use_fast_read = false;
    if let Some((m, j, mm)) = reproduces(&mut eval_pair, &cand, target, &mut eval_count) {
      best = cand;
      best_m = m;
      best_j = j;
      best_mm = mm;
    }
  }

  // Up to 4 fixed-point passes across variables, document, schema, and resolver world.
  for _ in 0..4 {
    let before_size = program_size(&best);

    // 2. Shrink variables_json.
    if best.variables_json != "{}" {
      let mut cand = best.clone();
      cand.variables_json = "{}".to_owned();
      if let Some((m, j, mm)) = reproduces(&mut eval_pair, &cand, target, &mut eval_count) {
        best = cand;
        best_m = m;
        best_j = j;
        best_mm = mm;
      } else if let Ok(serde_json::Value::Object(map)) =
        serde_json::from_str::<serde_json::Value>(&best.variables_json)
      {
        let keys: Vec<String> = map.keys().cloned().collect();
        for key in keys {
          if let Ok(serde_json::Value::Object(mut cur)) =
            serde_json::from_str::<serde_json::Value>(&best.variables_json)
          {
            cur.remove(&key);
            let mut cand = best.clone();
            cand.variables_json = serde_json::Value::Object(cur).to_string();
            if let Some((m, j, mm)) = reproduces(&mut eval_pair, &cand, target, &mut eval_count) {
              best = cand;
              best_m = m;
              best_j = j;
              best_mm = mm;
            }
          }
        }
      }
    }

    // 3. Shrink document: first top-level blocks, then individual lines.
    shrink_blocks(
      &mut eval_pair,
      &mut best,
      &mut best_m,
      &mut best_j,
      &mut best_mm,
      target,
      &mut eval_count,
      true,
    );
    shrink_lines(
      &mut eval_pair,
      &mut best,
      &mut best_m,
      &mut best_j,
      &mut best_mm,
      target,
      &mut eval_count,
      true,
    );

    // 4. Shrink schema_sdl: top-level blocks, individual lines, then argument lists on field lines.
    shrink_blocks(
      &mut eval_pair,
      &mut best,
      &mut best_m,
      &mut best_j,
      &mut best_mm,
      target,
      &mut eval_count,
      false,
    );
    shrink_lines(
      &mut eval_pair,
      &mut best,
      &mut best_m,
      &mut best_j,
      &mut best_mm,
      target,
      &mut eval_count,
      false,
    );
    shrink_sdl_arg_lists(
      &mut eval_pair,
      &mut best,
      &mut best_m,
      &mut best_j,
      &mut best_mm,
      target,
      &mut eval_count,
    );

    // 5. Shrink ResolverWorld: drop unused root/object fields.
    shrink_world(
      &mut eval_pair,
      &mut best,
      &mut best_m,
      &mut best_j,
      &mut best_mm,
      target,
      &mut eval_count,
    );

    if program_size(&best) >= before_size {
      break;
    }
  }

  MinimizedFinding {
    program: best,
    morandi: best_m,
    js: best_j,
    mismatch: best_mm,
    eval_count,
  }
}

/// Measure used to sort minimized findings from smallest to largest.
pub fn program_size(p: &Program) -> usize {
  let world_fields: usize = p.world.query.len()
    + p.world.mutation.len()
    + p
      .world
      .objects
      .iter()
      .map(|o| o.fields.len())
      .sum::<usize>();
  p.schema_sdl.len() + p.document.len() + p.variables_json.len() + world_fields * 8
}

#[allow(clippy::too_many_arguments)]
fn shrink_blocks<F>(
  eval_pair: &mut F,
  best: &mut Program,
  best_m: &mut EngineOutcome,
  best_j: &mut EngineOutcome,
  best_mm: &mut Mismatch,
  target: MismatchKind,
  eval_count: &mut usize,
  is_doc: bool,
) where
  F: FnMut(&Program) -> Option<(EngineOutcome, EngineOutcome)>,
{
  let text = if is_doc {
    best.document.clone()
  } else {
    best.schema_sdl.clone()
  };
  let blocks = split_top_level_blocks(&text);
  if blocks.len() <= 1 {
    return;
  }
  let mut keep = vec![true; blocks.len()];
  for i in 0..blocks.len() {
    keep[i] = false;
    let joined: Vec<&str> = blocks
      .iter()
      .enumerate()
      .filter_map(|(idx, b)| keep[idx].then_some(b.as_str()))
      .collect();
    if joined.is_empty() {
      keep[i] = true;
      continue;
    }
    let mut cand = best.clone();
    let new_text = joined.join("\n");
    if is_doc {
      cand.document = new_text;
    } else {
      cand.schema_sdl = new_text;
    }
    if let Some((m, j, mm)) = reproduces(eval_pair, &cand, target, eval_count) {
      *best = cand;
      *best_m = m;
      *best_j = j;
      *best_mm = mm;
    } else {
      keep[i] = true;
    }
  }
}

#[allow(clippy::too_many_arguments)]
fn shrink_lines<F>(
  eval_pair: &mut F,
  best: &mut Program,
  best_m: &mut EngineOutcome,
  best_j: &mut EngineOutcome,
  best_mm: &mut Mismatch,
  target: MismatchKind,
  eval_count: &mut usize,
  is_doc: bool,
) where
  F: FnMut(&Program) -> Option<(EngineOutcome, EngineOutcome)>,
{
  let text = if is_doc {
    best.document.clone()
  } else {
    best.schema_sdl.clone()
  };
  let lines: Vec<String> = text.lines().map(ToOwned::to_owned).collect();
  if lines.len() <= 1 {
    return;
  }
  let mut keep = vec![true; lines.len()];
  for i in 0..lines.len() {
    keep[i] = false;
    let joined: Vec<&str> = lines
      .iter()
      .enumerate()
      .filter_map(|(idx, l)| keep[idx].then_some(l.as_str()))
      .collect();
    if joined.is_empty() {
      keep[i] = true;
      continue;
    }
    let mut cand = best.clone();
    let new_text = joined.join("\n");
    if is_doc {
      cand.document = new_text;
    } else {
      cand.schema_sdl = new_text;
    }
    if let Some((m, j, mm)) = reproduces(eval_pair, &cand, target, eval_count) {
      *best = cand;
      *best_m = m;
      *best_j = j;
      *best_mm = mm;
    } else {
      keep[i] = true;
    }
  }
}

#[allow(clippy::too_many_arguments)]
fn shrink_world<F>(
  eval_pair: &mut F,
  best: &mut Program,
  best_m: &mut EngineOutcome,
  best_j: &mut EngineOutcome,
  best_mm: &mut Mismatch,
  target: MismatchKind,
  eval_count: &mut usize,
) where
  F: FnMut(&Program) -> Option<(EngineOutcome, EngineOutcome)>,
{
  if !best.world.query.is_empty()
    || !best.world.mutation.is_empty()
    || !best.world.objects.is_empty()
  {
    let mut cand = best.clone();
    cand.world = ResolverWorld::default();
    if let Some((m, j, mm)) = reproduces(eval_pair, &cand, target, eval_count) {
      *best = cand;
      *best_m = m;
      *best_j = j;
      *best_mm = mm;
      return;
    }
  }

  let q_keys: Vec<String> = best.world.query.keys().cloned().collect();
  for k in q_keys {
    let mut cand = best.clone();
    cand.world.query.remove(&k);
    if let Some((m, j, mm)) = reproduces(eval_pair, &cand, target, eval_count) {
      *best = cand;
      *best_m = m;
      *best_j = j;
      *best_mm = mm;
    }
  }

  let m_keys: Vec<String> = best.world.mutation.keys().cloned().collect();
  for k in m_keys {
    let mut cand = best.clone();
    cand.world.mutation.remove(&k);
    if let Some((m, j, mm)) = reproduces(eval_pair, &cand, target, eval_count) {
      *best = cand;
      *best_m = m;
      *best_j = j;
      *best_mm = mm;
    }
  }

  let obj_len = best.world.objects.len();
  for idx in 0..obj_len {
    let fkeys: Vec<String> = best.world.objects[idx].fields.keys().cloned().collect();
    for k in fkeys {
      let mut cand = best.clone();
      cand.world.objects[idx].fields.remove(&k);
      if let Some((m, j, mm)) = reproduces(eval_pair, &cand, target, eval_count) {
        *best = cand;
        *best_m = m;
        *best_j = j;
        *best_mm = mm;
      }
    }
  }

  while best
    .world
    .objects
    .last()
    .is_some_and(|o| o.fields.is_empty())
  {
    let last_idx = best.world.objects.len() - 1;
    if world_references_obj(&best.world, last_idx) {
      break;
    }
    let mut cand = best.clone();
    cand.world.objects.pop();
    if let Some((m, j, mm)) = reproduces(eval_pair, &cand, target, eval_count) {
      *best = cand;
      *best_m = m;
      *best_j = j;
      *best_mm = mm;
    } else {
      break;
    }
  }
}

fn world_references_obj(world: &ResolverWorld, target_idx: usize) -> bool {
  let plan_refs = |plan: &FieldPlan| match plan {
    FieldPlan::Value(v) => val_references_obj(v, target_idx),
    _ => false,
  };
  world.query.values().any(plan_refs)
    || world.mutation.values().any(plan_refs)
    || world
      .objects
      .iter()
      .any(|o| o.fields.values().any(plan_refs))
}

fn val_references_obj(val: &WorldVal, target_idx: usize) -> bool {
  match val {
    WorldVal::ObjRef(idx) => *idx == target_idx,
    WorldVal::List(items) => items.iter().any(|i| val_references_obj(i, target_idx)),
    _ => false,
  }
}

/// Shrinks comma-separated argument lists on SDL field definitions (`f(a: Int, b: String): T`) so
/// unused schema arguments — and subsequently the input/enum types they reference — drop away.
#[allow(clippy::too_many_arguments)]
fn shrink_sdl_arg_lists<F>(
  eval_pair: &mut F,
  best: &mut Program,
  best_m: &mut EngineOutcome,
  best_j: &mut EngineOutcome,
  best_mm: &mut Mismatch,
  target: MismatchKind,
  eval_count: &mut usize,
) where
  F: FnMut(&Program) -> Option<(EngineOutcome, EngineOutcome)>,
{
  let line_count = best.schema_sdl.lines().count();
  for line_idx in 0..line_count {
    loop {
      let lines: Vec<String> = best.schema_sdl.lines().map(ToOwned::to_owned).collect();
      let Some(line) = lines.get(line_idx) else {
        break;
      };
      if !line.starts_with("  ") {
        break;
      }
      let Some(open) = line.find('(') else {
        break;
      };
      let Some(close) = find_matching_paren(line, open) else {
        break;
      };
      let inner = &line[open + 1..close];
      let args = split_top_level_commas(inner);
      if args.is_empty() {
        break;
      }
      let mut reduced = false;
      for remove_idx in 0..args.len() {
        let kept: Vec<&str> = args
          .iter()
          .enumerate()
          .filter_map(|(i, a)| (i != remove_idx).then_some(a.as_str()))
          .collect();
        let new_line = if kept.is_empty() {
          format!("{}{}", &line[..open], &line[close + 1..])
        } else {
          format!(
            "{}({}){}",
            &line[..open],
            kept.join(", "),
            &line[close + 1..]
          )
        };
        let mut new_lines = lines.clone();
        new_lines[line_idx] = new_line;
        let mut cand = best.clone();
        cand.schema_sdl = new_lines.join("\n");
        if let Some((m, j, mm)) = reproduces(eval_pair, &cand, target, eval_count) {
          *best = cand;
          *best_m = m;
          *best_j = j;
          *best_mm = mm;
          reduced = true;
          break;
        }
      }
      if !reduced {
        break;
      }
    }
  }
}

fn find_matching_paren(s: &str, open: usize) -> Option<usize> {
  let mut depth = 0i32;
  let mut in_str = false;
  let mut escaped = false;
  for (offset, ch) in s[open..].char_indices() {
    if in_str {
      if escaped {
        escaped = false;
      } else if ch == '\\' {
        escaped = true;
      } else if ch == '"' {
        in_str = false;
      }
    } else {
      match ch {
        '"' => in_str = true,
        '(' => depth += 1,
        ')' => {
          depth -= 1;
          if depth == 0 {
            return Some(open + offset);
          }
        }
        _ => {}
      }
    }
  }
  None
}

fn split_top_level_commas(s: &str) -> Vec<String> {
  let mut out = Vec::new();
  let mut cur = String::new();
  let mut paren = 0i32;
  let mut brace = 0i32;
  let mut bracket = 0i32;
  let mut in_str = false;
  let mut escaped = false;
  for ch in s.chars() {
    if in_str {
      cur.push(ch);
      if escaped {
        escaped = false;
      } else if ch == '\\' {
        escaped = true;
      } else if ch == '"' {
        in_str = false;
      }
      continue;
    }
    match ch {
      '"' => {
        in_str = true;
        cur.push(ch);
      }
      '(' => {
        paren += 1;
        cur.push(ch);
      }
      ')' => {
        paren -= 1;
        cur.push(ch);
      }
      '{' => {
        brace += 1;
        cur.push(ch);
      }
      '}' => {
        brace -= 1;
        cur.push(ch);
      }
      '[' => {
        bracket += 1;
        cur.push(ch);
      }
      ']' => {
        bracket -= 1;
        cur.push(ch);
      }
      ',' if paren == 0 && brace == 0 && bracket == 0 => {
        let trimmed = cur.trim();
        if !trimmed.is_empty() {
          out.push(trimmed.to_owned());
        }
        cur.clear();
      }
      _ => cur.push(ch),
    }
  }
  let trimmed = cur.trim();
  if !trimmed.is_empty() {
    out.push(trimmed.to_owned());
  }
  out
}

/// Splits SDL or GraphQL executable text into brace-balanced top-level blocks.
fn split_top_level_blocks(src: &str) -> Vec<String> {
  let mut blocks = Vec::new();
  let mut current = String::new();
  let mut depth = 0i32;
  let mut in_str = false;
  let mut escaped = false;

  for line in src.lines() {
    if !current.is_empty() {
      current.push('\n');
    }
    current.push_str(line);
    for ch in line.chars() {
      if in_str {
        if escaped {
          escaped = false;
        } else if ch == '\\' {
          escaped = true;
        } else if ch == '"' {
          in_str = false;
        }
      } else {
        match ch {
          '"' => in_str = true,
          '{' => depth += 1,
          '}' => depth -= 1,
          _ => {}
        }
      }
    }
    if depth <= 0 && !current.trim().is_empty() {
      blocks.push(std::mem::take(&mut current));
      depth = 0;
    }
  }
  if !current.trim().is_empty() {
    blocks.push(current);
  }
  blocks
}
