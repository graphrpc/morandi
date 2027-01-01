fn main() -> Result<(), morandi_codegen::build::Failed> {
  morandi_codegen::resolver::graphql("schema")
    .with_upload("Upload")
    .write("shop")?;
  Ok(())
}
