use morandi_codegen::{
  build::Failed,
  resolver::{Calls, graphql},
};

fn main() -> Result<(), Failed> {
  graphql("schema").write("shared")?;
  graphql("schema").with_calls(Calls::Local).write("local")?;
  graphql("schema")
    .with_calls(Calls::Blocking)
    .write("blocking")?;
  graphql("names").write("names")?;
  Ok(())
}
