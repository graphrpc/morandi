fn main() -> Result<(), morandi_codegen::build::Failed> {
  morandi_codegen::resolver::graphql("schema").write("shop")?;
  Ok(())
}
