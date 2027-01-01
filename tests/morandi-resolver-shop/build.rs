use morandi_codegen::{
  Accessor, CodegenOptions,
  build::Failed,
  resolver::{Calls, graphql},
};

fn main() -> Result<(), Failed> {
  let options = CodegenOptions::new().with_accessors([Accessor::Set]);
  let shop = graphql("schema").with_options(options.clone());
  shop.write("shared")?;
  shop.with_calls(Calls::Local).write("local")?;
  graphql("blocking")
    .with_options(options)
    .with_calls(Calls::Blocking)
    .write("blocking")?;
  graphql("names").write("names")?;
  graphql("files").with_upload("File").write("files")?;
  graphql("deprecated")
    .with_upload("File")
    .write("deprecated")?;
  for (calls, name) in [
    (Calls::Shared, "deep_shared"),
    (Calls::Local, "deep_local"),
    (Calls::Blocking, "deep_blocking"),
  ] {
    graphql("deep").with_calls(calls).write(name)?;
  }
  Ok(())
}
