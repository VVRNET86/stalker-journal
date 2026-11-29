use std::{
    env,
    fs::File,
    io::{Error, Read},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = File::open(
        env::args_os()
            .nth(1)
            .ok_or_else(|| Error::other("provide a copied save path"))?,
    )?;
    let mut b = Vec::new();
    file.take(s2_save::LIMIT as u64 + 1).read_to_end(&mut b)?;
    let value = if b.starts_with(b"GVAS") {
        serde_json::to_value(s2_save::parse(&b)?)?
    } else {
        serde_json::to_value(s2_save::inspect_packed(&b)?)?
    };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}
