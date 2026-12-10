use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;

fn main() -> io::Result<()> {
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is missing"))?;

    let socket_path = PathBuf::from(runtime_dir).join("dope-agent-lesson3.sock");

    let listener = UnixListener::bind(&socket_path)?;

    println!("Waiting for a client...");

    let (mut stream, _) = listener.accept()?;

    let mut request = String::new();

    let mut reader = BufReader::new(&stream);
    reader.read_line(&mut request)?;

    println!("Received: {}", request.trim());

    let response = match request.trim() {
        "ping" => "pong\n",
        _ => "unknown command\n",
    };

    stream.write_all(response.as_bytes())?;

    drop(stream);
    drop(listener);

    fs::remove_file(socket_path)?;

    Ok(())
}
