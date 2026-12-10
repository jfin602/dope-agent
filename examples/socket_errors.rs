use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

fn send_message(stream: &mut UnixStream, message: &str) -> io::Result<()> {
    let data = format!("{message}\n");

    stream.write_all(data.as_bytes())?;

    Ok(())
}

fn receive_message(stream: &UnixStream) -> io::Result<String> {
    let mut reader = BufReader::new(stream);
    let mut message = String::new();

    let bytes = reader.read_line(&mut message)?;

    if bytes == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Client or server disconnected",
        ));
    }

    Ok(message.trim_end().to_string())
}

fn main() -> io::Result<()> {
    let (mut client, mut server) = UnixStream::pair()?;

    // Client sends a message
    send_message(&mut client, "ping")?;

    // Server reads it
    let request = receive_message(&server)?;
    println!("Server received: {request}");

    // Server responds
    send_message(&mut server, "pong")?;

    // Client reads the response
    let response = receive_message(&client)?;
    println!("Client received: {response}");

    // Simulate the server disconnecting
    drop(server);

    match receive_message(&client) {
        Ok(message) => println!("Received: {message}"),
        Err(error) => println!("Disconnect handled: {error}"),
    }

    Ok(())
}
