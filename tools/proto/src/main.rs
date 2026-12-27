//! Writes the engine's side of `proto/convoke.proto`:
//!
//!   convoke-proto <what protoc wrote with --descriptor_set_out> <the Rust file to write>
//!
//! `scripts/proto` runs it. What it writes is kept with the engine's sources, so that building the
//! engine takes neither this nor protoc.
use buffa::Message;
use buffa_codegen::generated::descriptor::FileDescriptorSet;
use buffa_codegen::{generate_with_diagnostics, CodeGenConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = args.as_slice() else { return Err("usage: convoke-proto <descriptors> <out.rs>".into()) };
    let set = FileDescriptorSet::decode_from_slice(&std::fs::read(from)?)?;
    let names: Vec<String> = set.file.iter().filter_map(|f| f.name.clone()).collect();
    let mut config = CodeGenConfig::default();
    config.generate_views = false;
    config.generate_text = true;
    config.emit_register_fn = false;
    config.preserve_unknown_fields = false;
    config.generate_with_setters = false;
    config.file_per_package = true;
    let (files, warnings) = generate_with_diagnostics(&set.file, &names, &config)?;
    warnings.iter().for_each(|w| eprintln!("{w}"));
    let [file] = files.as_slice() else { return Err(format!("{} files instead of one", files.len()).into()) };
    std::fs::write(to, format!("// Written by scripts/proto from proto/convoke.proto. Do not edit.\n{}", file.content))?;
    Ok(())
}
