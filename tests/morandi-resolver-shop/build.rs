use morandi_codegen::{
  Accessor, CodegenOptions,
  build::Failed,
  resolver::{Calls, graphql},
};

fn main() -> Result<(), Failed> {
  let options = CodegenOptions::new().with_accessors([Accessor::Set]);
  let shop = graphql("schema").with_options(options);
  shop.write("shared")?;
  shop.clone().with_calls(Calls::Local).write("local")?;
  shop.with_calls(Calls::Blocking).write("blocking")?;
  graphql("names").write("names")?;
  Ok(())
}
