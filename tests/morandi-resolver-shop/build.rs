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
  Ok(())
}
