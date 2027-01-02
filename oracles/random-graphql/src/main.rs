//! CLI entry point for the seeded plain-GraphQL differential oracle (`morandi` vs
//! `graphql-js` v17.2.0).

use std::{
  collections::BTreeMap,
  env,
  fs::File,
  io::Write as _,
  path::{Path, PathBuf},
  process::ExitCode,
  time::Instant,
};

use morandi_random_oracle::{
  compare::{Mismatch, SpecOpenDifference, compare_for_op},
  generator::generate,
  model::{EngineOutcome, Program},
  morandi_runner::run_morandi,
  node_oracle::NodeOracle,
  shrink::{MinimizedFinding, program_size, shrink},
};

struct CliArgs {
  oracle_dir: PathBuf,
  count: u64,
  start_seed: u64,
  single_seed: Option<u64>,
  shrink: bool,
  fail_fast: bool,
  max_findings: usize,
  report_md: Option<PathBuf>,
}

fn parse_args() -> Result<CliArgs, String> {
  let mut oracle_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  let mut count: u64 = 10_000;
  let mut start_seed: u64 = 0;
  let mut single_seed: Option<u64> = None;
  let mut do_shrink = true;
  let mut fail_fast = false;
  let mut max_findings: usize = 50;
  let mut report_md: Option<PathBuf> = None;

  let mut args = env::args().skip(1);
  while let Some(arg) = args.next() {
    match arg.as_str() {
      "--oracle-dir" => {
        oracle_dir = PathBuf::from(args.next().ok_or("--oracle-dir requires a path")?);
      }
      "--count" => {
        let v = args.next().ok_or("--count requires an integer")?;
        count = v
          .parse()
          .map_err(|e| format!("invalid --count {v:?}: {e}"))?;
      }
      "--start-seed" => {
        let v = args.next().ok_or("--start-seed requires an integer")?;
        start_seed = v
          .parse()
          .map_err(|e| format!("invalid --start-seed {v:?}: {e}"))?;
      }
      "--seed" => {
        let v = args.next().ok_or("--seed requires an integer")?;
        single_seed = Some(
          v.parse()
            .map_err(|e| format!("invalid --seed {v:?}: {e}"))?,
        );
      }
      "--shrink" => do_shrink = true,
      "--no-shrink" => do_shrink = false,
      "--fail-fast" => fail_fast = true,
      "--max-findings" => {
        let v = args.next().ok_or("--max-findings requires an integer")?;
        max_findings = v
          .parse()
          .map_err(|e| format!("invalid --max-findings {v:?}: {e}"))?;
      }
      "--report-md" => {
        report_md = Some(PathBuf::from(
          args.next().ok_or("--report-md requires a path")?,
        ));
      }
      "--help" | "-h" => {
        println!(
          "Usage: morandi-random-oracle [OPTIONS]\n\
           \n\
           Options:\n\
             --oracle-dir <PATH>     Directory containing oracle.mjs and node_modules/\n\
             --count <N>             Number of seeded programs to run (default: 10000)\n\
             --start-seed <N>        First seed to run (default: 0)\n\
             --seed <N>              Run a single seed directly and print full diagnostics\n\
             --shrink / --no-shrink  Minimize any mismatch found (default: --shrink)\n\
             --fail-fast             Stop immediately on the first mismatch\n\
             --max-findings <N>      Maximum distinct mismatches to record (default: 50)\n\
             --report-md <PATH>      Write minimized findings sorted by size to Markdown"
        );
        std::process::exit(0);
      }
      other => return Err(format!("unknown argument: {other}")),
    }
  }

  Ok(CliArgs {
    oracle_dir,
    count,
    start_seed,
    single_seed,
    shrink: do_shrink,
    fail_fast,
    max_findings,
    report_md,
  })
}

fn finding_signature(p: &Program, mm: &Mismatch) -> String {
  match mm {
    Mismatch::StageMismatch {
      morandi_stage,
      js_stage,
    } => format!("stage:{morandi_stage}:{js_stage}:{:?}", p.intended_fault),
    Mismatch::ValidationRuleMismatch {
      morandi_rules,
      js_rules,
    } => format!("val:{morandi_rules:?}:{js_rules:?}"),
    Mismatch::DataPresenceMismatch {
      morandi_has_data,
      js_has_data,
    } => format!("has_data:{morandi_has_data}:{js_has_data}"),
    Mismatch::DataMismatch { detail, .. } => {
      let head = detail.split(':').next().unwrap_or(detail);
      format!("data:{head}")
    }
    Mismatch::ErrorPathMismatch {
      morandi_paths,
      js_paths,
    } => format!("err_path:{}:{}", morandi_paths.len(), js_paths.len()),
  }
}

fn print_failure(
  seed: u64,
  program: &Program,
  morandi: &EngineOutcome,
  js: &EngineOutcome,
  mm: &Mismatch,
) {
  eprintln!("=== MISMATCH seed={seed} ===");
  eprintln!("mismatch: {mm}");
  eprintln!("intended_fault: {:?}", program.intended_fault);
  eprintln!(
    "operation_kind: {:?}, operation_name: {:?}, validate_only: {}, use_fast_read: {}",
    program.operation_kind, program.operation_name, program.validate_only, program.use_fast_read
  );
  eprintln!("variables: {}", program.variables_json);
  eprintln!("--- schema ---\n{}", program.schema_sdl);
  eprintln!("--- document ---\n{}", program.document);
  eprintln!("--- world ---\n{}", program.world.to_wire_json());
  eprintln!("--- morandi ---\n{morandi:?}");
  eprintln!("--- graphql-js ---\n{js:?}");
  eprintln!("re-run: --seed {seed}");
}

fn write_findings_md(
  path: &Path,
  findings: &[MinimizedFinding],
  total_runs: u64,
  total_mismatches: u64,
) -> Result<(), String> {
  let mut sorted: Vec<&MinimizedFinding> = findings.iter().collect();
  sorted.sort_by_key(|f| (program_size(&f.program), f.program.seed));

  let mut file = File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;
  writeln!(
    file,
    "# Random GraphQL Oracle Findings (`morandi` vs `graphql-js` v17.2.0)\n"
  )
  .map_err(|e| e.to_string())?;
  writeln!(
    file,
    "- Programs run: `{total_runs}`\n- Total mismatching seeds: `{total_mismatches}`\n- Unique minimized findings: `{}`\n",
    sorted.len()
  )
  .map_err(|e| e.to_string())?;

  if sorted.is_empty() {
    writeln!(file, "No real differences found.").map_err(|e| e.to_string())?;
    return Ok(());
  }

  for (idx, f) in sorted.iter().enumerate() {
    writeln!(
      file,
      "## Finding {} (seed `{}`, size `{}`, fast_read `{}`)\n",
      idx + 1,
      f.program.seed,
      program_size(&f.program),
      f.program.use_fast_read
    )
    .map_err(|e| e.to_string())?;
    writeln!(file, "- **Mismatch:** {}", f.mismatch).map_err(|e| e.to_string())?;
    writeln!(
      file,
      "- **Operation:** kind `{:?}`, operationName `{:?}`, validateOnly `{}`",
      f.program.operation_kind, f.program.operation_name, f.program.validate_only
    )
    .map_err(|e| e.to_string())?;
    writeln!(file, "- **Variables:** `{}`", f.program.variables_json).map_err(|e| e.to_string())?;
    writeln!(
      file,
      "\n### Schema\n```graphql\n{}\n```\n",
      f.program.schema_sdl.trim()
    )
    .map_err(|e| e.to_string())?;
    writeln!(
      file,
      "### Document\n```graphql\n{}\n```\n",
      f.program.document.trim()
    )
    .map_err(|e| e.to_string())?;
    writeln!(
      file,
      "### Resolver World\n```json\n{}\n```\n",
      serde_json::to_string_pretty(&f.program.world.to_wire_json()).unwrap_or_default()
    )
    .map_err(|e| e.to_string())?;
    writeln!(
      file,
      "### Outcomes\n- **morandi:** `{:?}`\n- **graphql-js v17.2.0:** `{:?}`\n",
      f.morandi, f.js
    )
    .map_err(|e| e.to_string())?;
  }
  Ok(())
}

fn main() -> ExitCode {
  let cli = match parse_args() {
    Ok(c) => c,
    Err(err) => {
      eprintln!("morandi-random-oracle: {err}");
      return ExitCode::from(2);
    }
  };

  let mut oracle = match NodeOracle::spawn(&cli.oracle_dir) {
    Ok(o) => o,
    Err(err) => {
      eprintln!("morandi-random-oracle: failed to start graphql-js worker: {err}");
      return ExitCode::from(2);
    }
  };

  if let Some(seed) = cli.single_seed {
    let program = generate(seed);
    let m = run_morandi(&program);
    let j = match oracle.run(&program) {
      Ok(o) => o,
      Err(err) => {
        eprintln!("seed={seed}: graphql-js worker failed: {err}");
        return ExitCode::from(2);
      }
    };
    let cmp = compare_for_op(&m, &j, program.operation_kind);
    if let Some(mm) = cmp.mismatch {
      if cli.shrink {
        let min = shrink(&mut oracle, &program, m, j, mm);
        print_failure(seed, &min.program, &min.morandi, &min.js, &min.mismatch);
      } else {
        print_failure(seed, &program, &m, &j, &mm);
      }
      return ExitCode::FAILURE;
    }
    println!(
      "seed={seed}: OK (morandi == graphql-js v17.2.0, notes={:?})",
      cmp.spec_open_notes
    );
    return ExitCode::SUCCESS;
  }

  let start = Instant::now();
  let mut valid_executed: u64 = 0;
  let mut valid_only: u64 = 0;
  let mut invalid_rejected: u64 = 0;
  let mut total_mismatches: u64 = 0;
  let mut spec_open_counts: BTreeMap<SpecOpenDifference, u64> = BTreeMap::new();
  let mut findings: BTreeMap<String, MinimizedFinding> = BTreeMap::new();

  for offset in 0..cli.count {
    let seed = cli.start_seed.wrapping_add(offset);
    let program = generate(seed);
    let m = run_morandi(&program);
    let j = match oracle.run(&program) {
      Ok(o) => o,
      Err(err) => {
        eprintln!("seed={seed}: graphql-js worker failed: {err}");
        return ExitCode::from(2);
      }
    };
    let cmp = compare_for_op(&m, &j, program.operation_kind);
    for note in cmp.spec_open_notes {
      *spec_open_counts.entry(note).or_insert(0) += 1;
    }

    if let Some(mm) = cmp.mismatch {
      total_mismatches += 1;
      let sig = finding_signature(&program, &mm);
      if !findings.contains_key(&sig) && findings.len() < cli.max_findings {
        let min = if cli.shrink {
          shrink(&mut oracle, &program, m, j, mm)
        } else {
          MinimizedFinding {
            program,
            morandi: m,
            js: j,
            mismatch: mm,
            eval_count: 0,
          }
        };
        print_failure(seed, &min.program, &min.morandi, &min.js, &min.mismatch);
        findings.insert(sig, min);
      } else if cli.fail_fast {
        print_failure(seed, &program, &m, &j, &mm);
      }
      if cli.fail_fast {
        break;
      }
    } else {
      match m {
        EngineOutcome::Execution { .. } => valid_executed += 1,
        EngineOutcome::Valid => valid_only += 1,
        EngineOutcome::ValidationError { .. }
        | EngineOutcome::SyntaxError(_)
        | EngineOutcome::SchemaError(_) => invalid_rejected += 1,
      }
    }
  }

  let elapsed = start.elapsed();
  println!(
    "cases: {} (executed={}, validate_only={}, rejected={}, mismatches={}, unique_findings={}, elapsed={:.2}s)",
    cli.count,
    valid_executed,
    valid_only,
    invalid_rejected,
    total_mismatches,
    findings.len(),
    elapsed.as_secs_f64()
  );
  if !spec_open_counts.is_empty() {
    println!("spec-open differences observed:");
    for (diff, n) in &spec_open_counts {
      println!("  - {} ({}): {}", diff.name(), diff.section(), n);
    }
  }

  if let Some(path) = &cli.report_md {
    let list: Vec<MinimizedFinding> = findings.into_values().collect();
    if let Err(err) = write_findings_md(path, &list, cli.count, total_mismatches) {
      eprintln!("morandi-random-oracle: {err}");
      return ExitCode::from(2);
    }
  }

  if total_mismatches > 0 {
    ExitCode::FAILURE
  } else {
    ExitCode::SUCCESS
  }
}
