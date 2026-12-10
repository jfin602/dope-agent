fn print_message(message: &str) {
    println!("Borrowed: {message}");
}

fn main() {
    let message = String::from("Hello Dope Agent");

    print_message(&message);

    println!("Original: {message}");
}
