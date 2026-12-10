use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;

fn handle_client(stream: &mut UnixStream) -> io::Result<()> {
    let mut buffer = [0u8; 32];

    let bytes = stream.read(&mut buffer)?;

    if bytes == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Client disconnected",
        ));
    }

    stream.write_all(b"pong\n")?;

    Ok(())
}

fn main() -> io::Result<()> {
    // First client disconnects immediately
    let (client_a, mut server_a) = UnixStream::pair()?;

    drop(client_a);

    handle_client(&mut server_a)?;
    {
        println!("Client A failed: ");
    }

    // Second client connects successfully
    let (mut client_b, mut server_b) = UnixStream::pair()?;

    client_b.write_all(b"ping\n")?;

    handle_client(&mut server_b)?;

    let mut buffer = [0u8; 32];
    let bytes = client_b.read(&mut buffer)?;

    println!(
        "Client B received: {}",
        String::from_utf8_lossy(&buffer[..bytes]).trim_end()
    );

    Ok(())
}
