//! Mostra o espaço usado e apaga o que nenhuma instância usa: `space PASTA`.

use launcher_core::{instances::Instances, paths::Paths, space};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::args().nth(1).ok_or("uso: space <pasta>")?;
    let paths = Paths::new(std::path::absolute(root)?);
    let instances = Instances::new(paths.root.join("instances"));
    let config = paths.root.join("config");
    println!("{:?}", space::measure(&paths, &instances, &config)?);
    space::clean(&paths, &instances, &config)?;
    println!("{:?}", space::measure(&paths, &instances, &config)?);
    Ok(())
}
