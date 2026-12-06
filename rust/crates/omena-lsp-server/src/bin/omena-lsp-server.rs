use clap::Parser;
use std::io;
use std::path::PathBuf;

use omena_lsp_server::run_stdio_server_with_cache_dir;

#[derive(Debug, Parser)]
#[command(name = "omena-lsp-server")]
struct OmenaLspServerArgs {
    /// Store persistent cache shards below this directory.
    #[arg(long, value_name = "PATH")]
    cache_dir: Option<PathBuf>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = OmenaLspServerArgs::parse();
    run_stdio_server_with_cache_dir(
        io::BufReader::new(io::stdin()),
        io::stdout(),
        args.cache_dir,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_dir_cli_flag_is_additive_and_typed() -> Result<(), Box<dyn std::error::Error>> {
        let args = OmenaLspServerArgs::try_parse_from([
            "omena-lsp-server",
            "--cache-dir",
            "/tmp/omena-cache",
        ])?;
        assert_eq!(args.cache_dir, Some(PathBuf::from("/tmp/omena-cache")));
        Ok(())
    }
}
