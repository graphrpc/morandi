//! Persistent `node oracle.mjs` bridge driving `graphql-js` v17.2.0 over NDJSON stdin/stdout.

use std::{
  io::{BufRead, BufReader, BufWriter, Write},
  path::Path,
  process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use crate::{
  model::{EngineOutcome, ErrorEntry, OracleRequest, PathSeg, Program},
  ordered_json::OrderedJson,
};

/// Long-lived child process running `oracle.mjs` on `graphql-js` v17.2.0.
pub struct NodeOracle {
  child: Child,
  stdin: BufWriter<ChildStdin>,
  stdout: BufReader<ChildStdout>,
}

impl NodeOracle {
  /// Spawns `node oracle.mjs` inside `oracle_dir`.
  pub fn spawn(oracle_dir: &Path) -> Result<Self, String> {
    let script = oracle_dir.join("oracle.mjs");
    if !script.is_file() {
      return Err(format!("missing oracle script at {}", script.display()));
    }
    let mut child = Command::new("node")
      .arg(&script)
      .current_dir(oracle_dir)
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::inherit())
      .spawn()
      .map_err(|e| format!("failed to spawn node {}: {e}", script.display()))?;
    let stdin = child
      .stdin
      .take()
      .ok_or_else(|| "failed to open node stdin".to_owned())?;
    let stdout = child
      .stdout
      .take()
      .ok_or_else(|| "failed to open node stdout".to_owned())?;
    Ok(Self {
      child,
      stdin: BufWriter::new(stdin),
      stdout: BufReader::new(stdout),
    })
  }

  /// Evaluates `program` against `graphql-js` v17.2.0 and parses the ordered response.
  pub fn run(&mut self, program: &Program) -> Result<EngineOutcome, String> {
    self.eval(program)
  }

  /// Evaluates `program` against `graphql-js` v17.2.0 and parses the ordered response.
  pub fn eval(&mut self, program: &Program) -> Result<EngineOutcome, String> {
    let variables: serde_json::Value = serde_json::from_str(&program.variables_json)
      .map_err(|e| format!("seed {}: invalid variables JSON: {e}", program.seed))?;
    let req = OracleRequest {
      schema: &program.schema_sdl,
      document: &program.document,
      operation_kind: program.operation_kind.as_str(),
      operation_name: program.operation_name.as_deref(),
      variables,
      world: program.world.to_wire_json(),
      validate_only: program.validate_only,
    };
    let line = serde_json::to_string(&req)
      .map_err(|e| format!("seed {}: serialize request: {e}", program.seed))?;
    self
      .stdin
      .write_all(line.as_bytes())
      .and_then(|()| self.stdin.write_all(b"\n"))
      .and_then(|()| self.stdin.flush())
      .map_err(|e| format!("seed {}: write to node oracle: {e}", program.seed))?;

    let mut resp_line = String::new();
    let n = self
      .stdout
      .read_line(&mut resp_line)
      .map_err(|e| format!("seed {}: read from node oracle: {e}", program.seed))?;
    if n == 0 {
      return Err(format!(
        "seed {}: node oracle closed stdout unexpectedly",
        program.seed
      ));
    }
    parse_node_response(&resp_line).map_err(|e| {
      format!(
        "seed {}: parse node response ({resp_line:?}): {e}",
        program.seed
      )
    })
  }
}

impl Drop for NodeOracle {
  fn drop(&mut self) {
    let _ = self.child.kill();
    let _ = self.child.wait();
  }
}

fn parse_node_response(line: &str) -> Result<EngineOutcome, String> {
  let obj = OrderedJson::parse(line)?;
  let stage = obj
    .get("stage")
    .and_then(OrderedJson::as_str)
    .ok_or_else(|| "missing string `stage`".to_owned())?;
  match stage {
    "schema_error" => Ok(EngineOutcome::SchemaError(read_string_list(&obj, "errors"))),
    "syntax_error" => Ok(EngineOutcome::SyntaxError(read_string_list(&obj, "errors"))),
    "valid" => Ok(EngineOutcome::Valid),
    "validation_error" => {
      let rules = read_string_list(&obj, "rules");
      let details = read_string_list(&obj, "messages");
      Ok(EngineOutcome::ValidationError { rules, details })
    }
    "execution" => {
      let has_data = obj
        .get("hasData")
        .and_then(OrderedJson::as_bool)
        .unwrap_or(false);
      let data = obj.get("data").cloned().unwrap_or(OrderedJson::Null);
      let errors = read_errors(&obj)?;
      Ok(EngineOutcome::Execution {
        has_data,
        data,
        errors,
      })
    }
    "harness_error" => Err(format!(
      "oracle.mjs harness error: {:?}",
      read_string_list(&obj, "errors")
    )),
    other => Err(format!("unknown stage {other:?}")),
  }
}

fn read_string_list(obj: &OrderedJson, key: &str) -> Vec<String> {
  obj
    .get(key)
    .and_then(OrderedJson::as_array)
    .map(|arr| {
      arr
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
    })
    .unwrap_or_default()
}

fn read_errors(obj: &OrderedJson) -> Result<Vec<ErrorEntry>, String> {
  let Some(arr) = obj.get("errors").and_then(OrderedJson::as_array) else {
    return Ok(Vec::new());
  };
  let mut out = Vec::with_capacity(arr.len());
  for entry in arr {
    let message = entry
      .get("message")
      .and_then(OrderedJson::as_str)
      .unwrap_or("")
      .to_owned();
    let path = match entry.get("path") {
      None | Some(OrderedJson::Null) => None,
      Some(OrderedJson::Array(segs)) => {
        let mut parsed = Vec::with_capacity(segs.len());
        for seg in segs {
          match seg {
            OrderedJson::Str(s) => parsed.push(PathSeg::Field(s.clone())),
            OrderedJson::Int(i) => parsed.push(PathSeg::Index(*i)),
            other => return Err(format!("unexpected path segment {other}")),
          }
        }
        Some(parsed)
      }
      Some(other) => return Err(format!("unexpected error.path {other}")),
    };
    out.push(ErrorEntry { path, message });
  }
  Ok(out)
}
