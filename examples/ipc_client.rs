use std::env;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

fn main() -> io::Result<()> {
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is missing"))?;

    let socket_path = PathBuf::from(runtime_dir).join("dope-agent-lesson3.sock");

    let mut stream = UnixStream::connect(socket_path)?;

    println!("Connected to agent.");

    stream.write_all(b"ping\n")?;

    let mut response = String::new();

    let mut reader = BufReader::new(stream);
    reader.read_line(&mut response)?;

    println!("Agent responded: {}", response.trim());

    Ok(())
}
